# Error and Driver Failure Audit — Nokyma v1.1.2

**Issue:** #109  
**Status:** Audit baseline / findings recorded; implementation changes intentionally excluded.  
**Repository ref inspected:** default branch `main`, workspace version `1.1.2`.

## 1. Scope and inventory

The source of truth for fixed native signatures is `src/stdlib/mod.rs::fixed_signatures()`. Parsing the actual `StdlibSignature` entries yields **192 fixed signatures**, of which **75 belong to I/O, persistence, network, messaging, or their capability/resource setup**. This corrects the rough count stated in earlier discussion: 205 was a count of textual `name:` occurrences, not signature entries.

The 75 relevant signatures are:

| Subsystem | Public primitives | Count |
|---|---|---:|
| Filesystem/capability | `fs_sandbox`, `fs_narrow`, `fs_readonly`, `fs_is_readonly`, `fs_write_text`, `fs_append_text`, `fs_read_text`, `fs_exists`, `fs_delete`, `fs_list_dir` | 10 |
| KV | `kv_open`, `kv_get`, `kv_has`, `kv_len`, `kv_commit_count`, `kv_rollback_count`, `kv_begin`, `kv_tx_put`, `kv_tx_delete`, `kv_commit`, `kv_rollback`, `kv_save_snapshot`, `kv_load_snapshot` | 13 |
| HTTP | `http_listen`, `http_listener_addr`, `http_accept_once`, `http_accept_req`, `http_respond`, `http_get`, `http_post_json`, `http_put_json`, `http_delete`, `http_request` | 10 |
| Queue | `queue_open`, `queue_push`, `queue_lease`, `queue_msg_body`, `queue_msg_attempts`, `queue_ack`, `queue_nack`, `queue_len`, `queue_dlq_len`, `queue_acked_count`, `queue_requeued_count` | 11 |
| SFTP / Email | `sftp_connect`, `sftp_put`, `sftp_get`, `sftp_list`, `email_sandbox`, `email_send`, `email_sent_count` | 7 |
| PostgreSQL | `pg_connect`, `pg_exec`, `pg_query_json`, `pg_begin`, `pg_tx_exec`, `pg_tx_query_json`, `pg_commit`, `pg_rollback`, `pg_query_doc`, `pg_tx_query_doc`, `pg_pool_stats` | 11 |
| MongoDB | `mongo_connect`, `mongo_upsert_doc`, `mongo_find_one`, `mongo_find_all`, `mongo_delete_one` | 5 |
| TCP | `tcp_connect`, `tcp_write`, `tcp_read`, `tcp_close` | 4 |
| HTTP AOT surface | `http_aot_bind`, `http_aot_addr`, `http_aot_serve_once`, `http_aot_close` | 4 |
| **Total** | | **75** |

This inventory covers fixed signatures. It does not claim that every one of these primitives is implemented by every backend. In particular, the project philosophy explicitly distinguishes the full Bytecode VM I/O runtime from the more limited C11 AOT surface.

## 2. Current error boundary

The common dispatcher is `src/stdlib/mod.rs::call_stdlib`. Subsystem adapters return `Option<Result<Value, String>>`; adapter errors are therefore propagated as a Rust `Err(String)` through the VM execution path. The bytecode VM's user-function call path returns the error rather than constructing a Nokyma-level recoverable sum type.

Consequences:

- Rust errors from a driver do not automatically become `HttpResult`, `PgCommitResult`, or a user-visible `Result[T,E]`.
- Unless a specific adapter converts the failure into an ADT, a driver failure becomes a runtime/task failure.
- `match` and `?` can only handle failures represented in the Nokyma value returned by the primitive; they cannot inspect an adapter `Err(String)` that has already escaped the call boundary.
- The current boundary therefore conflates invalid native-call arguments, capability violations, infrastructure failures, and some internal errors into the same runtime error channel. The eventual contract work must distinguish them without introducing exceptions.

## 3. Findings by subsystem

### 3.1 MongoDB — high priority; relevant to the Petshop incident

**Public signatures:** `mongo_connect(NetCap, String, String) -> MongoCap`; writes return `Bool`; reads return `String`.

**Implementation:** `crates/nokyma-mongodb/src/lib.rs`.

- `MongoCapData::connect_pooled(endpoint, database)` extracts credentials embedded in the endpoint. If none are present, it checks `MONGO_INITDB_ROOT_USERNAME` / `MONGO_USER` and `MONGO_INITDB_ROOT_PASSWORD` / `MONGO_PASSWORD`.
- `MONGO_AUTH_DB` overrides the authentication source. Otherwise the default comes from `MongoConfig::default()`; confirm that default against the deployment's MongoDB initialization database.
- SCRAM-SHA-256 is performed in `dial_stream` only when both username and password are configured.
- `connect_with_config` performs a `ping` immediately after constructing the capability.
- `find_one_canonical` and `find_all_canonical` issue `find` commands and propagate `send_command` errors.
- `send_command` checks the server's `ok` field and returns `Err("Error MongoDB: ...")` for command failures. It attempts a fresh connection after a stream-level send/read error; the retry path can obscure the original transport failure if the new dial also fails.
- Several wire-decoding conversions use `try_into().unwrap()` after fixed-size slices. These are likely protected by preceding length checks, but should be documented/tested as parser invariants rather than treated as ordinary driver failures.

**Important diagnostic implication:** the public Nokyma signature does not expose a credential parameter. Authentication is currently configured indirectly through endpoint userinfo or process environment. The error `command find requires authentication` is consistent with the driver reaching MongoDB without an authenticated session, but this audit alone cannot establish which deployment variable or URI was missing. The next Petshop-specific check must compare the exact API container environment, the sanitized endpoint shape, auth source, and MongoDB's configured root/application user. Do not log the password or full credential-bearing URI.

### 3.2 PostgreSQL

**Public signatures:** connection, query, transaction and commit operations mostly expose `PgCap`, `Int`, `String`, `JsonDoc`, `Bool`, or `unique PgTx`; only `pg_commit` returns the discriminated `PgCommitResult`.

- `crates/nokyma-postgres` returns `Result<_, String>` for connect, pooled execution, queries and transaction operations.
- The adapter in `src/stdlib/postgres.rs` propagates these errors as `Some(Err(String))` for many operations.
- `pg_commit` is a positive precedent: the driver failure is converted into the `Err(String)` variant of `PgCommitResult`.
- Transaction adapters contain `args.pop().unwrap()` and `Mutex::lock().unwrap()`. Argument cardinality is checked nearby in the current paths; mutex poisoning is a distinct internal synchronization failure and should not be silently treated as a normal database error.
- The pool retries selected transport failures on a fresh connection. This behavior needs idempotency scrutiny: retrying a write after an ambiguous connection loss may duplicate effects unless the protocol establishes that the command was not applied.

### 3.3 Filesystem

- Public read/write/list operations return `String`, `Bool`, or `List[String]`, while the adapter can return `Err(String)` for permission, confinement, quota, I/O and path-resolution failures.
- `fs_exists` intentionally maps a missing path to `false`; that is a legitimate negative result, but it must remain distinguishable from permission or I/O errors.
- Writes use a temporary file and atomic rename for `fs_write_text`; append has a different operation path and failure surface.
- This is a clear example where `Bool` is not sufficient to represent both a legitimate false result and every infrastructure failure.

### 3.4 KV

- Transaction operations use `unique KvTx` and `Drop` on `KvTxInner` to roll back unfinished transactions.
- The adapter has several mutex `unwrap()` calls, including store and transaction locks. Other nearby paths already map poisoned mutexes into an error string, so handling is inconsistent.
- `kv_commit` and `kv_rollback` return `Bool` although the adapter can also return an execution error.
- `crates/nokyma-kv` uses `Drop` to clear active transaction state and increment rollback count. Tests cover automatic rollback and snapshot persistence.

### 3.5 Queue

- `unique QueueMsg` plus `Drop` implements automatic requeue / DLQ behavior if the message is not acknowledged.
- `queue_ack` and `queue_nack` expose `Bool` while the adapter can return an error for invalid/finalized resources.
- The crate uses mutex `unwrap()` in push/lease/ack paths. Drop's reject path handles a poisoned lock by not requeueing; this is a potential reliability hole because a failed cleanup can lose the leased message.
- Existing tests cover requeue and DLQ on drop; add explicit failure/poisoning semantics only if poisoning is reachable and safely testable.

### 3.6 HTTP

- Client calls return `HttpResult = HttpOk(status, body) | HttpErr(reason)`, a positive precedent for recoverable transport errors.
- Server setup/accept/respond operations still propagate many failures through `Err(String)`.
- `HttpReply` is linear; `Drop` sends HTTP 500 when a worker exits without replying.
- A dedicated regression test, `tests/p14_05_http_worker_contract_isolation.rs`, asserts that a contract failure rolls back PostgreSQL, returns 500, and leaves the server healthy for a subsequent request.
- In the VM, spawned tasks containing an `HttpReply` are treated as HTTP workers: task errors are logged and converted to successful join outcomes after cleanup. Normal spawned tasks propagate errors through `sync`. This is a deliberate special case and should remain narrowly scoped.

### 3.7 TCP, SFTP and Email

- TCP connect/read/write return adapter `Err(String)` for network failures, while public signatures expose `TcpConn`, `Int` and `String`. Mutex locks use `unwrap()`.
- SFTP is currently a capability-confined local filesystem-backed implementation with SHA-256 sidecar integrity checking, not evidence of a general network SFTP protocol client. Its errors include path confinement, I/O, size quota and integrity failures.
- Email is currently an anti-exfiltration spool implementation: validates CRLF, address syntax, allowed recipient domain and filesystem spool. It does not establish that an SMTP delivery has occurred. The public name `email_send` returning `Bool` must not be interpreted as proof of external delivery.
- SFTP and Email errors are returned by their crates and adapter but generally do not appear as typed Nokyma values.

## 4. Panic / unwrap review

The following hotspots were confirmed in the inspected adapter/runtime files:

| Location | Pattern | Preliminary assessment |
|---|---|---|
| `src/stdlib/postgres.rs` | `args.pop().unwrap()`, mutex `lock().unwrap()` | Argument pop follows explicit length checks; mutex poisoning is not a user/domain error. |
| `src/stdlib/kv_tx.rs` | `args.pop().unwrap()`, multiple mutex `lock().unwrap()` | Same distinction; inconsistent with earlier fallible lock handling in this module. |
| `src/stdlib/queue.rs` | argument pop and mutex `unwrap()` | Review lock poisoning and Drop/requeue reliability. |
| `src/stdlib/net_raw.rs` | mutex `lock().unwrap()` | TCP handle synchronization failure can panic the host process. |
| `src/stdlib/http.rs` | `args.pop().unwrap()` | Check follows argument count validation; verify all call paths preserve that precondition. |
| `crates/nokyma-mongodb/src/lib.rs` | fixed-slice `try_into().unwrap()` | Likely parser invariant after length validation; should be proven by malformed-frame tests. |
| `crates/nokyma-kv/src/lib.rs` | mutex `lock().unwrap()` | Internal lock poisoning can panic. |
| `crates/nokyma-queue/src/lib.rs` | mutex `lock().unwrap()` | Internal lock poisoning can panic; Drop path currently handles poison by skipping requeue. |
| `crates/nokyma-http/src/lib.rs` | mutex `lock().unwrap()`; stream `as_mut().unwrap()` | Need verify state invariant and poisoned-lock policy. |
| `src/runtime/bytecode/vm.rs` | iterator `next().unwrap()` in map builtins | Internal stack/arity invariant; verify guarded by arity checks. |
| `src/runtime/vm/concurrency.rs` | queue `pop_front().unwrap()` | Guarded by queue non-empty check under lock; invariant, not external failure. |

No evidence from this static review alone proves that all these sites are reachable from valid user input. Do not blanket-replace every `unwrap()`: document and test invariants; convert genuinely recoverable or externally triggerable failures into explicit outcomes.

## 5. Error and resource propagation

- `call_stdlib` routes adapter `Err(String)` through the VM's error return path.
- `BytecodeVm::execute_function` joins outstanding structured-concurrency tasks and preserves the first error.
- `concurrency::join_all` maps a Rust thread panic to a generic task error string.
- HTTP worker tasks with an owned `HttpReply` are isolated after Perceus cleanup; ordinary spawned tasks propagate errors through `sync`.
- The documented resource contracts are backed by `Drop`: `PgTx` rollback, `KvTx` rollback, `HttpReply` HTTP 500, and `QueueMsg` requeue/DLQ.
- Existing regression coverage includes `tests/p14_05_http_worker_contract_isolation.rs`, `tests/p2_04_fs_json_and_tx.rs`, `tests/p2_05_protocols_http_queue_sftp_email.rs`, `tests/p2_07_postgres_mongo_outbox_cqrs.rs`, and `tests/hito7_concurrency_channels.rs`.
- Live DB E2E tests are conditional on PostgreSQL/MongoDB availability; a skipped local test is not evidence that the live driver path passed.

## 6. Backend boundary

The project philosophy explicitly describes Bytecode VM as the full enterprise I/O runtime and C11 AOT as a narrower compute/runtime surface. Do not make a blanket claim of VM/IR/AOT parity for all 75 I/O primitives. The correct requirement for the next design issue is:
1. same observable contract wherever a backend implements a primitive;
2. explicit unsupported-capability/feature diagnostics where it does not;
3. differential tests for the shared subset.

The `--emit-rust` escape hatch is a separate execution route and should be included in the backend matrix only for primitives it actually supports.

## 7. Risk register

| ID | Severity | Finding | Why it matters | Follow-up |
|---|---|---|---|---|
| E-01 | High | Most I/O primitive signatures do not expose recoverable driver errors as Nokyma ADTs. | Ordinary infrastructure failure can abort a function/task rather than be inspected with `match` / `?`. | #110, #112 |
| E-02 | High | MongoDB auth is implicit via endpoint userinfo or process environment. | Deployment misconfiguration can produce unauthenticated operations; credentials are not explicit in the Nokyma signature. | Petshop config trace; #110/#112 |
| E-03 | High | Queue Drop may fail to requeue if its mutex is poisoned. | Cleanup semantics may not hold under internal synchronization failure. | #111/#113 |
| E-04 | Medium | Mutex poisoning is handled inconsistently across adapters/crates. | Some paths return errors, others panic, others silently skip cleanup. | #100/#102 |
| E-05 | Medium | PostgreSQL pooled retry can replay an operation after transport failure. | Ambiguous commit/write outcome can produce duplicate effects. | #100/#102 |
| E-06 | Medium | Bool/String return values conflate legitimate negative/empty outcomes with error channels. | Callers cannot distinguish not-found/false/empty from some failures. | #110/#112 |
| E-07 | Medium | Error strings are the common internal transport type. | No stable machine-readable category/code/context contract at the language boundary. | #110/#114 |
| E-08 | Medium | AOT supports a narrower I/O surface than VM. | Broad parity assertions would be false and tests may miss unsupported paths. | #111/#113, coordinate Phase 27 |
| E-09 | Low/Medium | Some fixed-frame and iterator unwraps rely on local invariants. | Refactors could invalidate assumptions and turn malformed state into process panic. | #113 |

## 8. Required next steps (not part of this audit's implementation)

1. Complete Petshop's exact environment/configuration trace for MongoDB; test with missing, correct and incorrect credentials plus explicit auth source.
2. Approve error semantics and compatibility strategy in #110 before changing public signatures.
3. Define task-level failure and cleanup semantics in #111.
4. Change only drivers whose contracts are approved, then add conformance tests in #113.
5. Keep Rust implementations as conforming adapters; future native Nokyma drivers must pass the same contract suite.

## 9. Sources inspected

- `src/stdlib/mod.rs` — `fixed_signatures`, `builtin_enums`, `call_stdlib`.
- `src/stdlib/{mongodb,postgres,http,fs,kv_tx,queue,net_raw,protocols}.rs`.
- `crates/nokyma-{mongodb,postgres,http,kv,queue,sftp,email}/src/lib.rs`.
- `src/runtime/bytecode/vm.rs`, `src/runtime/vm/concurrency.rs`.
- `docs/human_ready/philosophy.md`, `docs/ai_ready/memory_rules.md`.
- `tests/p14_05_http_worker_contract_isolation.rs`.
- `tests/p2_04_fs_json_and_tx.rs`.
- `tests/p2_05_protocols_http_queue_sftp_email.rs`.
- `tests/p2_07_postgres_mongo_outbox_cqrs.rs`.

This document records a source audit. It does not claim a fresh test run, runtime reproduction, or full security review.
