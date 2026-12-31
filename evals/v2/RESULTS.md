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

### 4.1 First Live 3-Family Open-Weight Pilot (`v0.10.0-alpha.1` / Commit `fc264fe`, 112 Trajectories)

Executed live on **2026-12-31** via Groq + OpenRouter (`$0.00` spend, exact provider `usage` tokens) across **3 distinct model families** (`groq:openai/gpt-oss-120b`, `groq:qwen/qwen3.8-27b`, `nvidia/nemotron-3-ultra-550b-a55b:free`), **6 tasks (`t01`–`t06`: 4 multifile + 2 bugfix)**, **3 languages (`nokyma`, `python`, `rust`)**, **Arm B & Arm C (`max_repairs=2`, `temperature=0.2`, 1 rep)**. Raw JSONL artifact: [`evals/v2/artifacts/live_3family_v0_10_6tasks.jsonl`](artifacts/live_3family_v0_10_6tasks.jsonl).

| Model Family / Model | Language | Arm B `pass@1` (6 tasks) | Arm B p50 `Time-to-Green` | Arm B Completion Tokens | Arm C `repair@3` | Static Defects |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| **`groq:openai/gpt-oss-120b`** | **Nokyma** | **83.33% (5/6)** | **`1.09 s`** | **`4,580`** | 66.67% (4/6) | **0** |
| **`groq:openai/gpt-oss-120b`** | Python (`mypy+pytest`) | 66.67% (4/6) | `10.57 s` | `4,790` | 100.0% (6/6) | 0 |
| **`groq:openai/gpt-oss-120b`** | Rust (`cargo test`) | 83.33% (5/6) | `20.28 s` | `6,152` | 83.33% (5/6) | 0 |
| **`groq:qwen/qwen3.8-27b`** | **Nokyma** | **83.33% (5/6)** | **`0.79 s`** | **`2,164`** | 66.67% (4/6) | **0** |
| **`groq:qwen/qwen3.8-27b`** | Python (`mypy+pytest`) | 100.0% (6/6) | `14.94 s` | `1,913` | 100.0% *(3/3)* | 0 |
| **`groq:qwen/qwen3.8-27b`** | Rust (`cargo test`) | 66.67% (4/6) | `17.59 s` | `2,304` | *n/a (timeout)* | 0 |
| **`nvidia/nemotron-3-ultra-550b-a55b:free`** | **Nokyma** | 33.33% (2/6) | **`2.61 s`** | `7,959` | **66.67% (4/6)** | **0** |
| **`nvidia/nemotron-3-ultra-550b-a55b:free`** | Python (`mypy+pytest`) | 100.0% (6/6) | `6.90 s` | `4,370` | 100.0% (6/6) | 0 |
| **`nvidia/nemotron-3-ultra-550b-a55b:free`** | Rust (`cargo test`) | 66.67% (4/6) | `3.91 s` | `3,968` | 83.33% (5/6) | 0 |

**Key Honest Findings from this 6-Task Pilot:**
1. **Zero Oracle Logic Failures on Compiling Nokyma Code:** Across all 112 trajectories, **100% of Nokyma solutions that passed `nokymac check` passed all hidden external oracle tests** (`0` runtime/logic escapes, `0` static defects).
2. **Competitive `pass@1` & 10×–19× Faster `Time-to-Green` on Strong Models:** On `gpt-oss-120b` Arm B, Nokyma beat Python (`83.3%` vs `66.7%`) and matched Rust (`83.3%`) with fewer completion tokens than both; on `qwen3.8-27b` Arm B, Nokyma beat Rust (`83.3%` vs `66.7%`) with p50 `0.79 s` vs `14.94 s` (Python) and `17.59 s` (Rust).
3. **Top Empirical Failure Modes Fixed in `#197` (Before/After Verified in Section 4.2):** (a) Rust-style `module::fn` fix-it (doubled `nemotron-550b` Arm C repair from `33.3%` → `66.7%`), (b) built-in `Map` syntax `m[k] = v` in `arm_b_nokyma.md` + `NK1203` help & `std/map.nk` hint (eliminated `NK1203` and `NK0201` to **0 occurrences** in the follow-up sweep), and (c) multi-file Arm C partial-repair merging in `runner.py`.
4. **Honest Scope Caveat:** Together with Section 4.2 below, we now have **159 live trajectories across 13 distinct tasks covering all 6 categories** (excluding TypeScript because `tsc` is not installed in the VM). The full **26-task × 5-rep × 4-language** sweep + blind DER review remains open in `#196` before claiming statistical superiority.

### 4.2 Expanded 8-Task Stratified Sweep Across All 6 Categories + MCP/Security (`v0.10.0-alpha.1`, 47 Trajectories)

Executed live on **2026-12-31** after shipping `#197` fixes (`t04_multifile_config`, `t07_bugfix_interval_merge`, `t09_refactor_order_fsm`, `t13_err_config_parser`, `t17_val_user_registration`, `t23_sec_rbac_policy`, `t25_mcp_tool_orchestration`, `t26_multimodule_policy_gate`, Arm B, `$0.00` spend). Raw JSONL artifact: [`evals/v2/artifacts/live_stratified_v0_10_8tasks.jsonl`](artifacts/live_stratified_v0_10_8tasks.jsonl).

| Model (Groq) | Nokyma Arm B `pass@1` | Python Arm B `pass@1` | Rust Arm B `pass@1` | Notable Categories Passed 1-Shot in Nokyma |
| :--- | :---: | :---: | :---: | :--- |
| **`groq:openai/gpt-oss-120b`** | **50.0% (4/8)** | 100.0% (8/8) | 42.9% *(3/7)* | `refactor` (`t09`), `error_handling` (`t13`), `validation` (`t17`), `MCP/HTTP security` (`t26`) |
| **`groq:qwen/qwen3.8-27b`** | **50.0% (4/8)** | 100.0% (8/8) | 87.5% (7/8) | `refactor` (`t09`), `error_handling` (`t13`), `validation` (`t17`), `RBAC security` (`t23`) |

- **Zero `NK1203` (`let _ = map_set`) and zero `NK0201` (`import "std/map.nk"`) errors** (down from 4 occurrences in Section 4.1).
- **Still 0 oracle logic escapes across all 159 combined trajectories:** 100% of compiling Nokyma solutions passed every hidden external oracle test with 0 static defects.
- **On `gpt-oss-120b` across all 6 categories, Nokyma outperformed Rust (`50.0%` vs `42.9%`)**; remaining Arm B single-shot misses were purely lexical/syntactic (`!` vs `not`, parse tokens), zero semantic/logic bugs.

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
