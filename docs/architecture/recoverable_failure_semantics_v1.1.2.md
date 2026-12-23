# Recoverable Failure Semantics and Public Result Contracts

**Status:** Normative Phase 28 specification. The generic `Result[T, E]`, `DriverError`, `ErrorKind` and `?` protocol are implemented; migration of individual driver adapters and implementation-independent conformance remain tracked by #112 and #113.  
**Baseline:** Nokyma v1.1.2 source and language reference.  
**Parent evidence:** [Error and Driver Failure Audit](error_driver_failure_audit_v1.1.2.md), issue #109.

## 1. Purpose

Define one language-level contract for failures that an application is expected to inspect and handle. The contract must be independent of Rust, the current Bytecode VM, and the future implementation of native Nokyma drivers.

The language must not acquire exceptions, stack unwinding handlers, or `try/catch/finally`. Recoverable failures are ordinary typed values. Failures that violate runtime invariants or make a task unable to continue remain execution/task failures.

## 2. Normative failure classes

These classes describe observable semantics, not an implementation hierarchy.

| Class | Examples | Required representation |
|---|---|---|
| Domain outcome | not found, duplicate, validation rejected, conflict | Domain-specific ADT variant; do not report expected outcomes as infrastructure failures. |
| Recoverable operation failure | timeout, unavailable service, permission denied, malformed remote response, quota exceeded | A typed error variant returned by the operation's declared result ADT. |
| Capability/policy denial | operation outside granted path/network/recipient scope | Explicit typed denial result when the program can reasonably react; policy violations that indicate an attempted sandbox escape may remain a security/task failure according to the capability contract. |
| Contract violation | failed `requires` / `ensures`, impossible refinement | Non-recoverable execution failure. A caller must not be able to catch a violated language contract as an ordinary I/O error. |
| Internal invariant failure | corrupted VM state, impossible bytecode state, violated linear-resource invariant | Non-recoverable runtime/task failure; preserve diagnostics and do not disguise as an ordinary driver error. |
| Cancellation / task failure | explicit cancellation, worker panic, unhandled task failure | Governed by concurrency semantics (#111). Cancellation must not be conflated with a normal operation error. |

`DriverError::Failure(ErrorKind::Internal, ...)` is still a recoverable driver-operation error when returned as a value. It is not an internal VM/compiler invariant failure; the word `Internal` in this closed driver taxonomy must not blur that boundary.

A failure is recoverable only when the operation returns normally with an error variant and the caller can continue under the language's safety guarantees. An internal Rust `Err` is not automatically a recoverable Nokyma error.

## 3. Result-shaped ADTs

### 3.1 Existing language capability

Nokyma predeclares the canonical generic ADT with shape `Result[T, E] = Ok(T) | Err(E)`. It is available without a user declaration and may be shadowed by a user-defined `Result`; shadowing replaces the predeclared type, including its generic parameters. `std/result.nk` also retains the legacy concrete `StdResult = Ok(String) | Err(String)` for compatibility and provides helpers for both forms.

The platform also predeclares:
- `ErrorKind`: a closed enum of stable driver-failure categories;
- `DriverError = Failure(ErrorKind, String)`: a structured recoverable driver error;
- operation-specific result ADTs such as `HttpResult`, `JsonParseResult`, and `PgCommitResult`.

The recommended public shape for a driver operation is `Result[T, DriverError]`. This is a common convenience, not a universal error channel: APIs should retain domain-specific ADTs when they communicate meaningful outcomes that callers must distinguish.

### 3.2 Contract

An operation that can fail for reasons its caller is expected to handle MUST declare a result-shaped ADT in its public signature. The success and error payloads must be statically known. An empty success payload may use a unit variant or `Unit`, consistently with the API's established conventions.

Prefer domain-specific ADTs where the set of outcomes is meaningful to the caller. A shared generic `Result[T,E]` may be provided as a convenience, but must not erase useful domain distinctions or force every driver into a single string-based error channel.

`Bool`, empty `String`, empty `List`, or sentinel integers MUST NOT be overloaded to mean both a legitimate negative result and an operation failure. For example, `exists` may return `false` for a missing path, but permission and I/O failures must remain distinguishable.

### 3.3 Error payloads

The predeclared platform ADTs have this shape:
- `ErrorKind` is a closed enum with variants `Timeout`, `Unavailable`, `AuthFailed`, `PermissionDenied`, `NotFound`, `InvalidInput`, `Conflict`, `ResourceExhausted`, `Malformed`, `AmbiguousWrite`, and `Internal`.
- `DriverError` is a one-variant ADT: `Failure(ErrorKind, String)`.

These are platform types, not declarations that application code should redeclare.

The stable machine-readable codes are respectively `timeout`, `unavailable`, `auth_failed`, `permission_denied`, `not_found`, `invalid_input`, `conflict`, `resource_exhausted`, `malformed`, `ambiguous_write`, and `internal`. `ErrorKind::Internal` means an expected driver operation failed but did not fit a more specific recoverable category; it does not represent a VM invariant failure, compiler bug, contract violation, or task panic.

The `String` payload in `DriverError::Failure` is diagnostic context, not a stable machine contract. The current Rust adapter helper in `src/stdlib/failure.rs` bounds it to 512 characters, neutralizes control characters, and redacts known URI userinfo, Authorization header values, and common sensitive key/value names (password, passwd, pwd, secret, token, api_key, apikey, access_key, private_key). This is a deterministic defense-in-depth filter, not a universal secret detector: adapters MUST avoid placing credentials, credential-bearing URIs, authorization headers, SQL parameter values, document contents, or other secrets in the detail in the first place.

A domain-specific error ADT is preferred when the caller needs to branch on domain outcomes. Where a reusable driver error is justified, use `Result[T, DriverError]`; preserve the stable `ErrorKind` and treat the detail as safe, bounded human/agent context only. Do not promise that every error is retryable or that a transport failure means the remote operation did not happen. Ambiguous write/commit outcomes must use `AmbiguousWrite` where callers need to avoid duplicate side effects.

## 4. Semantics of `?`

### 4.1 Meaning

For a result-shaped expression `operation()?`, the language evaluates the expression exactly once:
- on the success variant, it extracts and yields the success payload;
- on an error variant, it constructs the enclosing function's declared compatible error variant with the original error payload and returns immediately.

This is syntax sugar for a match plus early return. It is not exception handling and does not intercept runtime failures, contract violations, panics, or task failures.

### 4.2 Static requirements

The typechecker MUST resolve a concrete `TryProtocol` for both the operand ADT and the enclosing function's return ADT. Resolution MUST be deterministic and shared with lowering; the two compiler passes MUST NOT independently infer semantic roles from variant-name heuristics.

A resolved protocol identifies exactly one success variant and exactly one error variant. For the current `?` representation, both variants MUST have exactly one payload. The operand and enclosing return ADTs MUST each consist of exactly those two variants. ADTs with duplicate role candidates, extra unclassified variants, missing roles, or incompatible arity are not eligible for `?`. They remain valid ADTs and may be handled with exhaustive `match`.

The typechecker MUST prove all of the following before lowering:
1. The operand resolves to a supported `TryProtocol`.
2. The enclosing function's declared return type resolves to a supported `TryProtocol`.
3. The operand's success payload, after generic substitution, is the type of the `?` expression.
4. The operand error payload is directionally assignable to the enclosing function's error payload after generic substitution.
5. The selected variants have exactly one payload each; no implicit tuple packing, stringification, or lossy conversion is performed.

The enclosing return ADT may use a different supported protocol from the operand. For example, `JsonParseResult::JsonInvalid(String)` may propagate into a user-defined `ServiceResult::Err(String)`. The lowering MUST match only the operand's resolved success/error variants and MUST construct only the enclosing return type's resolved error variant, preserving the original error payload.

#### 4.2.1 Supported protocols in v1.1.2

| ADT | Success variant | Error variant | Eligible for `?` |
|---|---|---|---|
| User-defined result ADT | `Ok(T)` | `Err(E)` | Yes, only when these are its exact two variants |
| `Result[T, E]` (predeclared) | `Ok(T)` | `Err(E)` | Yes; generic payloads are substituted and checked directionally |
| `StdResult` (legacy) | `Ok(String)` | `Err(String)` | Yes |
| `PgCommitResult` | `Ok(Bool)` | `Err(String)` | Yes |
| `JsonParseResult` | `JsonOk(JsonDoc)` | `JsonInvalid(String)` | Yes |
| `HttpResult` | `HttpOk(Int, String)` | `HttpErr(String)` | No; success currently has two payloads, while `?` extracts one value |

The protocol mapping for built-in ADTs is explicit and keyed by the ADT identity. User-defined ADTs use only the canonical `Ok` / `Err` pair. Names such as `JsonErr` MUST NOT be treated as aliases for an error role on arbitrary user-defined ADTs. A future protocol or multi-payload `?` representation requires an explicit language/API design change and conformance tests.

Error compatibility is directional: an error payload from the operand must be safely representable by the enclosing error payload. The reverse is not required. No implicit cast or lossy conversion is allowed.

### 4.3 Generic substitution

For `ApiResult[T,E]`, compatibility must be checked using the concrete type arguments at the use site, not the generic parameter names in the ADT declaration.

Example that must compile:

```nokyma
type ApiResult[T, E] = Ok(T) | Err(E)

fn parse() -> ApiResult[Int, String] {
    return ApiResult::Ok(42)
}

fn load() -> ApiResult[String, String] {
    let n = parse()?
    return ApiResult::Ok(to_string(n))
}
```

Example that must fail statically (the inner error is `String`, while the outer error requires `Int`):

```nokyma
type ApiResult[T, E] = Ok(T) | Err(E)

fn parse() -> ApiResult[Int, String] {
    return ApiResult::Err("bad input")
}

fn load() -> ApiResult[String, Int] {
    let n = parse()?
    return ApiResult::Ok(to_string(n))
}
```

No hidden cast or runtime construction with an ill-typed payload is permitted.

### 4.4 Control flow and cleanup

Early return through `?` follows ordinary return semantics:
- all live non-linear values are released according to Perceus ownership rules;
- every live `unique` resource is consumed exactly once, and its documented cleanup action runs;
- transaction handles roll back if still active;
- an unacknowledged queue lease follows the queue's specified disposition;
- an unfulfilled `HttpReply` follows the HTTP worker contract;
- nested `sync` scopes join/unwind according to #111's concurrency contract.

Cleanup is not a user-defined `finally` block and must not be used to hide cleanup failures. If cleanup itself fails, the primary error and cleanup failure must be handled according to the resource/concurrency contract; neither may be silently discarded.

## 5. Native driver boundary

A driver implementation may use Rust `Result`, C return codes, or Nokyma code internally. These are implementation details.

The adapter boundary MUST translate expected operation failures into the public Nokyma result ADT declared by the primitive. It MUST NOT:
- leak an untyped `Err(String)` into the VM for a failure the language contract declares recoverable;
- turn a legitimate negative result into a generic error;
- panic on invalid external input or ordinary environmental failure;
- discard the error category or unsafe-log secrets.

A future native `.nk` driver must satisfy the same public signatures and observable behavior.

The current shared Rust adapter support lives in `src/stdlib/failure.rs`: `DriverFailure` classifies and sanitizes a driver failure, and `into_result_value` constructs the public `Result[T, DriverError]` value. This helper is not evidence that every driver has already been migrated to it. Wiring PostgreSQL, MongoDB, filesystem, HTTP, TCP, KV, Queue, SFTP/Email and other adapters to their declared recoverable result contracts is the implementation scope of #112. The implementation-independent fake/live conformance harness is #113.

A future native `.nk` driver must construct the same public ADTs and obey the same redaction and outcome rules. The conformance suite (#113) must test the contract, not the implementation language.

## 6. Compatibility and migration

Do not change all existing primitive signatures in one breaking release.

1. Freeze the semantics and error ADT conventions first.
2. Add result-bearing alternatives or versioned signatures for operations whose current return type conflates failure and legitimate values.
3. Keep legacy signatures temporarily with explicit deprecation/migration diagnostics where safe.
4. Migrate standard-library wrappers and examples.
5. Remove legacy forms only in a declared breaking release.

For APIs that already return an operation-specific ADT, preserve the existing public shape unless a demonstrated defect requires a versioned change. In particular, do not replace `HttpResult` or `PgCommitResult` with a universal string error.

## 7. Implementation status after PRs #116 and #118

The original generic-`?` audit findings in this section were resolved by PR #116:
- A shared deterministic `TryProtocol` resolver is used by typechecking and lowering; they no longer infer success/error roles independently through variant-name heuristics.
- The typechecker substitutes concrete generic arguments before checking directional error-payload compatibility.
- Lowering consumes only the resolved input success/error variants and the resolved enclosing error variant.
- `HttpResult` remains matchable but is rejected by `?` because `HttpOk(Int, String)` has two payloads.
- Regression coverage includes generic success/error propagation, incompatible generic payload rejection, ambiguous/malformed protocols, alias return types, chained propagation, exactly-once operand evaluation, and Perceus cleanup for KV, PostgreSQL and Queue resources, including a `sync` boundary.

PR #118 then added the predeclared generic `Result[T, E]`, `ErrorKind`, and `DriverError` platform ADTs and Rust-emitter support, preserving user shadowing. `std/result.nk` keeps the legacy concrete `StdResult` and exposes generic helpers. The `p28_02_result_and_driver_error` suite verifies the built-in result, `DriverError` propagation through `?`, conversion into a user-defined result ADT, rejection of implicit `DriverError`-to-`String` conversion, exhaustive/closed `ErrorKind`, shadowing, legacy compatibility, and the declared runtime value shape.

The remaining boundary is deliberate: `src/stdlib/failure.rs` provides adapter translation and redaction helpers, but individual driver primitives are not all wired to return `Result[T, DriverError]` yet. That migration belongs to #112. Reusable implementation-independent driver conformance belongs to #113. For generic `Result` and `?`, the `p28_01` and `p28_02` regressions establish Tree VM / Bytecode VM behavior. `p28_02` also checks channel-outcome ADT availability in the Rust and C emitters; that is not evidence of AOT `?` parity. No AOT `?` parity is claimed until a differential regression exists.

## 8. Conformance coverage and remaining tests

The compiler/result-contract regressions already present are:
- `p28_01_generic_try_contract.rs`: generic `?` success/error paths, concrete payload substitution, directional compatibility rejection, ambiguous/malformed protocol rejection, aliases, chained propagation, exactly-once evaluation, and cleanup of live KV/PgTx/Queue resources including a `sync` boundary.
- `p28_02_result_and_driver_error.rs`: built-in generic `Result[T, E]`, `Result[T, DriverError]` propagation, propagation into a user result ADT, rejection of implicit structured-error stringification, exhaustive and closed `ErrorKind`, user shadowing, legacy `StdResult`, and runtime ADT shape/redaction.
- `p16_05_emit_rust.rs`: generated Rust declarations for predeclared result/error ADTs and user-shadowing behavior.
- `p14_05`: HTTP contract-violation isolation, fallback 500, PostgreSQL rollback and service continuity. `p14_07`: ordinary runtime-trap isolation, fallback 500 and service continuity. `p2_05` covers early-return fallback.

The remaining adapter/conformance work is tracked separately:
- #112 must map representative timeout, authentication, permission, not-found, malformed-response, resource-exhaustion and ambiguous-write failures from each affected driver into the public declared result ADT, without changing legitimate domain outcomes into errors.
- #113 must run the same contract tests against adapters independently of whether they are implemented in Rust or future Nokyma code; use deterministic fake-driver tests for failure classes and controlled live-service tests for integration.
- Tests must verify the returned Nokyma value, stable category, redaction, and final resource/transaction/queue state. Live-service tests must report skipped/unavailable separately from passed.
- AOT or any additional backend must not be described as conformant for a feature until the corresponding differential tests exist.

## 9. Decisions deliberately deferred

- Effect/throws-like annotations: do not introduce an implicit throws system. Any future effect declaration must be explicit and orthogonal to recoverable result values.
- Additional error categories or changes to stable `ErrorKind` codes require an explicit compatibility decision and tests; do not silently repurpose an existing code.
- Whether some operation-specific ADTs should later migrate to `Result[T, DriverError]` is decided per operation under #112, preserving domain distinctions and compatibility.

The canonical generic `Result[T, E]`, the `DriverError::Failure(ErrorKind, String)` shape, the closed stable `ErrorKind` categories, and the interaction of `?` with generic payloads are no longer deferred: they are the Phase 28 v1.1.2 contract.

## 10. Review checklist

- [x] Generic `?` substitution is specified and regression-tested.
- [x] Accepted Result ADTs have an unambiguous protocol.
- [x] Error payload compatibility is directional and lossless.
- [x] Public driver error categories are stable; current adapter helper redacts and bounds diagnostic detail.
- [x] Early return preserves Perceus and linear-resource guarantees for the tested KV, PostgreSQL and Queue resources and nested `sync` scope.
- [x] Migration strategy avoids an unannounced breaking change.
- [x] Every driver adapter is wired to its declared public recoverable result contract (#112).
- [ ] Implementation-independent driver conformance tests cover all supported adapters/backends (#113).

## 11. Implemented Additive `*_try` Driver Contracts (#112)

To preserve backwards compatibility with existing v1.x programs while enabling explicit recoverable error handling with `?`, all external driver adapters expose additive `*_try` primitives returning `Result[T, DriverError]`, with `ErrorKind` preserved across `nokyma-driver-error` and redacted/bounded details via `src/stdlib/failure.rs`:

| Subsystem | New `*_try` Primitives | Notable Contract Guarantees |
| --- | --- | --- |
| **PostgreSQL** | `pg_connect_try`, `pg_exec_try`, `pg_query_json_try`, `pg_query_doc_try`, `pg_begin_try`, `pg_tx_exec_try`, `pg_tx_query_json_try`, `pg_tx_query_doc_try`, `pg_commit_try`, `pg_rollback_try` | `pg_tx_*_try` take `borrow mut PgTx` so `?` does not drop/lose the handle before Perceus runs automatic `ROLLBACK`. `pg_commit_try` preserves `ErrorKind::AmbiguousWrite` when `ReadyForQuery` is missing or transport drops post-send. |
| **MongoDB** | `mongo_connect_try`, `mongo_upsert_doc_try`, `mongo_find_one_try`, `mongo_find_all_try`, `mongo_delete_one_try` | `mongo_find_one_try` returns `Result[Option[String], DriverError]` (`Ok(Option::None)` on missing document). `nokyma-mongodb` classifies IO, auth, timeout, malformed OP_MSG/BSON, and invalid input into `DriverError`. |
| **Filesystem** | `fs_write_text_try`, `fs_append_text_try`, `fs_read_text_try`, `fs_exists_try`, `fs_delete_try`, `fs_list_dir_try` | Confinement and read-only violations return `PermissionDenied`; missing paths return `NotFound`; quota violations return `ResourceExhausted`. |
| **HTTP** | `http_get_try`, `http_post_json_try`, `http_listen_try`, `http_accept_req_try`, `http_respond_try` | Existing `HttpResult` client APIs remain preserved; `*_try` variants participate directly in `Result[T, DriverError]` `?` chains. |
| **TCP** | `tcp_connect_try`, `tcp_write_try`, `tcp_read_try` | Poisoned mutexes return `ErrorKind::Internal` instead of panicking. |
| **KV** | `kv_begin_try`, `kv_commit_try`, `kv_rollback_try`, `kv_save_snapshot_try`, `kv_load_snapshot_try` | Active-transaction conflicts return `Conflict`; poisoned mutexes return `Internal`. |
| **Queue** | `queue_open_try`, `queue_push_try`, `queue_lease_try`, `queue_ack_try`, `queue_nack_try` | `queue_lease_try` returns `Result[Option[unique QueueMsg], DriverError]` (`Ok(Option::None)` on empty queue). |
| **SFTP / Email** | `sftp_connect_try`, `sftp_put_try`, `sftp_get_try`, `sftp_list_try`, `email_sandbox_try`, `email_send_try` | Allowlist/domain violations return `PermissionDenied`; IO/transport failures preserve `ErrorKind`. |

**Migration guidance:** Prefer `*_try` variants for all new code and agent-generated code. Legacy `String`-aborting signatures remain available during the v1.x cycle and are scheduled for deprecation once downstream examples migrate.
