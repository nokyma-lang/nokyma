> 🇬🇧 **English** | [🇪🇸 Español](benchmarks.es.md)

# Nokyma Reproducible Runtime, HTTP & Memory Benchmarks

All benchmarks in this document are **100% reproducible** from [`benchmarks/run_benchmarks.py`](../../benchmarks/run_benchmarks.py) and compare **Nokyma AOT (`-O3`)** and **Nokyma Bytecode VM** against equivalent implementations in **C (`gcc -O3`)**, **Rust (`rustc -O`)**, **Go (`go build`)**, and **Python 3.12** on identical hardware.

> **Honest AOT vs. VM Runtime Boundary (`v1.4.0`):**
> - **Nokyma AOT (`nokymac build --native`)** compiles compute, `Map`, zero-copy RFC 8259 JSON, SIMD `Matrix`, first-class closures, `pthreads` concurrency (with selective zero-overhead cancellation checkpoints for pure functions), and expanded C-ABI enterprise I/O (`FsCap`, `NetCap`/`http_*`, `PgCap`, SHA-256/HMAC/Base64) to `~80 KB` `-O3` ELF binaries.
> - **Nokyma Bytecode VM (`nokymac run`)** executes the full stdlib with compact 16-byte `Value` representation, `NkFastMap`, O(1) `CallDirect`, and slot-to-slot superinstructions — now **faster than Python 3.12 on pure CPU loops** (`1.54 s` vs `2.85 s` on Collatz). For native Rust codegen, use `nokymac build --emit-rust`.

## Hardware & Toolchain Environment

- **CPU:** `x86_64` (4 vCPUs, Ubuntu 24.04, glibc 2.39)
- **Nokyma:** `nokymac v1.4.0` (Axis A Phases 34–36 + Phase 36d: compact 16B `Value`, bounded string interning, FNV-1a `NkFastMap`, 7 ALU/branch superinstructions, AOT first-class closures, selective `nk_cancel_checkpoint()` reachability fast-path, tightened Gate E SLOs in [`benchmarks/slos.json`](../../benchmarks/slos.json))
- **Methodology:** 5 runs + 1 warmup via `benchmarks/run_benchmarks.py` (median & p95 wall-clock ms reported).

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
