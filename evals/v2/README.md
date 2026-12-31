# Nokyma Neutral LLM Benchmark v2 (`evals/v2/` — v2.1.0 / Phase 63 Gate 1)

Neutral, multi-language LLM evaluation harness comparing **Nokyma, TypeScript, Python, and Rust** across **26 realistic multi-stage tasks** (including multi-module MCP tool orchestration and HTTP Origin/bind security gates, with explicit `Expected Output Files` in every prompt):
- **Hidden external oracles** completely outside the model's context ([`tasks/manifest.json`](tasks/manifest.json)).
- **Real strict verifiers**: `nokymac check --json` + `nokymac test`, `tsc --strict` + `node --test`, `mypy --strict` + `pytest`, and separate `cargo test`.
- **3 fair experimental arms**: Arm A (zero language prompt), Arm B (token-budget-matched docs within ±5%), Arm C (comparable tool/repair loop).
- **Exact provider API token/USD telemetry** separating `pass@1`, `pass@3`, `repair-success@3`, `Cost-to-Green`, `Time-to-Green`, and `Context Overhead` ([`artifacts/schema.jsonl.md`](artifacts/schema.jsonl.md)).
- **Blind quality review rubric & Defect Escape Rate (DER)** ([`RUBRIC.md`](RUBRIC.md)).

See **[`RESULTS.md`](RESULTS.md)** for verified reference results, methodology summary, and the honest Gate 1 status verdict, and **[`METHODOLOGY.md`](METHODOLOGY.md)** for the full experimental protocol.

## Quick Commands (Offline CI Gate — Zero API Keys)

```bash
# 1. Verify Arm B token-budget parity across all 4 languages (+/-5%)
python3 evals/v2/harness/runner.py verify-arm-budgets

# 2. Verify all 26 tasks x 4 languages (104 suites) against hidden external oracles
python3 evals/v2/harness/runner.py verify-reference --langs nokyma,typescript,python,rust

# 3. Run harness unit & integration tests (metrics, unbiased pass@k, telemetry, blind review)
pytest -v evals/v2/tests/test_harness.py
```

## Running the Live Multi-Model Sweep (3+ Model Families × 5 Repetitions)

```bash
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

python3 evals/v2/harness/runner.py analyze evals/v2/artifacts/live_sweep.jsonl
```

### Option B: Single-Token Open-Weight Sweep via Hugging Face Inference Providers (`HF_TOKEN`)

You can evaluate 3 distinct open-weight model families (Qwen, Llama, DeepSeek/Mistral) using a single `HF_TOKEN` against Hugging Face's OpenAI-compatible router (`https://router.huggingface.co/v1/chat/completions`):

```bash
export HF_TOKEN="hf_..."

python3 evals/v2/harness/runner.py live \
  --models Qwen/Qwen2.5-Coder-32B-Instruct,meta-llama/Llama-3.3-70B-Instruct,deepseek-ai/DeepSeek-V3 \
  --langs nokyma,typescript,python,rust \
  --arms A,B,C \
  --reps 5 \
  --temperature 0.2 \
  --max-repairs 3 \
  --out evals/v2/artifacts/hf_live_sweep.jsonl
```

