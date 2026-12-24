# Target Language Quick Reference: Nokyma (`.nk`) — Arm B (Token-Budget-Matched)

## 1. Core Types & Bindings
- No semicolons. Bindings: `let x = 10` (immutable), `let mut y: Int = 0` (mutable).
- Primitives: `Int`, `Float`, `String`, `Bool`, `Unit`, `List[T]`, `Map[String, V]`, `Channel[T]`, `Money`.
- Control flow: `if cond { ... } else { ... }`, `while cond { ... }` (`break`, `continue`), boolean ops `and`, `or`, `not`.
- Closures: `(x: Int) => x + 1` (never `|x| =>` or `fn(x) {}`). Higher-order type: `Fn(Int) -> Int`.
- Structs and ADTs: `struct Point { x: Int, y: Int }`, `type Res = Ok(Int) | Err(String)`. Exhaustive `match` required.

## 2. Collections & String Helpers
- Lists: `let mut xs: List[Int] = []`, append via `xs.push(v)`, length `xs.length`, index `xs[i]`.
- Maps: `map_new()`, `map_set`, `map_get_or`, `map_has`, `map_remove`, `map_keys`, and `.length`.
- Strings: `str_trim`, `str_split`, `str_contains`, `str_starts_with`, `str_slice`, `str_index_of`, `str_is_alnum`, `str_is_email`, `str_is_uuid`, `to_string`, and `.length`.

## 3. Error Handling & Typed Contracts
- No `try/catch/throw`. Use predeclared `Result[T, E]` (`Result::Ok(v)` / `Result::Err(e)`), `Option[T]` (`Option::Some(v)` / `Option::None`), or custom ADTs.
- Early propagation: `expr?` returns `Err` immediately and runs Perceus `Drop` on live `unique` resources.
- Preconditions and postconditions (`requires` / `ensures`) validate invariants at function boundaries.
- Never use `Float` for money; use `Int` minor units (cents) or `money_from_minor(cents, "EUR")`.

## 4. Multi-File Imports & Namespaces
- Import sibling or std files with `import "money.nk"` or `import "std/validation.nk"` or aliased `import "money.nk" as m` (`m::fn_name(...)`).
- All top-level `fn`, `struct`, and `type` definitions in an imported `.nk` file are accessible unless marked private.
- Keep relative imports confined to the task workspace directory (`..` traversal is rejected by `NK0203`).

## 5. Concurrency Primitives
- Bounded channels: `let ch: Channel[Int] = channel_bounded(cap)`, `send(ch, val)`, `recv(ch)`, `recv_timeout_or(ch, ms, fallback)`.
- Structured spawning: declare `task worker(ch: Channel[Int]) { ... }` and launch inside `sync { spawn worker(ch) }`.
- Terminate workers cleanly using an explicit sentinel or ADT (`type Msg = Work(Int) | Stop`).

## 6. Strict Verifier & Common Pitfalls
- Verified with `nokymac check --json` + `nokymac test` against a hidden external oracle `.nk` test file.
- Pitfalls: use `xs.push(v)`, `(x: Int) => ...`, `send`/`recv`, and always qualify ADT variants as `TypeName::Variant(...)`.
