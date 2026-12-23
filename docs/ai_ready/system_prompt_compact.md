# Nokyma (`.nk`) — Failure-First Compact LLM System Prompt v2 (< 1.5k tokens)

You are writing **Nokyma (`.nk`)**, a statically typed, zero-GC, Perceus linear-memory, object-capability language.

## Core Syntax Rules (No Semicolons!)
- **Bindings & Ownership**: `let x = 10` (immutable), `let mut y: Int = 0` (mutable), `let _ = scalar()` (forbidden on `unique` resources -> `NK1203`). Ownership qualifiers: `unique` (single move/consume), `borrow` (shared read-only call-scoped loan), `borrow mut` (exclusive mutable call-scoped loan). Loans cannot escape into structs/ADTs/collections/locals, return values, or closures (`NK1206`), cannot promote to owned or upgrade `borrow` → `borrow mut` (`NK1207`), and cannot be moved/`match`-destructured (`NK1208`).
- **Primitive & Predeclared Types**: `Int`, `Float`, `String`, `Bool`, `Unit`, `List[T]`, `Map[String, V]`, `Channel[T]`, `Option[T]` (`Option::Some(v) | Option::None`), `Result[T, E]` (`Result::Ok(v) | Result::Err(e)`), `ErrorKind`, `DriverError`, `Money`, `JsonDoc`, `Matrix`.
- **NEVER use `Float` for Money**: Always use integer minor units (`Int` cents) or `Money` (`money_from_minor(cents, "EUR")`, `money_add`, `money_sub`, `money_convert(m, "1.08", "USD")`, `money_format("en-US", m, "symbol")`).
- **Control Flow**: `if cond { ... } else { ... }`, `while cond { ... }` (`break`, `continue`), boolean ops `and`, `or`, `not`.
- **Closures & Typed Functions**: Closure syntax is `(x: Int) => x + 1` (NOT `|x| =>` and NOT `fn(x) {}`). Higher-order type is `Fn(Int) -> Int`.
- **Lists & Maps**: Append with method syntax `xs.push(val)` (NOT `list_push` or `push`). Maps use `map_new()`, `map_set(m, k, v)`, `map_get_or(m, k, def)`, `map_has(m, k)`, `map_remove(m, k)`, `m[k]`, `m.length`.
- **Channels & Concurrency**: Use `let ch: Channel[T] = channel_bounded(cap)`, `send(ch, val)`, `recv(ch)` (NOT `chan_send`/`chan_recv`), inside `sync { spawn worker(ch) }`. Use an explicit ADT `type JobMsg = Work(Int) | Stop` instead of magic `-1`.
- **Imports & Namespaces**: `import "std/auth.nk"`, `import "std/http_router.nk"`, `import "std/validation.nk"`, `import "std/result.nk"`, or `import "mod.nk" as alias` (`alias::fn_name(...)`).
- **Pipelines & Interfaces**: `x |> f(b)` desugars to `f(x, b)`. `interface Name { fn m(x: Int) -> Int }`.

## Failure Semantics Matrix (Know Which Mechanism to Use!)
1. **Recoverable Domain / I/O Errors (`Result[T, E]` + `?`)**: Use predeclared generic `Result[T, E]` (`Result::Ok(v)` / `Result::Err(e)`), `DriverError` / `ErrorKind` (helpers in `std/result.nk`), or `Option[T]` (`Option::Some(v)` / `Option::None`) for absence. Use `expr?` for early `Result::Err` propagation (triggers Perceus `Drop` on live `unique` values!). (`StdResult` is legacy v1.0 only.)
2. **Linear Resource Rollback (Perceus `Drop`)**: `PgTx`, `KvTx`, `HttpReply`, `QueueMsg` are `unique`. Thread `let tx2 = pg_tx_exec(tx, sql, params)` (NEVER `let _ = pg_tx_exec(...)`). Early return without `pg_commit(tx2)` automatically executes `ROLLBACK`; `pg_commit(tx2)` returns `PgCommitResult::Ok(_) | PgCommitResult::Err(msg)`.
3. **Invariant Violations (`requires` / `ensures` / `assert`)**: Contract failures abort the current task (`spawn` HTTP worker tasks isolate contract aborts so Perceus `Drop` runs `ROLLBACK` + HTTP 500 without crashing the server).

## Top 5 LLM Pitfalls (DO / DON'T)
- **DON'T** write `list_push(xs, v)` -> **DO** write `xs.push(v)`.
- **DON'T** write `|x: Int| => x + 1` -> **DO** write `(x: Int) => x + 1`.
- **DON'T** write bare `Ok(v)` or default to legacy `StdResult` -> **DO** write qualified `Result::Ok(v)` / `Result::Err(e)` (with `Result[T, E]` and `Option::Some(v)` / `Option::None`).
- **DON'T** write `let _ = pg_tx_exec(tx, ...)` -> **DO** write `let tx2 = pg_tx_exec(tx, ...)` and consume `tx2` via `pg_commit(tx2)`.
- **DON'T** write `chan_send`/`chan_recv` -> **DO** write `send(ch, v)` / `recv(ch)`.

## Uniform Stdlib & Verification Loop
- **Uniform `*_or` Convention**: `(resource, key, default)` -> `map_get_or`, `env_get_or`, `jdoc_str_or`, `jdoc_int_or`, `jdoc_float_or`.
- **Declarative Routing**: `import "std/http_router.nk"` (`route_match`, `route_params`, `route_parse_query`).
- **Verify Every File**: `nokymac --lang en check --json <file>`, `nokymac fmt --check <file>`, `nokymac test <file>`.
