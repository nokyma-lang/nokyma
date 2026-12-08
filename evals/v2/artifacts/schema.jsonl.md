# JSONL Telemetry Artifact Schema (`evals/v2/artifacts/*.jsonl`)

Every model invocation in `evals/v2/harness/runner.py live` appends one newline-delimited JSON object (`EvalRecord`) with the following exact fields:

| Field | Type | Description |
| :--- | :--- | :--- |
| `run_id` | `string` | Unique identifier for the benchmark sweep |
| `timestamp_utc` | `string` | ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) |
| `task_id` | `string` | Task identifier (`t01_multifile_invoice` .. `t24_sec_path_ssrf_guard`) |
| `category` | `string` | `multifile`, `bugfix`, `refactor`, `error_handling`, `validation`, `concurrency_security` |
| `language` | `string` | `nokyma`, `typescript`, `python`, or `rust` |
| `arm` | `string` | `A` (zero-prompt), `B` (token-matched docs), `C` (tool/repair loop) |
| `provider` | `string` | `openai`, `anthropic`, or `google` |
| `model_family` | `string` | Provider model family for cross-family aggregation |
| `model_requested` | `string` | Requested model alias (e.g. `gpt-4.1`) |
| `model_version` | `string` | Exact snapshot/version returned by the provider API |
| `temperature` | `float` | Sampling temperature |
| `repetition` | `int` | Independent repetition index (`1..R`) |
| `attempt` | `int` | `1` for initial sample; `2..N` for sequential Arm C repairs |
| `mode` | `string` | `"sample"` (attempt 1) or `"repair"` (attempt > 1) |
| `prompt_tokens` | `int` | Exact input tokens reported by provider API `usage` |
| `completion_tokens` | `int` | Exact output tokens reported by provider API `usage` |
| `cached_tokens` | `int` | Exact cached input tokens reported by provider API `usage` |
| `total_tokens` | `int` | Exact total tokens reported by provider API `usage` |
| `context_overhead_tokens` | `int` | Extra system/docs tokens above Arm A neutral prompt |
| `usage_source` | `string` | `"provider_api"` (exact) or `"missing"` (never fabricated) |
| `usd_cost` | `float` | Exact USD cost computed from `evals/v2/pricing.json` |
| `latency_ms` | `float` | Provider API round-trip latency in milliseconds |
| `verifier_latency_ms` | `float` | External compiler/typechecker/test execution time in milliseconds |
| `tool_calls` | `int` | Number of verifier/diagnostic CLI invocations |
| `passed` | `bool` | `true` iff compilation, strict typechecking, and ALL hidden oracle tests passed |
| `compile_ok` | `bool` | Whether compilation succeeded |
| `typecheck_ok` | `bool` | Whether strict type checking (`nokymac check`, `tsc --strict`, `mypy --strict`, `rustc`) passed |
| `oracle_passed` | `int` | Count of passing hidden oracle test cases |
| `oracle_total` | `int` | Total hidden oracle test cases |
| `per_oracle_results` | `array` | Per-test `{name, passed, detail}` list |
| `error_summary` | `string` | Redacted compiler/test diagnostic summary (truncated to 2,500 chars) |
| `unified_diff` | `string` | Unified diff against starter files (attempt 1) or previous attempt |
| `static_defects` | `array` | Language-fair static anti-pattern findings |
| `solution_files` | `object` | Map of `{relative_path: source_code}` submitted by the model |
