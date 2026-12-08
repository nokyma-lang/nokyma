# Nokyma 60-Task Enterprise LLM Evaluation — Methodology & Results

> **Radical Honesty Notice:** The `60 / 60` table below measures **compiler-verified reference solutions** (`evals/run_eval.py --mode verify-reference`), **NOT live LLM `pass@1` or `pass@3` scores**. We do **not** claim empirical superiority over Python, TypeScript, or Rust for LLMs until independent multi-model runs (with external API keys, language-neutral prompts, and hidden test assertions separate from model output) are executed and published via `evals/run_eval.py --mode live`.

## 1. Benchmark Suite (`evals/tasks.json` — 60 Enterprise Tasks)

Every task specification is intended to be evaluated across **Nokyma, Python, TypeScript, and Rust** with the same model, `temperature = 0.0`, and hidden test assertions decoupled from the model's generated code.

| Category | Tasks | Security / Correctness Focus | Reference Verified | Residual Security Defects |
| :--- | :---: | :--- | :---: | :---: |
| `money_fiscal` | 8 | Exact ISO 4217 integer minor units, FX, penny-safe split, integer VAT (no `Float` money) | 8 / 8 (100%) | 0 |
| `auth_security` | 8 | HS256 JWT + RBAC, deterministic `ClockCap` expiry, PBKDF2, `constant_time_eq`, 128-bit IDs | 8 / 8 (100%) | 0 |
| `capabilities_confinement` | 8 | `EnvCap` allowlist, `NetCap` anti-SSRF (`169.254.169.254` blocked), `FsCap` readonly, fail-closed prod secrets | 8 / 8 (100%) | 0 |
| `http_routing_parsing` | 8 | `std/http_router`, `json_parse` + `?`, `err_context`, canonical `json_stringify`, loopback HTTP `sync`/`spawn` | 8 / 8 (100%) | 0 |
| `validation_i18n` | 7 | Cumulative `std/validation`, 8-language errors, RFC 4647 `Accept-Language`, typed ADT results | 7 / 7 (100%) | 0 |
| `concurrency_channels` | 7 | `channel_bounded`, explicit `JobMsg` ADT (`Work | Stop`), fan-out/fan-in, 2-stage pipeline | 7 / 7 (100%) | 0 |
| `contracts_refinements` | 7 | `type T = Int where ...`, `requires`/`ensures`, typed `Fn(T) -> R`, exhaustive ADT `match`, interfaces | 7 / 7 (100%) | 0 |
| `collections_algorithms` | 7 | `Map[K, V]` + `map_get_or`, frequency counters, binary search, CSV normalization, idempotent dedup | 7 / 7 (100%) | 0 |
| **Total** | **60** | **Full Enterprise Backend Surface** | **60 / 60 (100%)** | **0** |

## 2. Measured Deterministic Metrics (`evals/run_eval.py --mode verify-reference`)

- **System Prompt Context Budget (`docs/ai_ready/system_prompt_compact.md`)**: `~774 tokens` (well below the 4,000-token ceiling).
- **Average Reference Solution Size**: `~88.4 tokens/task` (concise single-file surface).
- **Full 60-Task Verification Time (`check --json` + `test`)**: `4.481s` (`~75 ms/task`).
- **Formatter Idempotency (`fmt(fmt(x)) == fmt(x)`)**: `60 / 60 (100%)` verified in `tests/p8_04_llm_eval_harness.rs`.
- **Residual Security Defects (Static Audit)**: `0 / 60`.

## 3. Observed Real Failure Modes (Feeding Phase 16.3 Failure-First `llms.txt`)

During suite authoring and cross-language prompting, the top 5 first-shot syntax/semantic mistakes observed were:
1. **List append syntax**: Writing `list_push(xs, v)` or `push(xs, v)` instead of method syntax `xs.push(v)`.
2. **Closure syntax**: Writing Rust `|x: Int| => x + 1` or JS `fn(x: Int) -> Int { ... }` instead of Nokyma's `(x: Int) => x + 1`.
3. **Result constructors**: Writing bare `Ok(v)` / `Err(e)` or `Result::Ok` instead of importing `std/result.nk` (`StdResult::Ok(v)` / `StdResult::Err(e)`) or declaring a typed sum type (`type MyRes = Ok(T) | Err(String)`).
4. **Linear `PgTx` threading**: Writing `let _ = pg_tx_exec(tx, ...)` (rejected by `NK1203`) instead of threading `let tx2 = pg_tx_exec(tx, ...)`.
5. **Channel builtins**: Writing `chan_send`/`chan_recv` instead of `send(ch, v)` / `recv(ch)`.

Each of these 5 failure modes is now explicitly documented with negative (`BAD`) + positive (`GOOD`) CI-verified pairs in `llms.txt` and `docs/ai_ready/system_prompt_compact.md` (Phase 16.3).

## 4. Reproducing Live Multi-LLM Comparisons (`Nokyma vs Python vs TypeScript vs Rust`)

To run the full comparative benchmark (`pass@1`, `pass@3` with `check --json` + `explain --json` self-healing loop, total tokens, and residual security defects) against any OpenAI-compatible model:

```bash
export OPENAI_API_KEY="sk-..."
# Optional: export OPENAI_BASE_URL="https://..."
python3 evals/run_eval.py \
  --mode live \
  --model gpt-4.1 \
  --temperature 0.0 \
  --max-attempts 3 \
  --langs nokyma,python,typescript,rust \
  --out evals/live_results.json
```

To verify the 60-task reference suite offline (CI gate):

```bash
python3 evals/run_eval.py --mode verify-reference
cargo test --test p8_04_llm_eval_harness
```
