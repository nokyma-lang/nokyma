# Nokyma Reproducible Runtime, HTTP & Memory Benchmarks

All benchmarks in this document are **100% reproducible** from [`benchmarks/run_benchmarks.py`](../../benchmarks/run_benchmarks.py) and compare **Nokyma AOT (`-O3`)** and **Nokyma Bytecode VM** against equivalent implementations in **C (`gcc -O3`)**, **Rust (`rustc -O`)**, **Go (`go build`)**, and **Python 3.12** on identical hardware.

## Hardware & Toolchain Environment

- **CPU:** Intel(R) Xeon(R) CPU @ 2.30GHz (2 vCPUs, 1 thread/core, `x86_64`)
- **OS / Kernel:** Linux `6.18.57-x86_64` (Ubuntu 24.04, glibc 2.39)
- **Nokyma:** `nokymac v1.0.3` (`--release`, C11 AOT with overflow-checked `i64` arithmetic + `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE`)
- **C:** `gcc 13.3.0` (`-O3`)
- **Rust:** `rustc 1.100.0` (`-O`)
- **Go:** `go1.24.3 linux/amd64`
- **Python:** `Python 3.12.16`
- **Methodology:** 3 runs per benchmark (median wall-clock ms reported); peak RSS measured per child process via Linux `os.wait4(..., rusage.ru_maxrss)`. HTTP/1.1 loopback measured over 500 sequential requests after 10 warmup requests.

### Reproducing Locally
```bash
cargo build --release --bin nokymac && cargo build --release -p nokyma-rt-cabi
python3 benchmarks/run_benchmarks.py
```

---

## 1. Integer Compute — Collatz Steps (`1..=200,000`, sum = `22,938,602`)

| Runtime / Compiler | Median Time (ms) | Peak RSS (MB) | Relative to Nokyma AOT |
| :--- | ---: | ---: | :---: |
| Rust (`rustc -O`) | `39.87 ms` | `16.75 MB` | `0.61×` |
| C (`gcc -O3`) | `58.54 ms` | `16.75 MB` | `0.89×` |
| **Nokyma AOT (`-O3`, overflow-safe)** | **`65.70 ms`** | **`16.88 MB`** | **`1.00×`** |
| Go (`1.24`) | `114.71 ms` | `16.88 MB` | `1.75×` |
| Python `3.12` | `2,654.72 ms` | `17.00 MB` | `40.41×` |
| Nokyma Bytecode VM (non-JIT) | `21,340.26 ms` | `1,239.67 MB` | `324.81×` |

> **Honest Takeaway:** Nokyma AOT compiles to a `~40 KB` hardened C11 ELF binary that runs **1.75× faster than Go** and **40× faster than Python** while still trapping signed `i64` overflow and `INT64_MIN / -1`. For CPU-bound loops, always use `nokymac build --native` rather than the Bytecode VM.

---

## 2. Hash Map — `100,000` Inserts + `100,000` Lookups (sum = `4,999,950,000`)

| Runtime / Implementation | Median Time (ms) | Peak RSS (MB) | Notes |
| :--- | ---: | ---: | :--- |
| Go (`map[string]int64`) | `65.11 ms` | `17.00 MB` | Built-in SwissTable |
| Rust (`std::collections::HashMap`) | `88.00 ms` | `17.00 MB` | SipHash 1-3 |
| **Nokyma AOT (`NkMap` FNV-1a + RC=1 COW)** | **`117.28 ms`** | **`21.38 MB`** | `O(1)` open-addressing + Perceus in-place COW |
| Python `3.12` (`dict`) | `135.94 ms` | `19.34 MB` | CPython C dict |
| Nokyma Bytecode VM | `>10,000 ms (timeout)` | — | Known limitation: VM `map_set` clones `BTreeMap` (`O(N^2)` for 100k inserts); use AOT for large maps |

---

## 3. JSON Parsing — `20,000` Structured Objects (`price_cents` sum = `250,000,000`)

| Runtime / Parser | Median Time (ms) | Peak RSS (MB) |
| :--- | ---: | ---: |
| Go (`encoding/json`) | `54.76 ms` | `17.00 MB` |
| **Nokyma VM (`nokyma-json`)** | **`57.60 ms`** | **`17.00 MB`** |
| Python `3.12` (`json.loads`) | `115.55 ms` | `17.00 MB` |

---

## 4. Bounded Concurrent Worker Pool — `4` Workers, `20,000` Messages (`sum = 400,000,000`)

| Runtime / Concurrency Model | Median Time (ms) | Peak RSS (MB) |
| :--- | ---: | ---: |
| Rust (`std::sync::mpsc` + 4 OS threads) | `10.93 ms` | `17.00 MB` |
| Go (`goroutines` + buffered `chan`) | `16.16 ms` | `17.00 MB` |
| **Nokyma VM (`sync`/`spawn` + `channel_bounded`)** | **`134.05 ms`** | **`17.00 MB`** |
| Python `3.12` (`threading` + `queue.Queue`) | `195.12 ms` | `17.00 MB` |

---

## 5. HTTP/1.1 JSON Loopback — `500` Sequential Requests

| Runtime / Server | Throughput (req/s) | p50 Latency (ms) | p99 Latency (ms) |
| :--- | ---: | ---: | ---: |
| **Nokyma VM (`nokyma-http` + linear `HttpReply`)** | **`2,114.8 req/s`** | **`0.447 ms`** | **`1.042 ms`** |
| Go (`net/http`) | `1,476.9 req/s` | `0.635 ms` | `1.522 ms` |
| Python `3.12` (`http.server`) | `1,324.6 req/s` | `0.731 ms` | `1.035 ms` |

---

## 6. Binary & Container Footprint

- **Nokyma AOT compiled ELF (`collatz_nk` / `map_nk`)**: `~40 KB` (`gcc -O3`, dynamically linked against glibc).
- **Standalone `nokymac v1.0.3` binary (with embedded `std/*.nk`, LSP, MCP, i18n, rustls, ed25519-dalek, PG16 + Mongo7 drivers)**: `~6.8 MB` stripped release tarball (`~15 MB` uncompressed).
- **PetShop Consumer Docker Image (`debian:bookworm-slim` + pinned `nokymac v1.0.3`)**: `~115 MB` total compressed image.

Raw JSON output from the latest run is stored in [`benchmarks/results.json`](../../benchmarks/results.json).
