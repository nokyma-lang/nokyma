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

## 2. LLM Code Generation Evals (`evals/v2` — First Live 3-Family Pilot Published)

> [!IMPORTANT]
> **Radical Honesty:** We have now published our **first live 3-family open-weight pilot** (6 tasks × 1 rep, 112 trajectories, raw JSONL in [`evals/v2/artifacts/live_3family_v0_10_6tasks.jsonl`](https://github.com/nokyma-lang/nokyma/blob/main/evals/v2/artifacts/live_3family_v0_10_6tasks.jsonl)). Until the **full 26-task × 5-rep × 4-language** sweep + blind DER review (`#196`) is completed, **we do not claim statistically proven superiority over TypeScript, Python, or Rust.**

### First Live 3-Family Pilot (`v0.10.0-alpha.1` / Commit `fc264fe`, Arm B & C, `t01`–`t06`)

| Model (Groq / OpenRouter `$0.00`) | Nokyma Arm B `pass@1` (p50) | Python Arm B `pass@1` (p50) | Rust Arm B `pass@1` (p50) | Nokyma Arm C `repair@3` |
| :--- | :---: | :---: | :---: | :---: |
| **`groq:openai/gpt-oss-120b`** | **83.33% (`1.09 s`)** | 66.67% (`10.57 s`) | 83.33% (`20.28 s`) | 66.67% |
| **`groq:qwen/qwen3.8-27b`** | **83.33% (`0.79 s`)** | 100.0% (`14.94 s`) | 66.67% (`17.59 s`) | 66.67% |
| **`nvidia/nemotron-3-ultra-550b-a55b:free`** | 33.33% (`2.61 s`) | 100.0% (`6.90 s`) | 66.67% (`3.91 s`) | **66.67%** |

- **Expanded 8-Task Stratified Sweep (All 6 Categories + MCP/Security, 47 trajectories, [`live_stratified_v0_10_8tasks.jsonl`](https://github.com/nokyma-lang/nokyma/blob/main/evals/v2/artifacts/live_stratified_v0_10_8tasks.jsonl)):**
  - `groq:openai/gpt-oss-120b` (Arm B): **Nokyma `50.0%` (4/8)** vs **Rust `42.9%` (3/7)** vs Python `100%` (8/8) — passed `t09` (refactor), `t13` (error handling), `t17` (validation), and `t26` (HTTP Origin/bind security gate) on first shot.
  - `groq:qwen/qwen3.8-27b` (Arm B): **Nokyma `50.0%` (4/8)** vs Rust `87.5%` (7/8) vs Python `100%` (8/8) — passed `t09`, `t13`, `t17`, and `t23` (RBAC security) on first shot.
  - **Combined across all 159 live trajectories (13 tasks, all 6 categories, 3 model families):** **0 oracle logic escapes** (100% of compiling Nokyma code passed all hidden tests with 0 static defects) and **10×–19× faster `Time-to-Green`** on strong models.

### What Is Built & Verified Today
- **`evals/v2` v2.1** comparative harness: **26 realistic enterprise/MCP/security tasks × 4 languages** = **104 verification suites**, hidden external oracles, 3 experimental arms, blind defect rubric, and native OpenAI, Anthropic, Gemini, Hugging Face (`HF_TOKEN`), OpenRouter (`OPENROUTER_API_KEY`), and Groq (`GROQ_API_KEY`) providers.
- **`evals/` 60-task reference suite**: `60 / 60` compiler-verified reference solutions (`~774` token compact system prompt, `0` static residual security defects).
- **Nokyma Gym (`evals/gym/tasks.jsonl`)**: 104 tasks including 20 adversarial security oracles runnable locally with `nokymac eval evals/gym/tasks.jsonl`.

Want to run or contribute a full 26-task × 5-rep evaluation run? See [`evals/v2/README.md`](https://github.com/nokyma-lang/nokyma/blob/main/evals/v2/README.md) and [`evals/v2/RESULTS.md`](https://github.com/nokyma-lang/nokyma/blob/main/evals/v2/RESULTS.md).
