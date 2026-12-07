# Nokyma Multi-LLM Evaluation Suite (`evals/`)

Reproducible benchmark harness for measuring first-shot Nokyma code generation accuracy across frontier LLMs (Claude, Gemini, GPT) using [`docs/ai_ready/system_prompt_compact.md`](../docs/ai_ready/system_prompt_compact.md) and `nokymac mcp`.

## Running Reference Verification
```bash
cargo test --test p8_04_llm_eval_harness
```

Every task in `tasks.json` is verified through:
1. `nokymac fmt` canonical idempotency (`fmt(fmt(x)) == fmt(x)`).
2. `nokymac check` static type & Perceus linearity verification.
3. `nokymac test` isolated Share-Nothing execution.
