# Benchmarks & LLM Evaluations

We distinguish clearly between **reproducible runtime performance benchmarks** (which are measured and CI-tracked today) and **live multi-model LLM comparative evaluations** (whose harness is built and verified, with live multi-family runs pending).

---

## 1. Runtime Performance (`ADR-001` Baseline — Commit `fcd03ca`)

Measured reproducibly via `benchmarks/run_benchmarks.py` on **Linux `x86_64`, 4 vCPUs, Ubuntu 24.04 (`glibc 2.39`), Go `1.24.3`, Python `3.12`**, commit baseline `fcd03ca` (5 runs + 1 warmup, median p50 and p95 reported).

| Workload | Nokyma Runtime | Nokyma Result (p50) | Go `1.24.3` (p50) | Ratio vs. Go |
| :--- | :--- | :---: | :---: | :---: |
| **`fullstack_http_pg`** (HTTP/1.1 + `json_decode` + ACID TX, 120 reqs, c=4) | `BytecodeVm` + Rust drivers | **`819.4 req/s` (`4.18 ms`)** | `694.6 req/s` (`5.31 ms`) | **`0.79x`** |
| **`http_json`** (HTTP/1.1 JSON API, 500 reqs) | `BytecodeVm` (`nokyma-http`) | **`1,468.3 req/s` (`0.60 ms`)** | `1,234.7 req/s` (`0.75 ms`) | **`0.80x`** |
| **`json_parse`** (250k structured parses) | C11 AOT (zero-copy JSON) | **`11.27 ms`** | `59.78 ms` | **`0.19x`** |
| **`json_parse`** (250k structured parses) | `BytecodeVm` (`nokyma-json`) | **`59.55 ms`** | `59.78 ms` | **`1.00x`** |
| **`compute_collatz`** (integer loop) | C11 AOT (`-O3`, overflow-safe) | **`91.01 ms`** | `90.27 ms` | **`1.01x`** |
| **`map_100k`** (100k inserts + lookups) | C11 AOT (`NkMap`) | **`132.71 ms`** | `80.08 ms` | **`1.66x`** |

> **Honest Interpretation:** These numbers do **not** claim universal speed superiority over Go or Rust. Pure arithmetic loops inside `BytecodeVm` run at interpreter speed (`~1.8x` faster than CPython, `~16x` slower than Go). What they demonstrate is that Nokyma's hybrid architecture (`BytecodeVm` for I/O + C11 AOT `-O3` for compute) handles enterprise HTTP/DB and compute workloads without forcing a major performance penalty.

Full details & reproduction commands:
- [`ADR-001: Fast-Path I/O Architecture`](https://github.com/nokyma-lang/nokyma/blob/main/docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md)
- [`docs/human_ready/benchmarks.md`](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/benchmarks.md)

---

## 2. LLM Code Generation Evals (`evals/v2` — Status: Pending Live Multi-Model Runs)

> [!IMPORTANT]
> **Radical Honesty:** Until independent multi-model runs are executed and published, **we do not claim proven empirical superiority over TypeScript, Python, or Rust for LLM code generation.**

### What Is Built & Verified Today
- **`evals/v2`** comparative harness: **24 realistic enterprise tasks × 4 languages** (Nokyma, TypeScript, Python, Rust) = **96 verification suites**, hidden external oracles, 3 experimental arms, blind defect rubric, and token/cost accounting.
- **`evals/` 60-task reference suite**: `60 / 60` compiler-verified reference solutions (`~774` token compact system prompt, `0` static residual security defects).
- **Nokyma Gym (`evals/gym/tasks.jsonl`)**: 104 tasks including 20 adversarial security oracles runnable locally with `nokymac eval evals/gym/tasks.jsonl`.

### Priority #1 Next Milestone
Execute `evals/v2` reproducibly across **3+ model families (OpenAI, Anthropic, Google Gemini)** measuring:
- `Pass@1` & `Pass@3`
- `Repair-success@3` (using compiler diagnostics + `check --fix`)
- **Cost-to-Green** & **Time-to-Green**
- **Context Overhead** (tokens consumed)
- **Defect Escape Rate (DER)**

Want to run or contribute an independent evaluation run? See [`evals/v2/README.md`](https://github.com/nokyma-lang/nokyma/blob/main/evals/v2/README.md) and [`evals/RESULTS.md`](https://github.com/nokyma-lang/nokyma/blob/main/evals/RESULTS.md).
