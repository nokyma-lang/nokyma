> [🇬🇧 English](benchmarks.md) | 🇪🇸 **Español**

# Benchmarks Reproducibles de Runtime, HTTP y Memoria de Nokyma

Todos los benchmarks de este documento son **100% reproducibles** con [`benchmarks/run_benchmarks.py`](../../benchmarks/run_benchmarks.py) y comparan **Nokyma AOT (`-O3`)** y **Nokyma Bytecode VM** frente a implementaciones equivalentes en **C (`gcc -O3`)**, **Rust (`rustc -O`)**, **Go (`go build`)** y **Python 3.12** en el mismo hardware.

> **Frontera Honesta AOT vs. VM (`v3.0.0` / `ADR-001`):**
> - **Nokyma Bytecode VM (`nokymac run`)** es el runtime por defecto en producción para las 349 primitivas de E/S (HTTP/TLS, PostgreSQL 16, MongoDB 7, KV, MCP, A2A) mediante drivers Rust seguros en memoria — alcanzando **`0.79x Go` en p50** (`819.4 req/s`) en HTTP/1.1 + `json_decode` + TX ACID, y superando a Python 3.12 en bucles puros de CPU.
> - **Nokyma C11 AOT (`nokymac build --native`)** compila cómputo, `Map`, JSON RFC 8259 zero-copy (`0.19x Go`), `Matrix` SIMD, closures de primera clase y concurrencia `pthreads` a binarios ELF `-O3` de `~52–80 KB` (`1.01x Go` en Collatz).
> - **WASM Determinista (`nokymac build --target wasm`)** ejecuta plugins generados por agentes bajo `nokyma.wasm_policy.v1` con límites unificados de `max_steps` y `max_memory_bytes`.

## 0. Línea Base Actual `v3.0.0` (`ADR-001`)

- **Compilador / Commit:** `nokymac v3.0.0` (commit base `fcd03ca`, ver [`ADR-001`](../architecture/ADR-001-aot-vs-vm-jit-fast-io.md))
- **Hardware y Toolchain:** Linux `x86_64`, 4 vCPUs, Ubuntu 24.04 (`glibc 2.39`), Go `1.24.3`, Python `3.12`
- **Metodología:** 5 ejecuciones + 1 calentamiento con `python3 benchmarks/run_benchmarks.py --workloads http_json,fullstack_http_pg,compute_collatz,map_100k,json_parse --runs 5 --warmup 1 --nokymac target/release/nokymac`

| Carga de Trabajo | Runtime | p50 / Throughput | p95 | Ratio vs. Go `1.24.3` (p50) |
| :--- | :--- | :---: | :---: | :---: |
| **`fullstack_http_pg`** (HTTP/1.1 + `json_decode` + TX ACID, 120 reqs, c=4) | **Nokyma VM** | **`819.4 req/s` (`4.18 ms`)** | **`7.97 ms`** | **`0.79x`** (Go: `694.6 req/s`, `5.31 ms`) |
| **`http_json`** (API JSON HTTP/1.1, 500 reqs) | **Nokyma VM** | **`1,468.3 req/s` (`0.60 ms`)** | **`0.99 ms`** | **`0.80x`** (Go: `1,234.7 req/s`, `0.75 ms`) |
| **`json_parse`** (250k parseos) | **Nokyma AOT (zero-copy)** | **`11.27 ms`** | **`11.72 ms`** | **`0.19x`** (Go: `59.78 ms`) |
| **`json_parse`** (250k parseos) | **Nokyma VM (`nokyma-json`)** | **`59.55 ms`** | **`72.92 ms`** | **`1.00x`** (Go: `59.78 ms`) |
| **`compute_collatz`** | **Nokyma AOT (`-O3`)** | **`91.01 ms`** | **`113.37 ms`** | **`1.01x`** (Go: `90.27 ms`) |
| **`map_100k`** | **Nokyma AOT (`NkMap`)** | **`132.71 ms`** | **`151.21 ms`** | **`1.66x`** (Go: `80.08 ms`) |

> **Nota Honesta:** Los bucles aritméticos puros dentro de `BytecodeVm` corren a velocidad de intérprete (`1,489 ms` frente a `90.27 ms` de Go en Collatz; `~1.8x` más rápido que Python 3.12). Para cómputo intensivo usa `nokymac build --native`.

---

## Línea Base Histórica de RSS Aislado y Pool de Workers (`v1.1.0+`)

Las tablas detalladas de RSS pico aislado por proceso (`/usr/bin/time -f '%M'`) y pool de workers que aparecen a continuación corresponden a la medición histórica inicial (`nokymac v1.1.0+`, 2 vCPUs Xeon @ 2.30GHz, Ubuntu 24.04) y se conservan como referencia histórica de huella de memoria:

### Reproducir Localmente
```bash
cargo build --release --bin nokymac && cargo build --release -p nokyma-rt-cabi
python3 benchmarks/run_benchmarks.py --nokyma-only --runs 5 --warmup 1 --nokymac target/release/nokymac --check-slo benchmarks/slos.json
```

---

## 1. Parseo JSON — `20,000` Objetos Estructurados (`price_cents` suma = `250,000,000`) — **#1 Velocidad y #1 Memoria**

| Runtime / Parser | Mediana (ms) | RSS Pico Aislado (MB) |
| :--- | ---: | ---: |
| **Nokyma AOT (C11 RFC 8259 zero-copy nativo)** | **`16.52 ms`** | **`0.62 MB`** |
| Go (`encoding/json`) | `57.61 ms` | `6.21 MB` |
| **Nokyma VM (`nokyma-json`)** | **`57.74 ms`** | **`4.19 MB`** |
| Python `3.12` (`json.loads`) | `115.04 ms` | `8.38 MB` |

---

## 2. Loopback HTTP/1.1 JSON — `500` Peticiones Secuenciales — **#1 Throughput**

| Runtime / Servidor | Throughput (req/s) | Latencia p50 (ms) | Latencia p99 (ms) |
| :--- | ---: | ---: | ---: |
| **Nokyma VM (`nokyma-http` + `TCP_NODELAY` + `HttpReply` lineal)** | **`1,996.0 req/s`** | **`0.462 ms`** | **`2.609 ms`** |
| Python `3.12` (`http.server`) | `1,351.6 req/s` | `0.714 ms` | `1.477 ms` |
| Go (`net/http`) | `1,265.6 req/s` | `0.731 ms` | `1.333 ms` |

---

## 3. Cómputo Entero — Pasos de Collatz (`1..=200,000`, suma = `22,938,602`)

| Runtime / Compilador | Mediana (ms) | RSS Pico Aislado (MB) | Notas |
| :--- | ---: | ---: | :--- |
| Rust (`rustc -O`) | `42.07 ms` | `0.93 MB` | Checks de overflow desactivados en release |
| C (`gcc -O3`) | `58.48 ms` | `0.50 MB` | Signed overflow es UB |
| **Nokyma AOT (`-O3`, overflow-safe)** | **`83.90 ms`** | **`0.50 MB`** | **Empata con C en RSS (`0.50 MB`)**, supera a Go (`89.06 ms`), trampa de overflow activa |
| Go (`1.24`) | `89.06 ms` | `1.77 MB` | Complemento a dos envolvente |
| Python `3.12` | `2,851.46 ms` | `7.12 MB` | Interpretado |
| **Nokyma Bytecode VM** | **`9,485.75 ms`** | **`4.10 MB`** | Intérprete sin JIT (más lento que Python en bucles CPU; corregido desde `1,239.67 MB` RSS) |

---

## 4. Mapa Hash — `100,000` Inserciones + `100,000` Consultas (suma = `4,999,950,000`)

| Runtime / Implementación | Mediana (ms) | RSS Pico Aislado (MB) | Notas |
| :--- | ---: | ---: | :--- |
| Go (`map[string]int64`) | `54.51 ms` | `8.64 MB` | SwissTable nativo |
| Rust (`std::collections::HashMap`) | `73.17 ms` | `8.99 MB` | SipHash 1-3 |
| **Nokyma AOT (`NkMap` FxHash64 + RC single-thread + COW)** | **`104.36 ms`** | **`23.24 MB`** | Verificado 0 leaks con ASan/UBSan |
| Python `3.12` (`dict`) | `130.79 ms` | `19.34 MB` | `dict` en C de CPython |
| **Nokyma Bytecode VM (`Arc<BTreeMap>` Perceus COW)** | **`238.37 ms`** | **`24.79 MB`** | Corregido desde timeout `>120s` |

---

## 5. Pool de Workers Concurrente — `4` Workers, `20,000` Mensajes (`suma = 400,000,000`)

| Runtime / Modelo de Concurrencia | Mediana (ms) | RSS Pico Aislado (MB) |
| :--- | ---: | ---: |
| Go (`goroutines` + `chan` con buffer) | `10.98 ms` | `1.77 MB` |
| Rust (`std::sync::mpsc` + 4 hilos OS) | `21.18 ms` | `1.11 MB` |
| **Nokyma AOT (`pthreads` + slab `NkEnum` + `NkChan`)** | **`60.71 ms`** (`47.19 ms` mín.) | **`0.75 MB`** *(menor RSS)* |
| **Nokyma VM (`sync`/`spawn` + `channel_bounded`)** | **`133.29 ms`** | **`4.82 MB`** |
| Python `3.12` (`threading` + `queue.Queue`) | `192.55 ms` | `8.12 MB` |

> Verificado con **0 data races** bajo ThreadSanitizer (`-fsanitize=thread`).

---

## 6. Huella de Binarios y Contenedores

- **ELF compilado AOT (`collatz_nk` / `map_nk` / `json_nk` / `workers_nk`)**: `~52–62 KB` (`gcc -O3`, `0.50–0.75 MB` RSS).
- **Binario standalone `nokymac`**: `~6.8 MB` comprimido (`~4.1 MB` RSS en ejecución).
- **Imagen Docker PetShop (`debian:bookworm-slim` + `nokymac` fijado)**: `~115 MB` total comprimida.

Salida JSON cruda de la última ejecución en [`benchmarks/results.json`](../../benchmarks/results.json).
