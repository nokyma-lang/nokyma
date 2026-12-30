# ADR-001: Fast-Path I/O Architecture — Unified Bytecode VM + Native Rust Drivers vs. C11 AOT I/O vs. VM-JIT

- **Status**: Accepted (Phase 58, `v2.9`, Milestone `#55`, Issue `#245`)
- **Date**: 2026-12-30
- **Decision Makers**: Nokyma Core Architecture

---

## 1. Context

Nokyma ships three execution backends from a single typed IR (`src/ir/`):

1. **`BytecodeVm` (Rust)** — default production runtime for full-stack services, MCP/A2A servers, and database/HTTP apps, invoking memory-safe Rust driver crates (`nokyma-http`, `nokyma-postgres`, `nokyma-mongodb`, `nokyma-kv`, `nokyma-json`, `nokyma-queue`, `nokyma-sftp`, `nokyma-email`, `nokyma-sec`).
2. **C11 AOT (`-O3`, `src/codegen/c_emit.rs`)** — native ahead-of-time backend with Perceus reference counting for compute-intensive kernels and single-binary static workloads.
3. **Deterministic WASM (`src/codegen/wasm_emit.rs` + `src/wasm_policy.rs`)** — zero-trust sandboxed plugin backend with unified fuel (`max_steps`) and linear memory (`max_memory_bytes`) budgets plus capability-gated host imports (`nokyma.wasm_policy.v1`).

Before investing multi-quarter engineering effort, we needed empirical data to answer a strategic architectural question:

> **To achieve `<= 2x Go` latency on HTTP + PostgreSQL/transactional services, should we (A) expand C11 AOT to cover all I/O drivers, (B) build a JIT compiler for `BytecodeVm`, or (C) keep I/O on the unified `BytecodeVm` + native Rust drivers while reserving C11 AOT for pure compute?**

---

## 2. Measured Benchmarks (Nokyma `release` vs. Go 1.24.3 vs. Python 3.12)

Measured reproducibly via `python3 benchmarks/run_benchmarks.py --workloads http_json,fullstack_http_pg,compute_collatz,map_100k,json_parse --runs 5 --warmup 1 --nokymac target/release/nokymac` on Linux `x86_64` (4 vCPU, `glibc 2.39`, Go `1.24.3`, Python `3.12`, commit baseline `fcd03ca`).

### 2.1 I/O & Serialization Workloads

| Workload | Runtime | Throughput / p50 | p95 | Ratio vs. Go (p50) | Target (`<= 2.0x Go`) |
| :--- | :--- | :---: | :---: | :---: | :---: |
| **`fullstack_http_pg`** (HTTP/1.1 + typed `json_decode` + ACID TX, 120 reqs, c=4) | **Nokyma VM** | **819.4 req/s** (`4.18 ms`) | **`7.97 ms`** | **`0.79x`** (21% faster) | ✅ **Pass** |
| `fullstack_http_pg` | Go 1.24 (`net/http` + `encoding/json` + TX) | 694.6 req/s (`5.31 ms`) | `8.47 ms` | `1.00x` | baseline |
| **`http_json`** (HTTP/1.1 JSON API, 500 reqs) | **Nokyma VM (`nokyma-http`)** | **1468.3 req/s** (`0.60 ms`) | **`0.99 ms`** | **`0.80x`** (20% faster) | ✅ **Pass** |
| `http_json` | Go 1.24 (`net/http`) | 1234.7 req/s (`0.75 ms`) | `1.17 ms` | `1.00x` | baseline |
| `http_json` | Python 3.12 (`http.server`) | 1104.8 req/s (`0.79 ms`) | `1.41 ms` | `1.05x` | — |
| **`json_parse`** (250k parses) | **Nokyma AOT (zero-copy JSON)** | **`11.27 ms`** | **`11.72 ms`** | **`0.19x`** (5.3x faster) | ✅ **Pass** |
| `json_parse` | **Nokyma VM (`nokyma-json`)** | **`59.55 ms`** | **`72.92 ms`** | **`1.00x`** (parity) | ✅ **Pass** |
| `json_parse` | Go 1.24 (`encoding/json`) | `59.78 ms` | `63.69 ms` | `1.00x` | baseline |
| `json_parse` | Python 3.12 (`json`) | `121.89 ms` | `160.20 ms` | `2.04x` | — |

### 2.2 CPU-Bound Workloads

| Workload | Runtime | p50 | p95 | Ratio vs. Go (p50) |
| :--- | :--- | :---: | :---: | :---: |
| **`compute_collatz`** | Rust (`rustc -O`) | `37.89 ms` | `38.50 ms` | `0.42x` |
| `compute_collatz` | C (`gcc -O3`) | `64.76 ms` | `69.44 ms` | `0.72x` |
| `compute_collatz` | Go 1.24 | `90.27 ms` | `94.73 ms` | `1.00x` |
| `compute_collatz` | **Nokyma AOT (`-O3`)** | **`91.01 ms`** | **`113.37 ms`** | **`1.01x`** |
| `compute_collatz` | Nokyma VM | `1489.02 ms` | `1566.25 ms` | `16.50x` |
| `compute_collatz` | Python 3.12 | `2736.85 ms` | `2766.18 ms` | `30.32x` |
| **`map_100k`** | Go 1.24 (`map`) | `80.08 ms` | `84.25 ms` | `1.00x` |
| `map_100k` | Rust (`HashMap`) | `84.17 ms` | `84.66 ms` | `1.05x` |
| `map_100k` | **Nokyma AOT (`NkMap`)** | **`132.71 ms`** | **`151.21 ms`** | **`1.66x`** |
| `map_100k` | Python 3.12 (`dict`) | `156.95 ms` | `163.16 ms` | `1.96x` |
| `map_100k` | Nokyma VM | `192.94 ms` | `197.70 ms` | `2.41x` |

---

## 3. Options Considered

### Option A — Expand C11 AOT (`c_runtime.rs`) to Cover All I/O Drivers
- **Pros**: Single static native binary with no interpreter overhead even in request handlers.
- **Cons**:
  - Duplicates 9 audited, memory-safe Rust driver crates (`nokyma-http`, `nokyma-postgres`, `nokyma-mongodb`, `nokyma-kv`, `nokyma-queue`, `nokyma-sftp`, `nokyma-email`, `nokyma-sec`, `nokyma-i18n`) into unsafe C11 or a wide FFI bridge.
  - Doubles the Trusted Computing Base (TCB) and memory-safety audit surface (TLS, HTTP/1.1 framing, PG wire protocol, SSRF guards, capability sandboxes).
  - **Minimal I/O payoff**: `BytecodeVm` is already **0.79x–0.80x Go** on `fullstack_http_pg` and `http_json` because >85% of per-request wall time is spent in kernel TCP/TLS I/O, JSON parsing, and storage transactions — all of which already execute in compiled Rust.

### Option B — Add a Cranelift / Template JIT to `BytecodeVm`
- **Pros**: Speeds up CPU-bound loops inside I/O services without switching backends.
- **Cons**:
  - Adds a large dependency tree (`cranelift-*`) and executable-memory (`W^X` / `MAP_JIT`) attack surface, directly undermining Nokyma's zero-trust untrusted-agent-code security posture.
  - Increases binary size, cold-start time, and cross-architecture (`amd64`/`arm64`) verification complexity.
  - Unnecessary for I/O-bound services (already beating Go) and redundant for CPU-bound batch jobs (already `1.01x Go` in C11 AOT).

### Option C — Hybrid Fast-Path Architecture (Selected)
- **Unified `BytecodeVm` + Audited Rust Native I/O Drivers** for HTTP, PostgreSQL, MongoDB, KV, MCP, and A2A services.
- **C11 AOT (`-O3`)** for CPU-bound compute, batch analytics, and zero-copy JSON pipelines (`0.19x–1.66x Go`).
- **Deterministic WASM (`--wasm-host` + `nokyma.wasm_policy.v1`)** for untrusted agent-generated plugins with unified `max_steps` + `max_memory_bytes` budgets and JSONL audit logs.

---

## 4. Decision

We adopt **Option C (Hybrid Fast-Path Architecture)**:

1. **Do NOT port network/database I/O drivers into `c_runtime.rs`.** All network, TLS, SSRF, and database protocols remain exclusively in memory-safe, audited Rust crates (`crates/nokyma-*`) invoked via `BytecodeVm` fast-path builtins.
2. **Do NOT add a runtime JIT (`W^X`) to `BytecodeVm` in `v2.x`/`v3.0`.** Preserving zero `PROT_EXEC` dynamic code generation is a core security property for running AI-generated code.
3. **Continue optimizing the VM-to-Rust boundary** (zero-copy `CompactValue` passing, direct `json_decode[T]` struct hydration, connection pooling in `nokyma-postgres`) to maintain `<= 2.0x Go` (currently `0.79x–0.94x Go`) as a CI-enforced Gate E SLO.
4. **Keep C11 AOT (`-O3`) as the dedicated compute fast path** (`1.01x Go` on `compute_collatz`, `0.19x Go` on `json_parse`).

---

## 5. Consequences & Revisit Criteria

- **Positive**:
  - Single, memory-safe Rust TCB for all network/DB I/O and capability enforcement.
  - Zero `W^X` / JIT attack surface; deterministic `VmLimits` (`max_steps`, `max_memory_bytes`) enforced uniformly across `BytecodeVm` and WASM.
  - `fullstack_http_pg` (`server.nk` vs. `server.go`) is tracked side-by-side in `benchmarks/run_benchmarks.py` so any regression against Go is immediately visible.
- **Trade-offs**:
  - Pure-Nokyma tight arithmetic loops inside an HTTP handler run at `BytecodeVm` speed (~1.8x faster than CPython, ~16x slower than Go). Users needing native arithmetic inside a service should delegate hot kernels to stdlib Rust primitives or compile batch workers with `nokymac build --native`.
- **Revisit Criteria**:
  - Re-evaluate an optional ahead-of-time Rust/WASM-to-native tier only if a production HTTP+PostgreSQL workload shows >30% of p95 latency spent in `BytecodeVm` bytecode dispatch rather than Rust I/O/DB drivers.
