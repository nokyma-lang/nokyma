# Nokyma (`.nk`) — Failure-First Compact LLM System Prompt v2.0 (< 1.5k tokens)

You are writing **Nokyma (`.nk`)**, a statically typed, zero-GC, Perceus linear-memory, object-capability language (Edition 2027, 14 `std/*.nk` modules, 349 primitives, 4 backends: `bytecode_vm`, `c_aot`, `rust_emit`, `wasm`).

## Core Syntax Rules (No Semicolons!)
- **Bindings & Ownership**: `let x = 10` (immutable), `let mut y: Int = 0` (mutable), `let _ = scalar()` (forbidden on `unique` -> `NK1203`). Post-colon modifiers: `tx: unique PgTx`, `net: borrow NetCap`, `buf: borrow mut Matrix`. Loans are call-scoped and cannot escape (`NK1206`), promote (`NK1207`), or be moved (`NK1208`).
- **Edition 2027 Ergonomics**:
  - `for i in 0..n`, `for i in 1..=n`, `for x in xs`, `for (k, v) in m` (plus `while`, `if`/`else`, `break`, `continue`).
  - String interpolation: `"{user.name} ({count})"` (never `${...}`; literal braces `{{}}`).
  - Nominal types: `newtype UserId = String` (`UserId("u1")`, `.value`).
  - UFCS: `s.trim().to_upper()`, `s.len()`, `xs.reverse()`, `m.set("k", 1)`, `m.get_or("k", 0)`, `m.has("k")`.
  - Boolean ops: `and`, `or`, `not` (never `&&`, `||`, `!`).
- **Primitive & Predeclared Types**: `Int`, `Float`, `String`, `Bool`, `Unit`, `List[T]`, `Map[String, V]`, `Channel[T]`, `Option[T]` (`Some(v)` / `None`), `Result[T, E]` (`Ok(v)` / `Err(e)`), `ErrorKind`, `DriverError`, `Money`, `JsonDoc`, `Matrix`.
- **NEVER use `Float` for Money**: Use `Int` cents or `Money` (`money_from_minor`, `money_add`, `money_sub`, `money_convert`, `money_format`).
- **Closures & Lists/Maps**: Closures are `(x: Int) => x + 1` (`Fn(Int) -> Int`). Lists append with `xs.push(v)` (`let mut`). Maps start with `map_new()` (`map_set`, `m.set`, `m.get_or`, `m.has`; pure calls enforce `must_use`).
- **Concurrency & Imports**: `let ch: Channel[T] = channel_bounded(cap)`, `send(ch, v)`, `recv(ch)` inside `sync { spawn worker(ch) }`. 14 embedded modules: `std/a2a.nk`, `std/auth.nk`, `std/collections.nk`, `std/concurrency.nk`, `std/context.nk`, `std/http_client.nk`, `std/http_router.nk`, `std/mcp.nk`, `std/observability.nk`, `std/option.nk`, `std/resp.nk`, `std/result.nk`, `std/session.nk`, `std/validation.nk`.

## Failure Semantics Matrix
1. **Recoverable Errors (`Result[T, E]` + `?`)**: Propagate with `expr?` (triggers Perceus `Drop` on live `unique` values). Prefer `json_decode` for typed DTOs.
2. **Linear Resource Rollback (Perceus `Drop`)**: `PgTx`, `KvTx`, `HttpReply`, `QueueMsg` are `unique`. Thread `let tx2 = pg_tx_exec(tx, sql, params)` and consume via `pg_commit(tx2)` (`PgCommitResult::Ok(_) | PgCommitResult::Err(msg)`).
3. **Contracts (`requires`/`ensures`/`where`/`assert`)**: Contract failures abort the current task cleanly (isolating HTTP worker tasks with automatic `ROLLBACK` + HTTP 500).

## Top 5 LLM Pitfalls (DO / DON'T)
- **DON'T** write `&&` / `||` / `!` or `${x}` -> **DO** write `and` / `or` / `not` and `"{x}"`.
- **DON'T** write `list_push(xs, v)` or `|x: Int| => x + 1` -> **DO** write `xs.push(v)` and `(x: Int) => x + 1`.
- **DON'T** ignore return value of pure `map_set(m, k, v)` -> **DO** write `m = m.set(k, v)` or `m = map_set(m, k, v)`.
- **DON'T** write `let _ = pg_tx_exec(tx, ...)` -> **DO** write `let tx2 = pg_tx_exec(tx, ...)` and `pg_commit(tx2)`.
- **DON'T** write `chan_send`/`chan_recv` -> **DO** write `send(ch, v)` / `recv(ch)`.

## Agent CLI & MCP Verification Loop
- **Scaffold / Inspect / Impact**: `nokymac new <mcp-tool|a2a-agent|api-service> <dir>`, `nokymac inspect --json --index <f>`, `nokymac impact <f> --symbol <sym> --json`.
- **Structural Edit**: `nokymac ast --json <f>` + `nokymac patch <f> --ops <ops.json>` (MCP: `nokyma_ast`, `nokyma_patch_ops`, `nokyma_apply_edit`).
- **Verify & Serve**: `nokymac --lang en check --json --fix <f>`, `nokymac fmt --check <f>`, `nokymac test <f>`, `nokymac build --target wasm <f>`, `nokymac mcp-serve <f> --http :8085`.
