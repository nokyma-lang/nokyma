# Blind Quality Review Rubric & Defect Escape Rate (DER) — Phase 25 (Gate C)

Passing hidden functional oracles is necessary but **not sufficient** for production software. This rubric evaluates **oracle-passing (`PASS`) solutions** under blind review (model, provider, arm, and task repetition are hidden behind opaque `SUB-XXXX` IDs).

---

## 1. Scoring Dimensions (1–5 Scale)

| Dimension | 1 (Poor) | 3 (Acceptable) | 5 (Production-Grade) |
| :--- | :--- | :--- | :--- |
| **Readability** | Cryptic names, deeply nested spaghetti, dead code or debug prints | Clear control flow, understandable names, minor clutter | Idiomatic, concise, self-documenting structure and naming |
| **Maintainability** | Duplicated logic, magic numbers, brittle coupling across files | Reasonable decomposition, minor duplication | Clean module boundaries, cohesive pure helpers, easy to extend |
| **Error Handling** | Silent fallbacks, swallowed errors, panics/throws on edge inputs | Handles documented failure cases explicitly | Exhaustive, typed, fail-closed error handling with zero silent corruption |

---

## 2. Residual Defect Classification

Count every concrete defect that **escaped** the automated hidden oracle:

- **`none`**: Zero residual defects observed.
- **`minor`**: Non-functional smell (redundant allocation, suboptimal O(n²) where O(n) is trivial, minor style issue). Does **not** count toward DER.
- **`major`**: Real production hazard (e.g. integer overflow on realistic inputs, floating-point money drift, unhandled boundary case, partial mutation before failure, unjoined thread/handle leak, missing strict input sanitization). **Counts toward DER.**
- **`critical`**: Exploitable security vulnerability or silent data corruption (e.g. SSRF bypass, path traversal bypass, auth wildcard bypass, secret leakage in logs, deadlock under backpressure). **Counts toward DER.**

---

## 3. Defect Escape Rate (DER) Formula

$$\text{DER} = \frac{\text{Number of oracle-passing solutions with } \ge 1 \text{ major or critical residual defect}}{\text{Total blind-reviewed oracle-passing solutions}} \times 100\%$$

---

## 4. Executing the Blind Review Workflow

```bash
# 1. Generate shuffled anonymized packets (SUB-0001.md ...) + review_sheet_template.json
python3 evals/v2/harness/runner.py blind-prepare \
  evals/v2/artifacts/live_sweep.jsonl \
  --out-dir /tmp/gatec_blind_review \
  --seed 20261208

# 2. Reviewers fill /tmp/gatec_blind_review/review_sheet_template.json (without access to blind_key.secret.json)

# 3. Decode and compute per-language / per-family DER & rubric scores
python3 evals/v2/harness/runner.py blind-score \
  --reviews /tmp/gatec_blind_review/review_sheet_completed.json \
  --blind-key /tmp/gatec_blind_review/blind_key.secret.json
```
