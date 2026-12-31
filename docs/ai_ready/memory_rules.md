# Nokyma Memory, Linearity & Share-Nothing Rules (`v0.10.0-alpha.1` — AI-Ready)

This file specifies the exact static and runtime invariants enforced by `src/semantic/typecheck/linearity.rs`, `src/semantic/typecheck/captures.rs`, `src/ir/perceus.rs`, `src/runtime/bytecode/vm.rs`, and `src/codegen/c_runtime.rs`.

---

## 1. Linear Ownership (`unique`, `borrow`, `borrow mut`)

| Qualifier | Meaning | Allowed Operations | Forbidden Operations (Compile-Time Error) |
| :--- | :--- | :--- | :--- |
| `unique` | Exclusive ownership | Read fields (`.length`), pass to `borrow` or `borrow mut` param, move into `unique` param / pipeline / `spawn` / `send` (once) | Reading or moving again after consumption (`NK1201` use-after-move); discarding with `let _ = ...` (`NK1203`); consuming an outer `unique` variable inside a `while` loop (`NK1204`) |
| `borrow` | Shared, read-only temporary view | Read fields, pass to another `borrow` param; coexist with other shared loans of the same place | Promoting/passing to `unique` or `borrow mut`, returning/storing it, passing into `task`, `spawn`, `send`, or capturing it in an escaping closure |
| `borrow mut` | Exclusive, mutable call-scoped loan | Read/mutate through APIs requiring `borrow mut`; temporarily reborrow as `borrow` or `borrow mut` for a nested call; owner remains available after the call | Aliasing any other loan or move of the same place (including scalar places); upgrading from `borrow`; moving, storing, returning, sending, spawning, or capturing in an escaping closure |
| *(unqualified)* | Owned value (`Int`, `Float`, `Bool`, `String`, `List`, `Map`, `Struct`, `Enum`, `Channel`) | Copy/share via Perceus `Dup`, move on final use | Reassigning without `let mut` (`NK1205`) |

**Loan rules:** A mutable reborrow suspends the parent loan for the duration of the nested call; the parent resumes when that call returns. All projections of one root are conservatively treated as overlapping in v1. Identity-bearing resources derived from a borrowed root cannot be stored in locals or destructured with `match` unless the expression is proven `Fresh`; value-only matches remain allowed. Loans are call-scoped; the checker does not infer general escaping lifetimes.

### Control-Flow Linearity Rules
- **Branch Divergence Guard:** If an `if` branch diverges (`return`, `break`, `continue`), moves inside that branch do NOT poison the post-`if` environment.
- **Branch Merging:** If a `unique` variable is consumed in either non-diverging branch of an `if`/`else`, it is considered consumed after the `if`.
- **Loops (`while`):** Consuming a `unique` variable declared outside the `while` body is rejected statically (`NK1204`). Moving a `unique` variable declared *inside* the loop body is allowed.

---

## 2. Perceus Optimizer (`src/ir/perceus.rs`)

Operates on `Nokyma IR` via backward liveness analysis (zero tracing GC, zero runtime cycle collector):

1. **Right-to-Left Expression Liveness:** Compound expressions (`Binary`, `Call`, `StructInit`, `ListLiteral`, `EnumInit`, `Index`) are analyzed right-to-left so `y = y + y` emits `Dup(y)` + `Var(y)` + `Move(y)` instead of double-moving `y`.
2. **`Move` (In-Place Consumption):** The last live read of an owned variable is lowered to `IrExpr::Move(name)` (`OpCode::MoveLocal` / `OpCode::MoveVar`).
3. **`Dup` (Reference Increment):** Non-final reads of owned variables emit `IrStmt::Dup(name)` (`OpCode::Dup`).
4. **`Drop` (Deterministic Deallocation):** Emitted automatically for unused parameters, dead variables after last use, and branch-exclusive early-return cleanup (triggering deterministic SQL `ROLLBACK`, KV rollback, HTTP 500, or queue requeue).
5. **Loops (`while`):** Backward liveness runs to a **fixed point** so variables needed across iterations stay live.
6. **`match` Pattern Isolation:** Pattern-bound variables are scoped to their arm and restored on `EndMatchArm`.

---

## 3. Share-Nothing Concurrency & Task Isolation (`task`, `spawn`, `sync`, `Channel[T]`)

1. **`task` Signature Rule:** `task` declarations CANNOT accept `borrow` or `borrow mut` parameters.
2. **Capture Isolation (`spawn` & closures):**
   - Static check (`captures.rs`): rejects any `borrow` or `borrow mut` variable referenced directly or nested inside `ListLiteral`, `StructInit`, `EnumInit`, `Call`, or lambda captures inside `spawn`.
   - Runtime (`BytecodeVm` & C11 AOT): transfers ownership of moved captures into an isolated child environment / `pthread` argument struct.
3. **Structured Concurrency (`sync`) & Task Isolation:**
   - Every function owns an implicit root task scope. A spawned task belongs to the innermost active `sync` scope, or to the root scope when no explicit `sync` is active. The owning scope joins its children before leaving, including early `return`, `break`, or `continue` where applicable.
   - **IR VM / Bytecode VM:** HTTP worker tasks that own a `unique HttpReply` are isolated: a contract violation triggers deterministic Perceus cleanup (HTTP 500 + rollback of an uncommitted `PgTx`) without terminating the server. Ordinary `sync` task failures propagate to the parent after sibling tasks have been joined.
   - **C11 AOT (`--native`):** Each `pthread` trampoline activates `nk_task_jmp_active` + `setjmp(nk_task_jmp)` so task assertions and runtime traps unwind the failing task and propagate through the owning task scope.
   - **AOT HTTP capability boundary:** The current native HTTP API is `http_aot_bind`, `http_aot_addr`, `http_aot_serve_once`, and `http_aot_close`. `http_aot_serve_once` accepts one connection and emits the caller-supplied fixed status/body; it returns the request method and path. This API does **not** expose the VM `HttpInbound` / linear `HttpReply` handler model, concurrent per-request workers, automatic HTTP 500 on dropped replies, or request-scoped transaction rollback. Do not claim VM HTTP-worker isolation or server-continuity parity for this AOT API.
4. **Typed Channels (`Channel[T]`):**
   - `channel()` (unbounded) and `channel_bounded(cap)` (backpressure).
   - `send(ch, val)` enforces `val: T`, rejects `borrow` and `borrow mut`, and consumes `unique` ownership.
   - `recv(ch)` and `recv_timeout_or(ch, ms, default)` receive messages without busy-waiting (`recv_waiters`/`send_waiters` in AOT `NkChan`, verified 0 data races under TSan).

---

## 4. Perceus RAII Linear Resources & Zero-Copy COW Reuse

1. **Zero-Copy `Matrix` Mutation (`in_place_reuses`):** `Matrix` wraps `Arc<Vec<f64>>` (VM) / `NkMat` (AOT). When `rc == 1`, mutations happen in-place with **0 heap allocations**.
2. **`O(1)` COW `Map[K, V]`:**
   - **Bytecode VM:** `Value::Map(Arc<BTreeMap<String, Value>>)` intercepts `m = map_set(m, ...)` and mutates in-place via `Arc::make_mut` when `strong_count == 1`.
   - **C11 AOT:** `NkMap` (FxHash64 + splitmix64 open-addressing) mutates in-place when `rc == 1`, using non-atomic RC (`NK_SINGLE_THREADED`) when the module has no `spawn`/`channel` and immortal `.rodata` string literals (`NK_IMMORTAL_RC`).
3. **Deterministic `PERCEUS_DROP` Cleanup on Linear Resources:**
   - `unique PgTx`: if dropped without `pg_commit(tx)` / `pg_rollback(tx)`, `Drop` executes SQL **`ROLLBACK`** automatically.
   - `unique KvTx`: if dropped without `kv_commit(tx)`, `Drop` executes **`ROLLBACK`** automatically.
   - `unique HttpReply` (IR VM / Bytecode VM HTTP handler API): if dropped without `http_respond`/`http_json`, `Drop` writes **`HTTP/1.1 500 Internal Server Error`** and closes the socket. The current C11 AOT `http_aot_*` API does not expose `HttpReply` and has no equivalent automatic-drop response contract.
   - `unique QueueMsg`: if dropped without `queue_ack(msg)`, `Drop` **requeues** the message (or moves it to the DLQ once `attempts >= max_attempts`).
