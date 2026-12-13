# Recoverable Failure Semantics and Public Result Contracts

**Status:** Design specification for Phase 28; no runtime/API implementation changes in this document.  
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

A failure is recoverable only when the operation returns normally with an error variant and the caller can continue under the language's safety guarantees. An internal Rust `Err` is not automatically a recoverable Nokyma error.

## 3. Result-shaped ADTs

### 3.1 Existing language capability

The v1.1.2 reference already documents generic ADTs, exhaustive `match`, and `?`. Generic ADTs are real language features:

```nokyma
type ApiResult[T, E] = Ok(T) | Err(E)
```

The test suite demonstrates generic ADTs and functions over them. `std/result.nk`, however, currently defines a separate concrete `StdResult = Ok(String) | Err(String)`; it is not the generic standard result type.

Built-in operation-specific ADTs already exist, including `HttpResult`, `JsonParseResult`, and `PgCommitResult`. These are useful precedents: the design does not require every operation to return one universal error object.

### 3.2 Contract

An operation that can fail for reasons its caller is expected to handle MUST declare a result-shaped ADT in its public signature. The success and error payloads must be statically known. An empty success payload may use a unit variant or `Unit`, consistently with the API's established conventions.

Prefer domain-specific ADTs where the set of outcomes is meaningful to the caller. A shared generic `Result[T,E]` may be provided as a convenience, but must not erase useful domain distinctions or force every driver into a single string-based error channel.

`Bool`, empty `String`, empty `List`, or sentinel integers MUST NOT be overloaded to mean both a legitimate negative result and an operation failure. For example, `exists` may return `false` for a missing path, but permission and I/O failures must remain distinguishable.

### 3.3 Error payloads

Error payloads should be structured enough for programmatic decisions. A domain-specific error ADT is preferred. Where a reusable error record is justified, it should contain:
- a stable machine-readable category/code;
- safe, bounded human-readable context;
- optional retryability only where the driver can determine it reliably.

Raw driver strings are diagnostic detail, not a stable public contract. Do not expose credentials, credential-bearing URIs, authorization headers, SQL parameter values, document contents, or other secrets in public errors or default logs. Preserve the underlying cause in internal diagnostics with redaction.

Do not promise that every error is retryable or that a transport failure means the remote operation did not happen. Ambiguous write/commit outcomes must be represented distinctly where callers need to avoid duplicate side effects.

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
| `StdResult` | `Ok(String)` | `Err(String)` | Yes |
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

A future native `.nk` driver must satisfy the same public signatures and observable behavior. The conformance suite (#113) should test the contract, not the implementation language.

## 6. Compatibility and migration

Do not change all existing primitive signatures in one breaking release.

1. Freeze the semantics and error ADT conventions first.
2. Add result-bearing alternatives or versioned signatures for operations whose current return type conflates failure and legitimate values.
3. Keep legacy signatures temporarily with explicit deprecation/migration diagnostics where safe.
4. Migrate standard-library wrappers and examples.
5. Remove legacy forms only in a declared breaking release.

For APIs that already return an operation-specific ADT, preserve the existing public shape unless a demonstrated defect requires a versioned change. In particular, do not replace `HttpResult` or `PgCommitResult` with a universal string error.

## 7. Current implementation gaps found during specification

The source audit and follow-up code inspection show:
- `std/result.nk` is concrete `StdResult = Ok(String) | Err(String)`, despite generic ADTs being supported elsewhere.
- The language reference lists `HttpResult` as compatible with `?`, but its `HttpOk(Int, String)` success shape is not representable by the current single-payload `?` lowering. Under the closed protocol, `HttpResult` remains matchable but is not eligible for `?`.
- `src/semantic/typecheck/expr.rs` currently checks the first error-variant parameter declarations directly. The `?` path does not visibly substitute the operand and enclosing ADT's concrete generic arguments before comparing error payload types. This must be covered by the positive/negative generic tests above before any claim of generic safety.
- `src/ir/lower/mod.rs` lowers `?` into a match and early return. The lowering currently selects the enclosing error variant by naming heuristics and emits the same error payload variable into it. That makes correct static generic validation essential and warrants explicit protocol metadata/variant resolution rather than relying indefinitely on names.
- The lowering emits patterns for `Ok`, `JsonOk`, `Err`, `JsonErr`, and `JsonInvalid` indiscriminately. It MUST instead consume the same resolved protocol mapping as the typechecker and emit only the selected input variants and output error variant.
- Existing `tests/p8_01_ergonomics_map_result_try.rs` covers user-defined concrete `Ok/Err` and JSON propagation; `tests/p11_03_generics_and_closures.rs` covers generic ADTs without `?`. There is no evidence in this audit that the generic `?` mismatch case is currently rejected.

These are audit findings, not claims that a particular invalid program has already been executed successfully. Add a reproducer test before implementing the fix.

## 8. Required conformance tests

Before changing driver APIs, add tests for:
- `?` success path and early error propagation for concrete user ADTs;
- `?` across generic ADTs with matching concrete error payload types;
- compile-time rejection when generic error payload types differ;
- rejection of ADTs missing success/error variants, with duplicate/ambiguous role variants, wrong arity, or incompatible payload shape;
- directional assignability and nested generic payloads;
- exactly-once operand evaluation;
- early return with active `unique` resources (transaction rollback, queue disposition, HTTP reply);
- cleanup when nested `sync` scopes are active;
- identical observable behavior in Bytecode VM and every backend that claims support;
- adapter translation of representative timeout, authentication, permission, not-found, malformed-response and ambiguous-write failures;
- secret redaction in public error values and default diagnostics.

Tests requiring live external services must report skipped/unavailable separately from passed. Unit-level fake-driver tests should cover deterministic failure cases.

## 9. Decisions deliberately deferred

- Exact canonical names and field layout of a standard reusable `Error` record.
- Whether the standard library should expose generic `Result[T,E]` under that exact name or retain operation-specific ADTs only.
- Whether error codes are enums, refined strings, or another closed representation.
- Exact cleanup-failure aggregation semantics and cancellation semantics (owned by #111).
- Full effect/throws-like annotations: do not introduce an implicit throws system; any future effect declaration must be explicit and orthogonal to recoverable result values.

These decisions should be closed through review and tests, not guessed during driver implementation.

## 10. Review checklist

- [ ] Generic `?` substitution is specified and regression-tested.
- [ ] Accepted Result ADTs have an unambiguous protocol.
- [ ] Error payload compatibility is directional and lossless.
- [ ] Public error values are stable and redacted.
- [ ] Early return preserves Perceus and linear-resource guarantees.
- [ ] Driver contracts are independent of Rust.
- [ ] Migration strategy avoids an unannounced breaking change.
- [ ] Conformance tests exist for all backends that claim support.

