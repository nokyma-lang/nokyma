# Nokyma 60-Task Enterprise LLM Evaluation Suite (`evals/`)

Reproducible benchmark harness for measuring `pass@1`, `pass@3` (self-healing via `nokymac check --json` + `explain --json`), token usage, and residual security defects across **Nokyma, Python, TypeScript, and Rust** using [`docs/ai_ready/system_prompt_compact.md`](../docs/ai_ready/system_prompt_compact.md).

See **[`evals/RESULTS.md`](RESULTS.md)** for full methodology, category breakdown, observed failure modes, and verified reference results.

## Running Reference Verification (CI Gate, No API Key)
```bash
cargo test --test p8_04_llm_eval_harness
python3 evals/run_eval.py --mode verify-reference
```

## Running Live Multi-Language LLM Evaluation
```bash
export OPENAI_API_KEY="sk-..."
python3 evals/run_eval.py --mode live --model gpt-4.1 --temperature 0.0 --langs nokyma,python,typescript,rust --out evals/live_results.json
```
