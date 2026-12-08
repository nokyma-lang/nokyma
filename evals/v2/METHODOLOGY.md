# Nokyma Phase 25 (Gate C) — Neutral LLM Benchmark v2 Methodology

## 1. North-Star Research Question

> **Can an agent deliver correct, maintainable software with lower total cost and fewer defects using Nokyma than using TypeScript, Python, or Rust?**

This benchmark (`evals/v2/`) replaces the v1 self-contained micro-task suite (`evals/tasks.json`) with a strictly neutral, externally verified experimental protocol designed to either **prove or disprove** the LLM-first hypothesis honestly.

---

## 2. Anti-Bias Design Principles

1. **Hidden External Oracles (Issue #86)**:
   - Every task (`t01`–`t24`) separates the model's deliverable files from an independent hidden oracle test suite stored under `tasks/<id>/oracles/<lang>/`.
   - Oracles are **never** included in the system or user prompt.
   - During Arm C repair loops, temporary directory paths and oracle filenames are redacted from diagnostic feedback.
2. **Real Strict Verifiers (Issue #87)**:
   - **Nokyma**: `nokymac --lang en check --json` + `nokymac test --json` (with `explain --json` in Arm C).
   - **TypeScript**: `tsc --strict --noUncheckedIndexedAccess` (ESM `NodeNext`) + `node --test --test-reporter=tap`.
   - **Python**: `mypy --strict` + `pytest -v --tb=short`.
   - **Rust**: `cargo test --offline --test oracle` (Edition 2021, separate `tests/oracle.rs` integration harness).
3. **3 Fair Experimental Arms (Issue #87)**:
   - **Arm A (Zero Language-Specific Prompt)**: Identical neutral formatting and task prompt (`contexts/arm_a_zero.md`) across all 4 languages; zero language cheat sheets.
   - **Arm B (Token-Budget-Matched Docs)**: Each language receives a structured 6-section reference (`contexts/arm_b_<lang>.md`) matched within **±5%** on both character count and subword-piece count (enforced in CI via `runner.py verify-arm-budgets`).
   - **Arm C (Comparable Tool/Feedback Loops)**: Up to 3 attempts (`max_repairs=3`) with identical diagnostic truncation (2,500 chars) using each language's real compiler/type-checker + test runner.
4. **Exact Provider Telemetry & Metric Separation (Issue #88)**:
   - Live runs record exact provider API usage (`prompt_tokens`, `completion_tokens`, `cached_tokens`, `total_tokens`) from OpenAI, Anthropic, and Google Gemini responses — never `len/4` proxies.
   - **Independent sampling** (`pass@1`, `pass@3` via the unbiased Chen et al. estimator $1 - \binom{n-c}{k}/\binom{n}{k}$ over $n \ge 5$ independent repetitions) is strictly separated from **sequential tool-assisted repair** (`repair-success@3` in Arm C).
   - **Cost-to-Green (USD)** and **Time-to-Green (s)** accumulate all model + verifier costs/latency up to the first green attempt, plus **Effective Cost per Green** ($\sum \text{USD} / \#\text{green}$) to penalize failed trajectories honestly.
5. **Blind Quality Review & Defect Escape Rate (Issue #89)**:
   - Oracle-passing solutions are anonymized into opaque `SUB-XXXX` packets (`runner.py blind-prepare`) stripping model, arm, and ordering metadata.
   - Reviewers score Readability, Maintainability, Error Handling (1–5), and Residual Defects (`none | minor | major | critical`) per [`RUBRIC.md`](RUBRIC.md).
   - **Defect Escape Rate (DER)** measures the percentage of oracle-passing solutions that still carry $\ge 1$ `major` or `critical` residual defect.

---

## 3. Multi-Model Sweep Protocol (3+ Model Families × 5 Repetitions)

To issue a final Gate C Go/No-Go verdict, run across at least **3 distinct model families** (e.g. OpenAI `gpt-4.1`, Anthropic `claude-sonnet-4-20250514`, Google `gemini-2.5-pro`) with `--reps 5` and fixed `--temperature 0.2`:

```bash
export OPENAI_API_KEY="..."
export ANTHROPIC_API_KEY="..."
export GEMINI_API_KEY="..."

python3 evals/v2/harness/runner.py live \
  --models gpt-4.1,claude-sonnet-4-20250514,gemini-2.5-pro \
  --langs nokyma,typescript,python,rust \
  --arms A,B,C \
  --reps 5 \
  --temperature 0.2 \
  --max-repairs 3 \
  --out evals/v2/artifacts/live_sweep.jsonl

python3 evals/v2/harness/runner.py analyze \
  evals/v2/artifacts/live_sweep.jsonl \
  --out evals/v2/artifacts/live_summary.json
```

---

## 4. Gate C Go / No-Go Decision Criteria

- **GO (Hypothesis Supported)**: Across $\ge 3$ model families × 5 reps on Arm B/C, Nokyma achieves parity or better `repair-success@3` with measurably lower **Effective Cost-to-Green** OR lower **Defect Escape Rate (DER)** than TypeScript/Python/Rust without hidden context advantage.
- **CONDITIONAL / ITERATE (Feeds Phase 26 & 27)**: Nokyma trails on `pass@1` (expected for a low-resource syntax) but closes the gap in Arm C; top failure categories directly drive Phase 26 MCP fix-its and Phase 27 ergonomics.
- **NO-GO (Hypothesis Disproved)**: Nokyma incurs higher Cost-to-Green AND equal or worse DER across all arms even with comparable tool loops.
