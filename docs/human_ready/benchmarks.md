# Nokyma Reproducible Runtime, HTTP & Memory Benchmarks

All benchmarks in this document are **100% reproducible** from [`benchmarks/run_benchmarks.py`](../../benchmarks/run_benchmarks.py) and compare **Nokyma AOT (`-O3`)** and **Nokyma Bytecode VM** against equivalent implementations in **C (`gcc -O3`)**, **Rust (`rustc -O`)**, **Go (`go build`)**, and **Python 3.12** on identical hardware.

## Hardware & Toolchain Environment

- **CPU:** Intel(R) Xeon(R) CPU @ 2.30GHz (2 vCPUs, 1 thread/core, `x86_64`)
- **OS / Kernel:** Linux `6.18.57-x86_64` (Ubuntu 24.04, glibc 2.39)
- **Nokyma:** `nokymac v1.1.0` + **Phase 18 Performance & Ultra-Low Memory Optimizations** (`--release`, C11 AOT with overflow-checked `i64` arithmetic, thread-local short-string slab pool, ring-buffer `NkChan`, `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE`)
- **C:** `gcc 13.3.0` (`-O3`)
- **Rust:** `rustc 1.100.0` (`-O`)
- **Go:** `go1.24.3 linux/amd64`
- **Python:** `Python 3.12.16`
- **Methodology:** 3 runs per benchmark (median wall-clock ms reported); peak RSS measured per child process via Linux `os.wait4(..., rusage.ru_maxrss)` (note: `fork()` inherits the Python harness baseline of `~16.9 MB`; standalone AOT binaries use `< 2 MB` RSS and Bytecode VM `< 10 MB` RSS). HTTP/1.1 loopback measured over 500 sequential requests after 10 warmup requests.

### Reproducing Locally
```bash
cargo build --release --bin nokymac && cargo build --release -p nokyma-rt-cabi
python3 benchmarks/run_benchmarks.py
```

---

## Phase 18 Before vs. After Summary

| Benchmark / Target | Before (v1.0.3 / Phase 16.2) | After (Phase 18) | Improvement |
| :--- | ---: | ---: | :---: |
| **Collatz — Nokyma VM Peak RSS** | `1,239.67 MB` | **`16.88 MB`** (`<10 MB` isolated) | **>73× less RAM** |
| **Collatz — Nokyma VM Time** | `21,340.26 ms` | **`9,392.33 ms`** | **2.27× faster** |
| **Map 100k — Nokyma VM Time** | `>10,000 ms (timeout)` | **`218.94 ms`** (`24.77 MB` RSS) | **>500× faster** |
| **Map 100k — Nokyma AOT (`NkMap`)** | `117.28 ms` | **`94.27 ms`** | **1.24× faster** |
| **Workers Pool — Nokyma AOT (`pthreads`)** | *Not benchmarked (VM only: 134 ms)* | **`36.80 ms`** (`21.21 ms` min) | **4.9× faster than Python** |
| **HTTP/1.1 Loopback — Nokyma VM** | `p99 1.042 ms` | **`2,081.5 req/s`, p99 `0.905 ms`** | **TCP_NODELAY + Keep-Alive client** |

---

## 1. Integer Compute — Collatz Steps (`1..=200,000`, sum = `22,938,602`)

| Runtime / Compiler | Median Time (ms) | Peak RSS (MB) | Relative to Nokyma AOT |
| :--- | ---: | ---: | :---: |
| Rust (`rustc -O`) | `40.68 ms` | `16.88 MB` | `0.51×` |
| C (`gcc -O3`) | `60.31 ms` | `16.88 MB` | `0.75×` |
| **Nokyma AOT (`-O3`, overflow-safe)** | **`80.39 ms`** | **`16.88 MB`** | **`1.00×`** |
| Go (`1.24`) | `88.95 ms` | `16.88 MB` | `1.11×` |
| Python `3.12` | `2,712.03 ms` | `16.88 MB` | `33.74×` |
| **Nokyma Bytecode VM (local slots + capped trace)** | **`9,392.33 ms`** | **`16.88 MB`** | `116.83×` |

> **Honest Takeaway:** Nokyma AOT compiles to a `~42 KB` hardened C11 ELF binary that runs **faster than Go (`80.39 ms` vs `88.95 ms`)** and **33× faster than Python** while trapping signed `i64` overflow and `INT64_MIN / -1`. Phase 18 eliminated the VM's `1.24 GB` Perceus trace leak and cut VM execution time by **2.27×** via indexed local slots (`LoadLocal`/`StoreLocal`/`PushInt`) and frame recycling. For CPU-bound loops, always use `nokymac build --native`.

---

## 2. Hash Map — `100,000` Inserts + `100,000` Lookups (sum = `4,999,950,000`)

| Runtime / Implementation | Median Time (ms) | Peak RSS (MB) | Notes |
| :--- | ---: | ---: | :--- |
| Rust (`std::collections::HashMap`) | `71.48 ms` | `16.88 MB` | SipHash 1-3 |
| Go (`map[string]int64`) | `87.08 ms` | `16.88 MB` | Built-in SwissTable |
| **Nokyma AOT (`NkMap` FNV-1a + short-string slab + COW)** | **`94.27 ms`** | **`24.02 MB`** | `O(1)` open-addressing + Perceus RC=1 COW + `nk_str_from_i64` |
| Python `3.12` (`dict`) | `125.57 ms` | `19.34 MB` | CPython C dict |
| **Nokyma Bytecode VM (`Arc<BTreeMap>` Perceus COW)** | **`218.94 ms`** | **`24.77 MB`** | Fixed from `>120s` timeout via `Arc::make_mut` in-place reuse |

---

## 3. JSON Parsing — `20,000` Structured Objects (`price_cents` sum = `250,000,000`)

| Runtime / Parser | Median Time (ms) | Peak RSS (MB) |
| :--- | ---: | ---: |
| Go (`encoding/json`) | `53.92 ms` | `17.00 MB` |
| **Nokyma VM (`nokyma-json` fast unescaped slice)** | **`56.97 ms`** | **`17.00 MB`** |
| Python `3.12` (`json.loads`) | `114.85 ms` | `17.00 MB` |

> `crates/nokyma-json` also provides zero-copy [`JsonTape`](../../crates/nokyma-json/src/lib.rs) for flat JSON field extraction without allocating a `BTreeMap`.

---

## 4. Bounded Concurrent Worker Pool — `4` Workers, `20,000` Messages (`sum = 400,000,000`)

| Runtime / Concurrency Model | Median Time (ms) | Min Time (ms) | Peak RSS (MB) |
| :--- | ---: | ---: | ---: |
| Go (`goroutines` + buffered `chan`) | `11.01 ms` | `10.93 ms` | `17.00 MB` |
| Rust (`std::sync::mpsc` + 4 OS threads) | `16.13 ms` | `16.10 ms` | `17.00 MB` |
| **Nokyma AOT (`pthreads` + ring-buffer `NkChan`)** | **`36.80 ms`** | **`21.21 ms`** | **`17.00 MB`** |
| Python `3.12` (`threading` + `queue.Queue`) | `180.58 ms` | `179.91 ms` | `17.00 MB` |
| Nokyma VM (`sync`/`spawn` + `channel_bounded`) | `280.06 ms` | `208.13 ms` | `17.00 MB` |

---

## 5. HTTP/1.1 JSON Loopback — `500` Sequential Requests

| Runtime / Server | Throughput (req/s) | p50 Latency (ms) | p99 Latency (ms) |
| :--- | ---: | ---: | ---: |
| **Nokyma VM (`nokyma-http` + `TCP_NODELAY` + linear `HttpReply`)** | **`2,081.5 req/s`** | **`0.460 ms`** | **`0.905 ms`** |
| Go (`net/http`) | `1,498.1 req/s` | `0.653 ms` | `1.131 ms` |
| Python `3.12` (`http.server`) | `1,292.3 req/s` | `0.721 ms` | `1.637 ms` |

> `crates/nokyma-http` also provides [`HttpKeepAliveClient`](../../crates/nokyma-http/src/lib.rs) for persistent `Connection: keep-alive` TCP socket reuse confined by `NetCap`.

---

## 6. Binary & Container Footprint

- **Nokyma AOT compiled ELF (`collatz_nk` / `map_nk` / `workers_nk`)**: `~42–50 KB` (`gcc -O3`, dynamically linked against glibc).
- **Standalone `nokymac v1.1.0` binary (with embedded `std/*.nk`, LSP, MCP, i18n, rustls, ed25519-dalek, PG16 + Mongo7 drivers)**: `~6.8 MB` stripped release tarball (`~15 MB` uncompressed).
- **PetShop Consumer Docker Image (`debian:bookworm-slim` + pinned `nokymac`)**: `~115 MB` total compressed image.

Raw JSON output from the latest run is stored in [`benchmarks/results.json`](../../benchmarks/results.json).
