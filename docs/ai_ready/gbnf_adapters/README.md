# Constrained-Decoding GBNF Adapters for Nokyma (`llama.cpp`, `Ollama`, `vLLM`)

Using [`../nokyma.gbnf`](../nokyma.gbnf) (exported identically by `nokymac grammar --gbnf`), even small 7B–14B local LLMs emit **100% syntactically valid Nokyma** on the first token pass — eliminating syntax hallucination turns.

## 1. `llama.cpp` (`llama-cli` / `llama-server`)

```bash
chmod +x docs/ai_ready/gbnf_adapters/llamacpp_adapter.sh
MODEL=/path/to/qwen2.5-coder-7b-instruct.gguf \
  ./docs/ai_ready/gbnf_adapters/llamacpp_adapter.sh \
  "Write a Nokyma function with refined type Age (13..120) and main()."
```

## 2. `vLLM` (OpenAI-Compatible `guided_grammar`)

```bash
python3 docs/ai_ready/gbnf_adapters/vllm_adapter.py \
  --base-url http://127.0.0.1:8000/v1 \
  --model Qwen/Qwen2.5-Coder-7B-Instruct \
  --prompt "Write a pure Nokyma function computing factorial(6) and asserting 720 in main()."
```

## 3. `Ollama` (with `nokymac check --json` self-repair loop)

```bash
python3 docs/ai_ready/gbnf_adapters/ollama_adapter.py \
  --url http://127.0.0.1:11434 \
  --model qwen2.5-coder:7b \
  --prompt "Write a Nokyma function using tuple destructuring and m[k] = v."
```

## CI Validation

```bash
python3 scripts/validate_gbnf.py
```
