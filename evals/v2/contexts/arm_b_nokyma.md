# Target Language Quick Reference: Nokyma (.nk) — Arm B (Token-Budget-Matched)

## 1. Core Types and Bindings
- Newline-delimited with no semicolons. Double-quoted strings only, never single quotes.
- Bindings: `let x = 10` (immutable), `let mut y: Int = 0` (mutable).
- Types: Int, Float, String, Bool, Unit, List[T], Map[K, V], Channel[T], Money.
- Control flow: if/else, while, `for i in 0..n`, `for x in xs`, break, continue, and word boolean operators `and`, `or`, `not`.
- Closures: `(x: Int) => x + 1` with type `Fn(Int) -> Int`.
- Structs are immutable (`struct Point { x: Int, y: Int }`). Update fields functionally via `p = p with { x: 2 }`, never in-place field assignment. Sum types (`type Res = Ok(Int) | Err(String)`) require exhaustive `match`.

## 2. Collections and String Helpers
- Lists: `let mut xs: List[Int] = []`, append `xs.push(v)`, `.length`, indexing `xs[i]`, indexed update `xs[i] = val`.
- Maps: `map_new()`, `m[k] = v`, `map_get_or`, `map_has`, `map_keys`.
- Strings: `str_trim`, `str_split`, `str_contains`, `str_starts_with`, `str_slice`, `str_index_of`, `str_is_alnum`, `str_is_email`, `str_is_uuid`, `to_string`, `.length`.

## 3. Error Handling and Typed Contracts
- No exceptions or try/catch. Use `Result[T, E]` (`Result::Ok(v)` / `Result::Err(e)`), `Option[T]` (`Option::Some(v)` / `Option::None`), or domain sum types.
- Propagate errors early with `?`, triggering Perceus `Drop` cleanup on live `unique` resources.
- Preconditions (`requires`) and postconditions (`ensures`) validate function invariants.
- Never use Float for money; use Int cents or `money_from_minor`.

## 4. Multi-File Imports and Flat Scope
- Import sibling or std files with `import "money.nk"` or `import "std/validation.nk"`.
- Imported functions, structs, and types enter flat scope directly: use unqualified names without a module prefix, reserving `::` strictly for sum-type variants (`Type::Variant`).
- Relative imports must stay inside the task workspace (`..` traversal is rejected).

## 5. Concurrency Primitives
- Bounded channels: `channel_bounded(cap)`, `send(ch, val)`, `recv(ch)`, `recv_timeout_or(ch, ms, fallback)`.
- Declare workers with `task worker(ch: Channel[Int])` and launch inside `sync { spawn worker(ch) }`, terminating cleanly via an explicit sentinel or sum-type message.

## 6. Verification and Common Pitfalls
- Verified with `nokymac check --json` and `nokymac test` against a hidden external oracle suite.
- Pitfalls: use `s = s with { f: v }` instead of field mutation, `not` instead of exclamation negation, double-quoted strings, `xs.push(v)`, and flat imported symbol names.
