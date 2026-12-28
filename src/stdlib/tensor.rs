pub use nokyma_tensor::{ComputeBackend, MatrixData, TensorNd};

use super::caps::NativeHandle;
use crate::runtime::vm::{MemoryStats, Value, VmLimits};
use std::sync::Arc;

fn checked_dims(rows: i64, cols: i64, limits: &VmLimits) -> Result<(usize, usize, usize), String> {
    if rows <= 0 || cols <= 0 {
        return Err(format!(
            "Dimensiones de Matrix inválidas: {}x{} (deben ser > 0)",
            rows, cols
        ));
    }
    let r = rows as usize;
    let c = cols as usize;
    let total = r
        .checked_mul(c)
        .ok_or_else(|| "Overflow al calcular tamaño de Matrix".to_string())?;
    limits.check_alloc(total, "Matrix")?;
    Ok((r, c, total))
}

fn into_mut_buffer_tracked(mat: MatrixData, stats: &mut MemoryStats) -> (usize, usize, Vec<f64>) {
    let (rows, cols, buf, reused) = mat.into_mut_buffer();
    if reused {
        stats.in_place_reuses += 1;
    }
    (rows, cols, buf)
}

fn into_value(rows: usize, cols: usize, buf: Vec<f64>) -> Value {
    Value::handle(NativeHandle::Matrix(MatrixData {
        rows,
        cols,
        data: Arc::new(buf),
    }))
}

fn take_matrix(val: Value, fn_name: &str) -> Result<MatrixData, String> {
    match val.as_handle() {
        Some(NativeHandle::Matrix(m)) => Ok(m.clone()),
        _ => Err(format!("{}: se esperaba un argumento Matrix", fn_name)),
    }
}

fn borrow_matrix<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a MatrixData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::Matrix(m)) => Ok(m),
        _ => Err(format!("{}: se esperaba un argumento Matrix", fn_name)),
    }
}

pub fn try_call_tensor(
    func_name: &str,
    mut args: Vec<Value>,
    stats: &mut MemoryStats,
    limits: &VmLimits,
) -> Option<Result<Value, String>> {
    match func_name {
        "matrix_zeros" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Int(r)), Some(Value::Int(c))) => {
                checked_dims(*r, *c, limits).map(|(rows, cols, _)| {
                    Value::handle(NativeHandle::Matrix(MatrixData::zeros(rows, cols)))
                })
            }
            _ => Err("matrix_zeros espera (Int, Int)".into()),
        }),
        "matrix_fill" => Some(match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::Int(r)), Some(Value::Int(c)), Some(Value::Float(v))) => {
                checked_dims(*r, *c, limits).map(|(rows, cols, _)| {
                    Value::handle(NativeHandle::Matrix(MatrixData::fill(rows, cols, *v)))
                })
            }
            _ => Err("matrix_fill espera (Int, Int, Float)".into()),
        }),
        "matrix_identity" => Some(match args.first() {
            Some(Value::Int(n)) => checked_dims(*n, *n, limits)
                .map(|(dim, _, _)| Value::handle(NativeHandle::Matrix(MatrixData::identity(dim)))),
            _ => Err("matrix_identity espera (Int)".into()),
        }),
        "matrix_from_list" => Some(match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::Int(r)), Some(Value::Int(c)), Some(Value::List(items))) => {
                match checked_dims(*r, *c, limits) {
                    Ok((rows, cols, total)) => {
                        if items.len() != total {
                            return Some(Err(format!(
                                "matrix_from_list: la lista tiene {} elementos, pero {}x{} requiere {}",
                                items.len(),
                                rows,
                                cols,
                                total
                            )));
                        }
                        let mut buf = Vec::with_capacity(total);
                        for item in items.iter() {
                            match item {
                                Value::Float(f) => buf.push(*f),
                                Value::Int(i) => buf.push(*i as f64),
                                _ => {
                                    return Some(Err(
                                        "matrix_from_list: los elementos deben ser Float".into(),
                                    ));
                                }
                            }
                        }
                        MatrixData::from_vec(rows, cols, buf)
                            .map(|m| Value::handle(NativeHandle::Matrix(m)))
                    }
                    Err(e) => Err(e),
                }
            }
            _ => Err("matrix_from_list espera (Int, Int, List[Float])".into()),
        }),
        "matrix_to_list" => Some(match borrow_matrix(args.first(), "matrix_to_list") {
            Ok(m) => {
                if let Err(e) = limits.check_alloc(m.data.len(), "List") {
                    return Some(Err(e));
                }
                Ok(Value::list(
                    m.data.iter().map(|&x| Value::Float(x)).collect(),
                ))
            }
            Err(e) => Err(e),
        }),
        "matrix_rows" => {
            Some(borrow_matrix(args.first(), "matrix_rows").map(|m| Value::Int(m.rows as i64)))
        }
        "matrix_cols" => {
            Some(borrow_matrix(args.first(), "matrix_cols").map(|m| Value::Int(m.cols as i64)))
        }
        "matrix_get" => Some(
            match (
                borrow_matrix(args.first(), "matrix_get"),
                args.get(1),
                args.get(2),
            ) {
                (Ok(m), Some(Value::Int(r)), Some(Value::Int(c))) => {
                    if *r < 0 || *c < 0 || (*r as usize) >= m.rows || (*c as usize) >= m.cols {
                        Err(format!(
                            "matrix_get: índice ({}, {}) fuera de rango para Matrix {}x{}",
                            r, c, m.rows, m.cols
                        ))
                    } else {
                        Ok(Value::Float(m.data[(*r as usize) * m.cols + (*c as usize)]))
                    }
                }
                (Err(e), _, _) => Err(e),
                _ => Err("matrix_get espera (Matrix, Int, Int)".into()),
            },
        ),
        "matrix_set" => Some({
            if args.len() != 4 {
                return Some(Err("matrix_set espera (Matrix, Int, Int, Float)".into()));
            }
            let val = match args.pop() {
                Some(Value::Float(f)) => f,
                _ => return Some(Err("matrix_set: valor debe ser Float".into())),
            };
            let col = match args.pop() {
                Some(Value::Int(c)) => c,
                _ => return Some(Err("matrix_set: col debe ser Int".into())),
            };
            let row = match args.pop() {
                Some(Value::Int(r)) => r,
                _ => return Some(Err("matrix_set: row debe ser Int".into())),
            };
            let mat = match take_matrix(args.pop().unwrap(), "matrix_set") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            if row < 0 || col < 0 || (row as usize) >= mat.rows || (col as usize) >= mat.cols {
                return Some(Err(format!(
                    "matrix_set: índice ({}, {}) fuera de rango para Matrix {}x{}",
                    row, col, mat.rows, mat.cols
                )));
            }
            let (rows, cols, mut buf) = into_mut_buffer_tracked(mat, stats);
            buf[(row as usize) * cols + (col as usize)] = val;
            Ok(into_value(rows, cols, buf))
        }),
        "matrix_scale" => Some({
            if args.len() != 2 {
                return Some(Err("matrix_scale espera (Matrix, Float)".into()));
            }
            let factor = match args.pop() {
                Some(Value::Float(f)) => f,
                _ => return Some(Err("matrix_scale: factor debe ser Float".into())),
            };
            let mat = match take_matrix(args.pop().unwrap(), "matrix_scale") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            let (rows, cols, mut buf) = into_mut_buffer_tracked(mat, stats);
            for x in &mut buf {
                *x *= factor;
            }
            Ok(into_value(rows, cols, buf))
        }),
        "matrix_relu" => Some({
            if args.len() != 1 {
                return Some(Err("matrix_relu espera (Matrix)".into()));
            }
            let mat = match take_matrix(args.pop().unwrap(), "matrix_relu") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            let (rows, cols, mut buf) = into_mut_buffer_tracked(mat, stats);
            for x in &mut buf {
                if *x < 0.0 {
                    *x = 0.0;
                }
            }
            Ok(into_value(rows, cols, buf))
        }),
        "matrix_add" | "matrix_sub" | "matrix_hadamard" => Some({
            if args.len() != 2 {
                return Some(Err(format!("{} espera (Matrix, Matrix)", func_name)));
            }
            let rhs = match take_matrix(args.pop().unwrap(), func_name) {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            let lhs = match take_matrix(args.pop().unwrap(), func_name) {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            if lhs.rows != rhs.rows || lhs.cols != rhs.cols {
                return Some(Err(format!(
                    "{}: dimensiones incompatibles ({}x{} vs {}x{})",
                    func_name, lhs.rows, lhs.cols, rhs.rows, rhs.cols
                )));
            }
            let rhs_slice = rhs.data.as_slice();
            let (rows, cols, mut buf) = into_mut_buffer_tracked(lhs, stats);
            match func_name {
                "matrix_add" => {
                    for (a, &b) in buf.iter_mut().zip(rhs_slice.iter()) {
                        *a += b;
                    }
                }
                "matrix_sub" => {
                    for (a, &b) in buf.iter_mut().zip(rhs_slice.iter()) {
                        *a -= b;
                    }
                }
                _ => {
                    for (a, &b) in buf.iter_mut().zip(rhs_slice.iter()) {
                        *a *= b;
                    }
                }
            }
            Ok(into_value(rows, cols, buf))
        }),
        "matrix_matmul" => Some({
            let a = match borrow_matrix(args.first(), "matrix_matmul") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            let b = match borrow_matrix(args.get(1), "matrix_matmul") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            let total = match a.rows.checked_mul(b.cols) {
                Some(t) => t,
                None => return Some(Err("Overflow en matrix_matmul".into())),
            };
            if let Err(e) = limits.check_alloc(total, "Matrix") {
                return Some(Err(e));
            }
            a.matmul(b)
                .map(|res| Value::handle(NativeHandle::Matrix(res)))
        }),
        "matrix_transpose" => Some(
            borrow_matrix(args.first(), "matrix_transpose")
                .map(|m| Value::handle(NativeHandle::Matrix(m.transpose()))),
        ),
        "matrix_sum" => {
            Some(borrow_matrix(args.first(), "matrix_sum").map(|m| Value::Float(m.sum())))
        }
        "matrix_dot" => Some({
            let a = match borrow_matrix(args.first(), "matrix_dot") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            let b = match borrow_matrix(args.get(1), "matrix_dot") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            a.dot(b).map(Value::Float)
        }),
        _ => None,
    }
}
