# Benchmarks Comparativos — Nokyma Native AOT (`-O3` SIMD) vs C, Rust, Go y Python

Todos los números de esta página son 100% reproducibles ejecutando [`benches/run_benchmarks.sh`](../../benches/run_benchmarks.sh) sobre Linux `x86_64` (`gcc 13.3`, `rustc 1.100`, `go 1.24.3`, `Python 3.12.16`).

---

## 1. Arquitectura del Backend Nativo AOT (`nokymac build --native`)

El módulo [`src/codegen/`](../../src/codegen/mod.rs) traduce `Nokyma IR` (con las instrucciones `Dup`, `Drop` y `Move` de **Perceus** ya resueltas estáticamente y sin recolector de basura) hacia ISO C11 compilado con `-std=c11 -O3 -march=native -fno-math-errno`:

1. **Especialización Escalar sin Boxing (`nk_raw_*`):** funciones puramente escalares (`Int`, `Float`, `Bool`, recursión, `while` y contratos `requires`/`ensures`/`where`) operan directamente en registros hardware `int64_t` / `double` / `bool`.
2. **Reutilización In-Place Perceus (`rc == 1`):** cuando una `unique Matrix` se consume por última vez (`MoveVar`), `nk_mat_into_mut` muta el buffer `double*` directamente sin `malloc`/`memcpy`.
3. **Kernels SIMD por Bloques (`32x32` + `restrict`):** `matrix_matmul`, `matrix_add`, `matrix_scale`, `matrix_relu`, `matrix_sum` y `matrix_dot` permiten al optimizador emitir instrucciones vectoriales FMA (`AVX2`/`NEON`).

---

## 2. Resultados Medidos

### Benchmark 1: Algorítmico (`fib(36) + Collatz(1..100_000)`) — [`demo/aot_benchmarks/fib_collatz.nk`](../../demo/aot_benchmarks/fib_collatz.nk)

| Implementación | Tiempo Total | Speedup vs Python | Verificación de Salida |
| :--- | ---: | ---: | :---: |
| **C11 (`gcc -O3 -march=native`)** | `70.05 ms` | `74.6x` | `25684192` |
| **Nokyma Native AOT (`nokymac build --native`, con contratos activos)** | **`98.84 ms`** | **`52.9x`** | `25684192` |
| **Rust (`rustc -C opt-level=3 -C target-cpu=native`)** | `98.94 ms` | `52.8x` | `25684192` |
| **Go 1.24 (`go build`)** | `177.56 ms` | `29.4x` | `25684192` |
| **Python 3.12 (`CPython`)** | `5,225.11 ms` | `1.0x` | `25684192` |

### Benchmark 2: Álgebra Matricial Densa (`10x MatMul 256x256 f64`) — [`demo/aot_benchmarks/matmul_simd.nk`](../../demo/aot_benchmarks/matmul_simd.nk)

| Implementación | Tiempo Total | Speedup vs Python | Verificación de Salida |
| :--- | ---: | ---: | :---: |
| **C11 (`gcc -O3 -march=native`)** | `52.41 ms` | `1,069.6x` | `335544320` |
| **Nokyma Native AOT (`-O3` SIMD + Perceus Zero-Copy)** | **`87.39 ms`** | **`641.5x`** | `335544320` |
| **Nokyma Bytecode VM (`nokyma-tensor` Parallel SIMD, incluye compilación)** | **`123.78 ms`** | **`452.9x`** | `335544320` |
| **Python 3.12 (`CPython` puro)** | `56,059.74 ms` | `1.0x` | `335544320` |

---

## 3. Cómo Reproducir

```bash
# Compilar cualquier programa .nk a binario nativo ELF optimizado
cargo run --release -- build --native -o mi_binario demo/aot_benchmarks/fib_collatz.nk
./mi_binario

# Inspeccionar el código C11 + Perceus generado
cargo run --release -- build --emit-c demo/aot_benchmarks/matmul_simd.nk

# Ejecutar la comparativa completa frente a C, Rust, Go y Python
bash benches/run_benchmarks.sh
```

---

## Phase 9.4 — Full-Stack Enterprise AOT Binary Benchmark (`v0.9.0`)

Workload: [`benchmarks/microservice_aot/order_pricing_aot.nk`](../../benchmarks/microservice_aot/order_pricing_aot.nk) — 1,000 iterations of RFC 8259 `json_parse` + `?` + `Map[String, String]` pipeline + exact ISO 4217 `Money` CLDR formatting + IANA timezone ISO-8601 formatting, compiled to a standalone native ELF binary (`nokymac build --native` + `libnokyma_rt_cabi.a` + `strip`):

| Metric | Measured Result (`nokymac` v0.9.0 AOT `-O3`) |
| :--- | :--- |
| **Stripped ELF Binary Size** | **1.4 MB** (`1,451,264` bytes) |
| **1,000 Enterprise Quotes Total** | **8 ms** (`~8 µs/quote`, ~125k quotes/sec single-thread) |
| **Container Target** | `gcr.io/distroless/cc-debian12:nonroot` ([`demo/pet_shop/Dockerfile.aot`](../../demo/pet_shop/Dockerfile.aot)) |
