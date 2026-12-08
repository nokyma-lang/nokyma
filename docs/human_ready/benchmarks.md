> 🇬🇧 **English** | [🇪🇸 Español](benchmarks.es.md)

# Nokyma Reproducible Runtime, HTTP & Memory Benchmarks

All benchmarks in this document are **100% reproducible** from [`benchmarks/run_benchmarks.py`](../../benchmarks/run_benchmarks.py) and compare **Nokyma AOT (`-O3`)** and **Nokyma Bytecode VM** against equivalent implementations in **C (`gcc -O3`)**, **Rust (`rustc -O`)**, **Go (`go build`)**, and **Python 3.12** on identical hardware.

> **Honest AOT vs. VM Runtime Boundary:**
> - **Nokyma AOT (`nokymac build --native`)** compiles compute, `Map`, zero-copy RFC 8259 JSON, SIMD `Matrix`, and `pthreads` concurrency (with `setjmp` task isolation) to `~50 KB` `-O3` ELF binaries using **`0.50–0.75 MB` RSS**. It does **not** execute full enterprise I/O (`pg_*`, `mongo_*`, `http_listen`/`http_respond`, closures).
> - **Nokyma Bytecode VM (`nokymac run`)** executes all 213 enterprise I/O primitives (HTTP/TLS, PostgreSQL 16, MongoDB 7 with SCRAM-SHA-256, SFTP, Email, KV, Queue, closures) in **`~4–5 MB` RSS**. It is a non-JIT bytecode interpreter (slower than Python on pure CPU loops, fast on I/O & JSON). For native full-stack codegen, use `nokymac build --emit-rust`.

## Hardware & Toolchain Environment

- **CPU:** Intel(R) Xeon(R) CPU @ 2.30GHz (2 vCPUs, 1 thread/core, `x86_64`)
- **OS / Kernel:** Linux `6.18.57-x86_64` (Ubuntu 24.04, glibc 2.39)
- **Nokyma:** `nokymac v1.1.0+` (Phase 20: isolated `/usr/bin/time -f '%M'` RSS measurement, overflow-checked `i64` arithmetic by default, single-thread non-atomic RC, immortal `.rodata` string literals, FxHash64 `NkMap`, inline `NkEnum` slab pool, native zero-copy RFC 8259 JSON parser, `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE`)
- **C:** `gcc 13.3.0` (`-O3`) · **Rust:** `rustc 1.100.0` (`-O`) · **Go:** `go1.24.3 linux/amd64` · **Python:** `Python 3.12.16`
- **Methodology:** 3 runs per benchmark (median wall-clock ms reported); **isolated child peak RSS measured via GNU `/usr/bin/time -f '%M'`** (zero parent-harness `fork()` contamination). HTTP/1.1 loopback measured over 500 sequential requests after 10 warmup requests.

### Reproducing Locally
```bash
cargo build --release --bin nokymac && cargo build --release -p nokyma-rt-cabi
python3 benchmarks/run_benchmarks.py
```

---

## 1. JSON Parsing — `20,000` Structured Objects (`price_cents` sum = `250,000,000`) — **#1 Speed & #1 Memory**

| Runtime / Parser | Median Time (ms) | Isolated Peak RSS (MB) |
| :--- | ---: | ---: |
| **Nokyma AOT (native zero-copy C11 RFC 8259)** | **`16.52 ms`** | **`0.62 MB`** |
| Go (`encoding/json`) | `57.61 ms` | `6.21 MB` |
| **Nokyma VM (`nokyma-json`)** | **`57.74 ms`** | **`4.19 MB`** |
| Python `3.12` (`json.loads`) | `115.04 ms` | `8.38 MB` |

---

## 2. HTTP/1.1 JSON Loopback — `500` Sequential Requests — **#1 Throughput**

| Runtime / Server | Throughput (req/s) | p50 Latency (ms) | p99 Latency (ms) |
| :--- | ---: | ---: | ---: |
| **Nokyma VM (`nokyma-http` + `TCP_NODELAY` + linear `HttpReply`)** | **`1,996.0 req/s`** | **`0.462 ms`** | **`2.609 ms`** |
| Python `3.12` (`http.server`) | `1,351.6 req/s` | `0.714 ms` | `1.477 ms` |
| Go (`net/http`) | `1,265.6 req/s` | `0.731 ms` | `1.333 ms` |

---

## 3. Integer Compute — Collatz Steps (`1..=200,000`, sum = `22,938,602`)

| Runtime / Compiler | Median Time (ms) | Isolated Peak RSS (MB) | Notes |
| :--- | ---: | ---: | :--- |
| Rust (`rustc -O`) | `42.07 ms` | `0.93 MB` | Overflow checks disabled in release |
| C (`gcc -O3`) | `58.48 ms` | `0.50 MB` | Signed overflow is UB |
| **Nokyma AOT (`-O3`, overflow-safe)** | **`83.90 ms`** | **`0.50 MB`** | **Ties C in RSS (`0.50 MB`)**, beats Go (`89.06 ms`), traps signed overflow |
| Go (`1.24`) | `89.06 ms` | `1.77 MB` | Wrapping two's complement |
| Python `3.12` | `2,851.46 ms` | `7.12 MB` | Interpreted |
| **Nokyma Bytecode VM** | **`9,485.75 ms`** | **`4.10 MB`** | Non-JIT interpreter (slower than Python on CPU loops; fixed from `1,239.67 MB` RSS) |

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
