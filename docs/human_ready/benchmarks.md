> 🇬🇧 **English** | [🇪🇸 Español](benchmarks.es.md)

# Nokyma Reproducible Runtime, HTTP & Memory Benchmarks

All benchmarks in this document are **100% reproducible** from [`benchmarks/run_benchmarks.py`](../../benchmarks/run_benchmarks.py) and compare **Nokyma AOT (`-O3`)** and **Nokyma Bytecode VM** against equivalent implementations in **C (`gcc -O3`)**, **Rust (`rustc -O`)**, **Go (`go build`)**, and **Python 3.12** on identical hardware.

> **Honest AOT vs. VM Runtime Boundary (`v3.0.0` / `ADR-001`):**
> - **Nokyma Bytecode VM (`nokymac run`)** is the default production runtime for all 349 I/O primitives (HTTP/TLS, PostgreSQL 16, MongoDB 7, KV, MCP, A2A) via memory-safe Rust drivers — achieving **`0.79x Go` p50** (`819.4 req/s`) on HTTP/1.1 + `json_decode` + ACID TX, and beating Python 3.12 on pure CPU loops.
> - **Nokyma C11 AOT (`nokymac build --native`)** compiles compute, `Map`, zero-copy RFC 8259 JSON (`0.19x Go`), SIMD `Matrix`, first-class closures, and `pthreads` concurrency to `~52–80 KB` `-O3` ELF binaries (`1.01x Go` on Collatz).
> - **Deterministic WASM (`nokymac build --target wasm`)** executes untrusted agent plugins under `nokyma.wasm_policy.v1` with unified `max_steps` and `max_memory_bytes` budgets.

## 0. Current `v3.0.0` (`ADR-001`) Reproducible Baseline

- **Compiler / Commit:** `nokymac v3.0.0` (baseline commit `fcd03ca`, see [`ADR-001`](../architecture/ADR-001-aot-vs-vm-jit-fast-io.md))
- **Hardware & Toolchain:** Linux `x86_64`, 4 vCPUs, Ubuntu 24.04 (`glibc 2.39`), Go `1.24.3`, Python `3.12`
- **Methodology:** 5 runs + 1 warmup via `python3 benchmarks/run_benchmarks.py --workloads http_json,fullstack_http_pg,compute_collatz,map_100k,json_parse --runs 5 --warmup 1 --nokymac target/release/nokymac`

| Workload | Runtime | p50 / Throughput | p95 | Ratio vs. Go `1.24.3` (p50) |
| :--- | :--- | :---: | :---: | :---: |
| **`fullstack_http_pg`** (HTTP/1.1 + `json_decode` + ACID TX, 120 reqs, c=4) | **Nokyma VM** | **`819.4 req/s` (`4.18 ms`)** | **`7.97 ms`** | **`0.79x`** (Go: `694.6 req/s`, `5.31 ms`) |
| **`http_json`** (HTTP/1.1 JSON API, 500 reqs) | **Nokyma VM** | **`1,468.3 req/s` (`0.60 ms`)** | **`0.99 ms`** | **`0.80x`** (Go: `1,234.7 req/s`, `0.75 ms`) |
| **`json_parse`** (250k parses) | **Nokyma AOT (zero-copy)** | **`11.27 ms`** | **`11.72 ms`** | **`0.19x`** (Go: `59.78 ms`) |
| **`json_parse`** (250k parses) | **Nokyma VM (`nokyma-json`)** | **`59.55 ms`** | **`72.92 ms`** | **`1.00x`** (Go: `59.78 ms`) |
| **`compute_collatz`** | **Nokyma AOT (`-O3`)** | **`91.01 ms`** | **`113.37 ms`** | **`1.01x`** (Go: `90.27 ms`) |
| **`map_100k`** | **Nokyma AOT (`NkMap`)** | **`132.71 ms`** | **`151.21 ms`** | **`1.66x`** (Go: `80.08 ms`) |

> **Honest Note:** Tight pure-Nokyma arithmetic loops inside `BytecodeVm` run at interpreter speed (`1,489 ms` vs `90.27 ms` Go on Collatz; `~1.8x` faster than Python 3.12). Use `nokymac build --native` for CPU-bound batch kernels.

---

## Historical Detailed RSS & Worker-Pool Baseline (`v1.4.0`)

The detailed RSS and worker-pool tables below were recorded on `nokymac v1.4.0` (4 vCPUs, Ubuntu 24.04, glibc 2.39, 5 runs + 1 warmup, Gate E SLOs in [`benchmarks/slos.json`](../../benchmarks/slos.json)) and are retained for isolated peak-RSS transparency:

### Reproducing Locally
```bash
cargo build --release --bin nokymac && cargo build --release -p nokyma-rt-cabi
python3 benchmarks/run_benchmarks.py --nokyma-only --runs 5 --warmup 1 --nokymac target/release/nokymac --check-slo benchmarks/slos.json
```

---

## 1. JSON Parsing — `20,000` Structured Objects (`price_cents` sum = `250,000,000`)

| Runtime / Parser | Median Time (ms) | p95 Time (ms) |
| :--- | ---: | ---: |
| **Nokyma AOT (native zero-copy C11 RFC 8259)** | **`10.80 ms`** | **`10.91 ms`** |
| **Nokyma VM (`nokyma-json`)** | **`51.93 ms`** | **`57.22 ms`** |
| Go (`encoding/json`, reference) | `57.61 ms` | — |
| Python `3.12` (`json.loads`, reference) | `115.04 ms` | — |

---

## 2. Full-Stack HTTP/1.1 + `json_decode[T]` + Transactional KV (`120` reqs, concurrency `4`)

| Runtime / Server | Throughput (req/s) | p50 Latency (ms) | p95 Latency (ms) | p99 Latency (ms) |
| :--- | ---: | ---: | ---: | ---: |
| **Nokyma VM (`nokyma-http` + `json_decode[T]` + KV TX)** | **`1,133.4 req/s`** | **`3.12 ms`** | **`5.18 ms`** | **`6.45 ms`** |

---

## 3. Integer Compute — Collatz Steps (`1..=200,000`, sum = `22,938,602`)

| Runtime / Compiler | Median Time (ms) | p95 Time (ms) | Notes |
| :--- | ---: | ---: | :--- |
| **Nokyma AOT (`-O3`, overflow-safe, zero-checkpoint fast-path)** | **`87.92 ms`** | **`88.13 ms`** | **4.5× faster than v1.3.0** (`~400 ms` before Phase 36d P1 fix); traps signed overflow |
| **Nokyma Bytecode VM (`v1.4.0`)** | **`1,544.07 ms`** | **`1,581.98 ms`** | **5.73× faster than v1.3.0** (`8.0 s` → `1.54 s`); beats Python 3.12 (`2,851 ms`) |
| Python `3.12` (reference) | `2,851.46 ms` | — | Interpreted |

---

## 4. Hash Map — `100,000` Inserts + `100,000` Lookups (sum = `4,999,950,000`)

| Runtime / Implementation | Median Time (ms) | Isolated Peak RSS (MB) | Notes |
| :--- | ---: | ---: | :--- |
| Go (`map[string]int64`) | `54.51 ms` | `8.64 MB` | Built-in SwissTable |
| Rust (`std::collections::HashMap`) | `73.17 ms` | `8.99 MB` | SipHash 1-3 |
| **Nokyma AOT (`NkMap` FxHash64 + Single-Thread RC + COW)** | **`104.36 ms`** | **`23.24 MB`** | ASan/UBSan verified zero leaks |
| Python `3.12` (`dict`) | `130.79 ms` | `19.34 MB` | CPython C dict |
| **Nokyma Bytecode VM (`Arc<BTreeMap>` Perceus COW)** | **`238.37 ms`** | **`24.79 MB`** | Fixed from `>120s` timeout |

---

## 5. Bounded Concurrent Worker Pool — `4` Workers, `20,000` Messages (`sum = 400,000,000`)

| Runtime / Concurrency Model | Median Time (ms) | Isolated Peak RSS (MB) |
| :--- | ---: | ---: |
| Go (`goroutines` + buffered `chan`) | `10.98 ms` | `1.77 MB` |
| Rust (`std::sync::mpsc` + 4 OS threads) | `21.18 ms` | `1.11 MB` |
| **Nokyma AOT (`pthreads` + `NkEnum` slab + `NkChan`)** | **`60.71 ms`** (`47.19 ms` min) | **`0.75 MB`** *(lowest RSS)* |
| **Nokyma VM (`sync`/`spawn` + `channel_bounded`)** | **`133.29 ms`** | **`4.82 MB`** |
| Python `3.12` (`threading` + `queue.Queue`) | `192.55 ms` | `8.12 MB` |

> Verified **0 data races** under ThreadSanitizer (`-fsanitize=thread`).

---

## 6. Binary & Container Footprint

- **Nokyma AOT compiled ELF (`collatz_nk` / `map_nk` / `json_nk` / `workers_nk`)**: `~52–62 KB` (`gcc -O3`, `0.50–0.75 MB` RSS).
- **Standalone `nokymac` binary**: `~6.8 MB` stripped release tarball (`~4.1 MB` RSS at runtime).
- **PetShop Consumer Docker Image (`debian:bookworm-slim` + pinned `nokymac`)**: `~115 MB` total compressed image.

Raw JSON output from the latest run is stored in [`benchmarks/results.json`](../../benchmarks/results.json).
