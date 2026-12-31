# Nokyma Neutral LLM Benchmark v2 — Methodology, Blind Rubric & Results (`evals/v2/`)

> [!IMPORTANT]
> **Radical Honesty & Gate 1 Verdict (`v0.9.0-rc.1`): `INFRASTRUCTURE SANITIZED (v2.1) / LIVE MULTI-MODEL SWEEP PENDING (#196)`.**
> All **26 multi-stage tasks** (**104 hidden external oracle suites**, 26 × 4 languages, 33 oracle test cases per language), explicit `## Expected Output Files` in every `prompt.md` (closing P1-7 / `#263`), strict real verifiers, 3 fair experimental arms (within ±5% token parity), exact provider API token/USD telemetry, and blind quality review tooling are implemented and verified. However, **no live multi-model LLM API sweep (`3+ model families × 5 repetitions`, issue `#196`) has been executed in this repository yet** because funded external provider API keys are not stored in CI. Therefore, **Nokyma does NOT claim empirical LLM superiority over TypeScript, Python, or Rust yet.** Cutting final `v0.9.0` waits solely on executing `#196` and publishing raw JSONL logs + blind review scores in Section 4 below.

---

## 1. Benchmark Suite Coverage (`evals/v2/tasks/manifest.json` — v2.1.0, 26 Realistic Tasks)

Every task has a **language-neutral prompt** (`prompt.md`, with explicit `## Expected Output Files` per language), **hidden external oracle tests** (`oracles/<lang>/`, never shown to the model), and **compiler-verified reference implementations** (`reference/<lang>/`) across **Nokyma, TypeScript, Python, and Rust**:

| Category | Tasks | Scope & Engineering Realism | Starter Code Included | Reference Verified (4 Langs) |
| :--- | :---: | :--- | :---: | :---: |
| `multifile` | 5 | Multi-module invoice (cents + bps + VAT), double-entry ledger, HTTP route matcher + query parser, hierarchical config merger, **MCP tool capability & budget orchestrator (`t25`)** | No | 20 / 20 (100%) |
| `bugfix` | 4 | Penny-safe split remainder loss, token-bucket refill clamping, unsorted/touching interval merge, RFC 4180 quoted CSV unescaping | Yes (buggy starter verified to fail oracle) | 16 / 16 (100%) |
| `refactor` | 4 | Order lifecycle state machine, composable integer pricing pipeline, redacting JSON log formatter, clamped pagination calculator | Yes (fragile starter) | 16 / 16 (100%) |
| `error_handling` | 4 | Line-numbered `KEY=VALUE` parser with duplicate rejection, strict SemVer comparator, atomic transfer rollback, capped exponential backoff | No | 16 / 16 (100%) |
| `validation` | 4 | Cumulative multi-field user registration, RFC 4647 `Accept-Language` negotiation, Luhn checksum, cron field expander | No | 16 / 16 (100%) |
| `concurrency_security` | 5 | Bounded concurrent worker pool, 2-stage filter-map pipeline with clean shutdown, fail-closed RBAC + deterministic clock expiry, path traversal & anti-SSRF allowlist guard, **multi-module HTTP Origin & public-bind policy gate (`t26`)** | No | 20 / 20 (100%) |
| **Total** | **26** | **Full realistic backend, MCP & security surface** | **8 / 26 with starter** | **104 / 104 (100%)** |

---

## 2. Verified Toolchain & Experimental Fairness Telemetry (CI Gate)

### 2.1 Real External Verifiers (`runner.py verify-reference`)

Measured deterministically across all 24 tasks (27 hidden oracle test cases per language) on Linux x86_64:

| Language | Strict External Verifier | Tasks Passed | Oracle Cases | Total Verifier Time | Mean / Task | Static Defects |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| **Nokyma** | `nokymac check --json` + `nokymac test --json` | 24 / 24 | 27 / 27 | `518.24 ms` | `21.6 ms` | 0 |
| **TypeScript** | `tsc --strict --noUncheckedIndexedAccess` + `node --test` | 24 / 24 | 27 / 27 | `9,164.06 ms` | `381.8 ms` | 0 |
| **Python** | `mypy --strict` + `pytest -v` | 24 / 24 | 27 / 27 | `35,702.97 ms` | `1,487.6 ms` | 0 |
| **Rust** | `cargo test --offline --test oracle` (Edition 2021) | 24 / 24 | 27 / 27 | `12,042.15 ms` | `501.8 ms` | 0 |

*(Note: Fast verifier latency directly reduces `Time-to-Green` in Arm C tool-assisted repair loops, which is measured alongside model API latency in the JSONL telemetry.)*

### 2.2 Three Fair Experimental Arms (`runner.py verify-arm-budgets`)

| Arm | Description | Fairness Guarantee |
| :---: | :--- | :--- |
| **Arm A** | Zero language-specific prompt (`contexts/arm_a_zero.md`) | Identical neutral formatting instructions for all 4 languages |
| **Arm B** | Token-budget-matched docs (`contexts/arm_b_<lang>.md`) | CI-enforced within **±5%** across all 4 languages (measured: Nokyma `2,618` chars / `853` pieces, TypeScript `2,833` / `801`, Python `2,802` / `824`, Rust `2,651` / `824` — max deviation `±3.96%`) |
| **Arm C** | Comparable tool/feedback repair loop (`max_repairs=3`) | Identical 2,500-char diagnostic cap and oracle-path redaction for all 4 languages |

---

## 3. Blind Quality Review Rubric & Defect Escape Rate (DER)

Full scoring criteria live in [`RUBRIC.md`](RUBRIC.md) and are automated via `harness/blind_review.py`:
- **Readability** (`1–5`), **Maintainability** (`1–5`), **Error Handling** (`1–5`).
- **Residual Defects**: classified as `none`, `minor`, `major`, or `critical`.
- **Defect Escape Rate (DER)**: percentage of oracle-passing solutions carrying $\ge 1$ `major` or `critical` residual defect upon blind review of shuffled opaque `SUB-XXXX` packets.

---

## 4. Live Multi-Model Results (3+ Model Families × 5 Repetitions)

*Status: Awaiting funded live API sweep across OpenAI (`gpt-4.1`), Anthropic (`claude-sonnet-4-20250514`), and Google (`gemini-2.5-pro`) × 5 repetitions (`temperature = 0.2`).*

| Model Family / Model | Language | Arm | `pass@1` | `pass@3` | `repair-success@3` | Cost-to-Green (Mean / p50 USD) | Time-to-Green (Mean s) | Context Overhead (tok) | Blind DER |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `openai` / `gpt-4.1` | Nokyma / TS / Py / Rust | A, B, C | *pending* | *pending* | *pending* | *pending* | *pending* | *pending* | *pending* |
| `anthropic` / `claude-sonnet-4-20250514` | Nokyma / TS / Py / Rust | A, B, C | *pending* | *pending* | *pending* | *pending* | *pending* | *pending* | *pending* |
| `google` / `gemini-2.5-pro` | Nokyma / TS / Py / Rust | A, B, C | *pending* | *pending* | *pending* | *pending* | *pending* | *pending* | *pending* |

### Reproducing the Full Live Sweep & Blind Review

```bash
# 1. Run 3+ model families x 5 repetitions across all 4 languages and 3 arms
export OPENAI_API_KEY="sk-..."
export ANTHROPIC_API_KEY="sk-ant-..."
export GEMINI_API_KEY="..."

python3 evals/v2/harness/runner.py live \
  --models gpt-4.1,claude-sonnet-4-20250514,gemini-2.5-pro \
  --langs nokyma,typescript,python,rust \
  --arms A,B,C \
  --reps 5 \
  --temperature 0.2 \
  --max-repairs 3 \
  --out evals/v2/artifacts/live_sweep.jsonl

# 2. Compute pass@1, pass@3, repair-success@3, Cost-to-Green, Time-to-Green, Context Overhead
python3 evals/v2/harness/runner.py analyze \
  evals/v2/artifacts/live_sweep.jsonl \
  --out evals/v2/artifacts/live_summary.json

# 3. Prepare anonymized blind review packets & compute Defect Escape Rate (DER)
python3 evals/v2/harness/runner.py blind-prepare \
  evals/v2/artifacts/live_sweep.jsonl \
  --out-dir /tmp/gatec_blind_review
```

---

## 5. Honest Gate C Verdict

- **Infrastructure & Methodology Gate**: **PASS** — Neutral tasks, hidden external oracles, strict real verifiers, ±5% Arm B parity, exact API usage JSONL telemetry, unbiased `pass@k` vs `repair-success@N` separation, and blind DER tooling are complete and CI-enforced.
- **Empirical Hypothesis Claim**: **WITHHELD PENDING LIVE SWEEP** — In accordance with Nokyma's radical honesty standard, no claim of LLM cost or defect advantage is asserted until the live `3+ families × 5 reps` JSONL artifacts and blind review scores are published here. The harness is ready to serve as the exact baseline for **Phase 26** (`Cost-to-Green` / `repair-success@3` delta verification) and **Phase 27** (data-driven ergonomics fixes).

---

## 6. Phase 26 Deterministic Tooling Delta (`runner.py verify-phase26-delta`)

*Scope note: Measured deterministically offline with zero external LLM API keys (CI-enforced in `evals-v2-gate-c`). Does NOT replace the pending live multi-model sweep in Section 4.*

| Metric | Baseline (Phase 25) | Phase 26 | Delta / Gate |
| :--- | :---: | :---: | :---: |
| **`evals/v2` (`t01`–`t04`, `t09`–`t12`, 12 files) Context Overhead** | `2,736` piece tokens (`inspect --json`) / `1,955` raw source | `1,053` piece tokens (`inspect --index --json`) | **-61.51%** vs manifest (**-46.1%** vs raw source; threshold ≥50%) |
| **`std/*.nk` (11 stdlib modules) Context Overhead** | `4,965` piece tokens (`inspect --json`) / `8,388` raw source | `1,014` piece tokens (`inspect --index --json`) | **-79.58%** vs manifest (**-87.91%** vs raw source; threshold ≥70%) |
| **Fix-It Repair Loop (`NK1205`, `NK1001`×3, `NK1002`, `NK1003`)** | CLI `check --json` + `explain --json` (requires LLM repair turn) | MCP `nokyma_check` + `nokyma_apply_fix` (`auto_fix: true`) | **6 / 6 (100.0%) `repair-success@1`**, **0 LLM repair tokens** for covered errors |
| **MCP Full-Cycle Tool Coverage** | 5 tools (inline `std/` broken, `Tensor(100)` hack) | 10 tools (`check`, `inspect`, `run`, `test`, `fmt`, `stdlib`, `apply_fix`, `repro`, `disasm`, `explain`) | Complete `inspect → stdlib → check → explain → repro → apply_fix → fmt → test` loop |

Reproduce offline anytime:

```bash
cargo build --bin nokymac --locked
python3 evals/v2/harness/runner.py verify-phase26-delta --nokymac target/debug/nokymac
```
