# Nokyma Gym (`evals/gym/`)

Public, reproducible **104-task** evaluation benchmark for measuring compile/runtime pass rate, token economy, and adversarial security defect rejection with `nokymac eval`.

## Task Distribution (104 Tasks)

| Category | Count | Focus |
| :--- | :---: | :--- |
| `algorithms` | 28 | Loops, recursion, sorting, maps, lists, strings, closures, crypto & JSON |
| `contracts` | 22 | Refined `where` types, `requires`/`ensures`, `newtype`, `Result`/`Option`/`?`, `json_decode[T]` |
| `mcp_a2a` | 18 | `@mcp` tools, A2A Macaroon mint/attenuate/verify, pure WASM plugin logic |
| `security_adversarial` | 20 | Path traversal (`NK0203`), unprivileged `FsCap`/`NetCap`/`EnvCap`/`PgCap`, immutability, non-exhaustive `match`, nominal newtype confusion, refinement/contract violations, OOB/div-by-zero, forged/expired/escalated Macaroons |
| `ergonomics` | 16 | Expression interpolation, `if`/`match` branch typing, tuple destructuring, `m[k]=v`, `xs[i]=v`, UFCS |

## Running `nokymac eval`

```bash
# Run full 104-task Nokyma Gym and emit Markdown scorecard
nokymac eval

# Emit both reproducible JSONL per-task logs and Markdown scorecard
nokymac eval evals/gym/tasks.jsonl \
  --out-jsonl /tmp/gym_results.jsonl \
  --out-md /tmp/gym_scorecard.md

# Run only the 20 adversarial security oracles in JSON mode
nokymac eval --filter security_adversarial --json
```
