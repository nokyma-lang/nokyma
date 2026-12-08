//! # `nokyma-tensor` — Álgebra Lineal 2D (`MatrixData`) y Tensores N-Dimensionales (`TensorNd`)
//!
//! Diseñado para reutilización *in-place* cero-copia guiada por Perceus (`Arc::try_unwrap`)
//! y multiplicación por bloques (*cache tiling* 32x32 + desenrollado 4x auto-vectorizable en AVX2/NEON).

use std::sync::Arc;

const TILE: usize = 32;

/// Dispositivo de ejecución lógica para despacho de kernels numéricos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeBackend {
    /// Kernels por bloques auto-vectorizados en un hilo CPU (SIMD).
    CpuSimd,
    /// Particionado paralelo por filas sobre hilos del sistema operativo para matrices grandes.
    CpuParallelSimd,
}

/// Matriz 2D densa en orden fila-mayor (`row-major`) sobre memoria contigua `Arc<Vec<f64>>`.
#[derive(Clone, Debug)]
pub struct MatrixData {
    pub rows: usize,
    pub cols: usize,
    pub data: Arc<Vec<f64>>,
}

impl MatrixData {
    pub fn zeros(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            data: Arc::new(vec![0.0; rows * cols]),
        }
    }

    pub fn fill(rows: usize, cols: usize, val: f64) -> Self {
        Self {
            rows,
            cols,
            data: Arc::new(vec![val; rows * cols]),
        }
    }

    pub fn identity(dim: usize) -> Self {
        let mut buf = vec![0.0; dim * dim];
        for i in 0..dim {
            buf[i * dim + i] = 1.0;
        }
        Self {
            rows: dim,
            cols: dim,
            data: Arc::new(buf),
        }
    }

    pub fn from_vec(rows: usize, cols: usize, buf: Vec<f64>) -> Result<Self, String> {
        let expected = rows
            .checked_mul(cols)
            .ok_or_else(|| "Overflow en dimensiones de Matrix".to_string())?;
        if buf.len() != expected {
            return Err(format!(
                "matrix_from_list: la lista tiene {} elementos, pero {}x{} requiere {}",
                buf.len(),
                rows,
                cols,
                expected
            ));
        }
        Ok(Self {
            rows,
            cols,
            data: Arc::new(buf),
        })
    }

    /// Extrae el buffer mutable in-place si `Arc::strong_count == 1` (Perceus `Move`),
    /// devolviendo `(rows, cols, buffer, reused_in_place)`.
    pub fn into_mut_buffer(self) -> (usize, usize, Vec<f64>, bool) {
        let rows = self.rows;
        let cols = self.cols;
        match Arc::try_unwrap(self.data) {
            Ok(vec) => (rows, cols, vec, true),
            Err(shared) => (rows, cols, (*shared).clone(), false),
        }
    }

    /// Multiplicación matricial `C = A * B` con *cache tiling* L1 (`32x32`) y desenrollado 4x SIMD,
    /// escalando automáticamente a hilos paralelos cuando `M * K * N >= 524_288`.
    pub fn matmul(&self, rhs: &Self) -> Result<Self, String> {
        if self.cols != rhs.rows {
            return Err(format!(
                "matrix_matmul: dimensiones incompatibles ({}x{} * {}x{})",
                self.rows, self.cols, rhs.rows, rhs.cols
            ));
        }
        let backend = if self.rows.saturating_mul(self.cols).saturating_mul(rhs.cols) >= 524_288
            && self.rows >= 64
        {
            ComputeBackend::CpuParallelSimd
        } else {
            ComputeBackend::CpuSimd
        };
        self.matmul_with_backend(rhs, backend)
    }

    pub fn matmul_with_backend(&self, rhs: &Self, backend: ComputeBackend) -> Result<Self, String> {
        if self.cols != rhs.rows {
            return Err(format!(
                "matrix_matmul: dimensiones incompatibles ({}x{} * {}x{})",
                self.rows, self.cols, rhs.rows, rhs.cols
            ));
        }
        let m = self.rows;
        let k_dim = self.cols;
        let n = rhs.cols;
        let total = m
            .checked_mul(n)
            .ok_or_else(|| "Overflow en matrix_matmul".to_string())?;
        let mut out = vec![0.0; total];
        let a_slice = self.data.as_slice();
        let b_slice = rhs.data.as_slice();

        match backend {
            ComputeBackend::CpuSimd => {
                matmul_tiled_rows(a_slice, b_slice, &mut out, m, k_dim, n);
            }
            ComputeBackend::CpuParallelSimd => {
                let workers = std::thread::available_parallelism()
                    .map(|p| p.get().min(8))
                    .unwrap_or(2)
                    .max(1);
                let rows_per_chunk = m.div_ceil(workers).max(1);
                std::thread::scope(|s| {
                    for (chunk_idx, out_chunk) in out.chunks_mut(rows_per_chunk * n).enumerate() {
                        let start_row = chunk_idx * rows_per_chunk;
                        let chunk_rows = out_chunk.len() / n;
                        let a_sub = &a_slice[start_row * k_dim..(start_row + chunk_rows) * k_dim];
                        s.spawn(move || {
                            matmul_tiled_rows(a_sub, b_slice, out_chunk, chunk_rows, k_dim, n);
                        });
                    }
                });
            }
        }

        Ok(Self {
            rows: m,
            cols: n,
            data: Arc::new(out),
        })
    }

    pub fn transpose(&self) -> Self {
        let mut out = vec![0.0; self.rows * self.cols];
        for r in 0..self.rows {
            for c in 0..self.cols {
                out[c * self.rows + r] = self.data[r * self.cols + c];
            }
        }
        Self {
            rows: self.cols,
            cols: self.rows,
            data: Arc::new(out),
        }
    }

    pub fn sum(&self) -> f64 {
        simd_sum_f64(&self.data)
    }

    pub fn dot(&self, rhs: &Self) -> Result<f64, String> {
        if self.rows != rhs.rows || self.cols != rhs.cols {
            return Err(format!(
                "matrix_dot: dimensiones incompatibles ({}x{} vs {}x{})",
                self.rows, self.cols, rhs.rows, rhs.cols
            ));
        }
        Ok(simd_dot_f64(&self.data, &rhs.data))
    }
}

#[inline]
fn matmul_tiled_rows(a: &[f64], b: &[f64], out: &mut [f64], rows: usize, k_dim: usize, n: usize) {
    for ii in (0..rows).step_by(TILE) {
        let i_end = (ii + TILE).min(rows);
        for kk in (0..k_dim).step_by(TILE) {
            let k_end = (kk + TILE).min(k_dim);
            for jj in (0..n).step_by(TILE) {
                let j_end = (jj + TILE).min(n);
                for i in ii..i_end {
                    let a_row = i * k_dim;
                    let out_row = &mut out[i * n + jj..i * n + j_end];
                    for k in kk..k_end {
                        let a_ik = a[a_row + k];
                        let b_row = &b[k * n + jj..k * n + j_end];
                        fma_row_4x(out_row, b_row, a_ik);
                    }
                }
            }
        }
    }
}

/// Acumulación `dst[j] += scalar * src[j]` desenrollada 4x sin alias para emitir instrucciones SIMD/FMA.
#[inline(always)]
pub fn fma_row_4x(dst: &mut [f64], src: &[f64], scalar: f64) {
    let len = dst.len().min(src.len());
    let chunks = len / 4;
    for c in 0..chunks {
        let base = c * 4;
        dst[base] += scalar * src[base];
        dst[base + 1] += scalar * src[base + 1];
        dst[base + 2] += scalar * src[base + 2];
        dst[base + 3] += scalar * src[base + 3];
    }
    for j in (chunks * 4)..len {
        dst[j] += scalar * src[j];
    }
}

#[inline]
pub fn simd_sum_f64(slice: &[f64]) -> f64 {
    let mut acc = [0.0f64; 4];
    let (chunks, rem) = slice.as_chunks::<4>();
    for c in chunks {
        acc[0] += c[0];
        acc[1] += c[1];
        acc[2] += c[2];
        acc[3] += c[3];
    }
    let mut total = (acc[0] + acc[1]) + (acc[2] + acc[3]);
    for &x in rem {
        total += x;
    }
    total
}

#[inline]
pub fn simd_dot_f64(a: &[f64], b: &[f64]) -> f64 {
    let mut acc = [0.0f64; 4];
    let len = a.len().min(b.len());
    let chunks = len / 4;
    for i in 0..chunks {
        let base = i * 4;
        acc[0] += a[base] * b[base];
        acc[1] += a[base + 1] * b[base + 1];
        acc[2] += a[base + 2] * b[base + 2];
        acc[3] += a[base + 3] * b[base + 3];
    }
    let mut total = (acc[0] + acc[1]) + (acc[2] + acc[3]);
    for j in (chunks * 4)..len {
        total += a[j] * b[j];
    }
    total
}

/// Tensor N-dimensional contiguo (`Arc<Vec<f64>>`) con `shape` y `strides` precalculados.
#[derive(Clone, Debug)]
pub struct TensorNd {
    pub shape: Vec<usize>,
    pub strides: Vec<usize>,
    pub data: Arc<Vec<f64>>,
}

impl TensorNd {
    pub fn compute_strides(shape: &[usize]) -> Result<(Vec<usize>, usize), String> {
        if shape.is_empty() || shape.contains(&0) {
            return Err("TensorNd: shape no puede estar vacío ni contener dimensiones 0".into());
        }
        let mut strides = vec![1usize; shape.len()];
        let mut total = 1usize;
        for i in (0..shape.len()).rev() {
            strides[i] = total;
            total = total
                .checked_mul(shape[i])
                .ok_or_else(|| "Overflow calculando elementos de TensorNd".to_string())?;
        }
        Ok((strides, total))
    }

    pub fn zeros(shape: Vec<usize>) -> Result<Self, String> {
        let (strides, total) = Self::compute_strides(&shape)?;
        Ok(Self {
            shape,
            strides,
            data: Arc::new(vec![0.0; total]),
        })
    }

    pub fn from_vec(shape: Vec<usize>, buf: Vec<f64>) -> Result<Self, String> {
        let (strides, total) = Self::compute_strides(&shape)?;
        if buf.len() != total {
            return Err(format!(
                "TensorNd::from_vec: longitud {} no coincide con shape {:?} ({})",
                buf.len(),
                shape,
                total
            ));
        }
        Ok(Self {
            shape,
            strides,
            data: Arc::new(buf),
        })
    }

    /// Reinterpreta el `shape` en tiempo constante `O(1)` compartiendo el mismo `Arc<Vec<f64>>` (cero copias).
    pub fn reshape(&self, new_shape: Vec<usize>) -> Result<Self, String> {
        let (strides, total) = Self::compute_strides(&new_shape)?;
        if total != self.data.len() {
            return Err(format!(
                "TensorNd::reshape: total {} incompatible con buffer {}",
                total,
                self.data.len()
            ));
        }
        Ok(Self {
            shape: new_shape,
            strides,
            data: Arc::clone(&self.data),
        })
    }

    pub fn flat_offset(&self, coords: &[usize]) -> Result<usize, String> {
        if coords.len() != self.shape.len() {
            return Err("TensorNd: rango de coordenadas distinto a shape".into());
        }
        let mut off = 0usize;
        for ((&c, &dim), &st) in coords.iter().zip(&self.shape).zip(&self.strides) {
            if c >= dim {
                return Err(format!("TensorNd: índice {} fuera de dimensión {}", c, dim));
            }
            off += c * st;
        }
        Ok(off)
    }

    pub fn get(&self, coords: &[usize]) -> Result<f64, String> {
        let off = self.flat_offset(coords)?;
        Ok(self.data[off])
    }
}
