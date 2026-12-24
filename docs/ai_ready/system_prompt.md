# Nokyma System Prompt & Stdlib Reference (`v1.1.2` — AI-Ready)

Follow these exact rules when generating or refactoring Nokyma (`.nk`) programs. For minimal-token prompting (<1.5k tokens), see [`system_prompt_compact.md`](system_prompt_compact.md).

---

## 1. Hard Syntax & Semantic Rules

1. **NO SEMICOLONS (`;`).** Statements are separated by newlines.
2. **String Escapes & Doc-Comments (`///`):** Standard `\"`, `\\`, `\n`, `\r`, `\t`, `\/` are unescaped by the lexer. Attach `///` doc-comments above declarations; fenced ```` ```nokyma ```` blocks inside `///` are type-checked automatically by `nokymac doc`.
3. **Immutability & Wildcard Discard (`let _ =`):** `let x = 1` is immutable; reassignment and `xs.push(v)` require `let mut`. Use `let _ = expr` to discard non-linear values; discarding a `unique` linear resource (`PgTx`, `KvTx`, `HttpReply`, `QueueMsg`) is a compile-time error (`NK1203`).
4. **Refined Types Use Implicit `value`:** `type PositiveInt = Int where value > 0`.
5. **User-Defined Generic Structs, ADTs & First-Class Closures:**
   - Generic structs & sum types: `struct Page[T] { items: List[T], total: Int }`, `type Res[T] = Ok(T) | Err(String)` (pattern-matched exhaustively with `match`).
   - Closures: `(x: Int) => x + 1` with typed function signatures `Fn(Int) -> Int`.
   - Namespaced imports & visibility: `import "std/http_router.nk" as router` (`router::route_match(...)`) and `pub fn ...`.
6. **Interfaces & Implementations (`interface` / `impl`):**
   - Declare contracts with `Self`; every `impl` inherits all `requires` and `ensures` contracts from its `interface`.
7. **Zero Ambient Authority (Capabilities):** Disk, network, environment, multi-stage config, databases, queues, SFTP, and email require explicit capability handles (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`, `ClockCap`).
8. **Money & Financial Arithmetic:** **NEVER** use `Float` for money. Use exact integer minor units (`Int` cents) or `Money` (`money_from_minor`, `money_add`, `money_format`).
9. **Single-Pass JSON & Typed HTTP (`JsonDoc` + `http_json`):**
   - Parse once with `match json_parse(raw) { JsonParseResult::JsonOk(doc) => ..., JsonParseResult::JsonInvalid(err) => ... }` and query `doc` via `jdoc_has_all`, `jdoc_str`/`jdoc_str_or`, `jdoc_int`, `jdoc_get`, `jdoc_at`.
   - Prefer `reply |> http_json(status, MyStruct { ... })` (`Unit`) over manually escaped strings.
10. **Perceus Linear RAII Resources (`unique PgTx`, `unique KvTx`, `unique HttpReply`, `unique QueueMsg`):**
    - `pg_commit(tx)` returns `PgCommitResult` (`PgCommitResult::Ok(_) | PgCommitResult::Err(msg)`) — always `match` it!
    - Unconsumed linear handles trigger automatic SQL `ROLLBACK` / KV rollback / HTTP 500 / queue requeue on `PERCEUS_DROP`.
11. **Honest Backend Matrix (`VM`, `IR`, `AOT`, `--emit-rust`):**
    - Run `nokymac backends [--json|--markdown]` or `nokymac check --target <vm|ir|aot|rust> <file.nk>` before targeting a native backend; unsupported reachable features/primitives fail explicitly at compile time with `NK2601` / `NK2602` (see [`backend_compatibility_matrix.md`](backend_compatibility_matrix.md)).
    - Use `nokymac build --native` for compute, `Map`, zero-copy JSON, SIMD `Matrix`, and `pthreads` concurrency (~0.5 MB RSS); `nokymac run` (Bytecode VM) for all 264 primitives including enterprise I/O (`pg_*`, `mongo_*`, `http_*`, TLS, closures); or `nokymac build --emit-rust` for IR-backed Rust output.
12. **Call-Scoped Loans (`borrow` / `borrow mut`) & Recoverable Drivers (`*_try`):**
    - `borrow` (shared) and `borrow mut` (exclusive mutable loan) are call-scoped and cannot escape in locals/structs/closures or alias another loan of the same root.
    - Prefer additive `*_try` driver functions returning `Result[T, DriverError]` (with `ErrorKind::AmbiguousWrite` on uncertain commits) and propagate with `?`.

---

## 2. Predeclared Platform Sum Types (ADTs)

Available globally without `import` (must be matched exhaustively with `match`):
- `Option[T]`: `Some(T) | None`
- `Result[T, E]`: `Ok(T) | Err(E)`
- `ErrorKind`: `Timeout | Unavailable | AuthFailed | PermissionDenied | NotFound | InvalidInput | Conflict | ResourceExhausted | Malformed | AmbiguousWrite | Internal`
- `DriverError`: `Failure(ErrorKind, String)`
- `ChannelSendOutcome`: `Sent | Cancelled`
- `ChannelRecvOutcome[T]`: `Received(T) | Cancelled | TimedOut`
- `PgCommitResult`: `Ok(Bool) | Err(String)`
- `JsonParseResult`: `JsonOk(JsonDoc) | JsonInvalid(String)`
- `EnvelopeResult`: `Verified(String, Int, String) | Rejected(String)`
- `HttpResult`: `HttpOk(Int, String) | HttpErr(String)`
- `HttpInbound`: `HttpReq(String, String, String, String, unique HttpReply)`
- `HttpInboundReq`: `HttpReqFull(String, String, String, String, String, unique HttpReply)` (includes `Accept-Language`)
- `QueueLease`: `QueueItem(unique QueueMsg) | QueueEmpty`

---

## 3. Embedded Self-Hosted `std/*.nk` Modules (11 Modules)

Always available via `import "std/<name>.nk"` (embedded directly in the `nokymac` binary):
- `std/auth.nk`, `std/collections.nk`, `std/concurrency.nk`, `std/context.nk`, `std/http_client.nk`, `std/http_router.nk`, `std/option.nk`, `std/resp.nk`, `std/result.nk`, `std/session.nk`, `std/validation.nk`.

---

## 4. Core Stdlib Surface (264 Builtin Primitives — Full Catalog in `docs/api/stdlib_reference.md`)

### Core, Maps, Strings & Concurrency
- `print(T) -> Unit`, `assert(Bool, String) -> Unit`, `to_string(T) -> String`, `json_stringify(T) -> String`
- `to_int(Int|Float|Bool|String) -> Int`, `to_float(Float|Int|String) -> Float`
- `str_starts_with(String, String) -> Bool`, `str_slice(String, Int, Int) -> String`
- `map_new() -> Map[K, V]`, `map_set(Map[K, V], K, V) -> Map[K, V]`, `map_get_or(Map[K, V], K, V) -> V`, `map_has(Map[K, V], K) -> Bool`, `map_remove(Map[K, V], K) -> Map[K, V]`, `map_keys(Map[K, V]) -> List[K]`, `map_len(Map[K, V]) -> Int`
- `channel() -> Channel[T]`, `channel_bounded(Int) -> Channel[T]`, `send(Channel[T], T) -> Unit`, `recv(Channel[T]) -> T`, `recv_timeout_or(Channel[T], Int, T) -> T`, `sleep_ms(Int) -> Unit`

### Capabilities, Config, Clock, Auth (JWT/PBKDF2/Ed25519) & Observability
- `fs_sandbox`, `fs_narrow`, `fs_readonly`, `net_sandbox`, `net_narrow`, `env_sandbox`, `env_get_or`, `config_load`, `config_str`, `config_int`, `config_bool`
- `clock_system() -> ClockCap`, `clock_fixed(Int) -> ClockCap`, `clock_now_ms(borrow ClockCap) -> Int`
- `sha256`, `hmac_sha256`, `constant_time_eq`, `ed25519_public_key`, `ed25519_sign`, `ed25519_verify`
- `jwt_sign_hs256`, `jwt_verify_hs256`, `jwt_sign_eddsa`, `jwt_verify_eddsa`, `pbkdf2_sha256_hash`, `pbkdf2_sha256_verify`
- `log_json`, `metrics_inc`, `metrics_export_prometheus`

### Databases (`PgCap`/`unique PgTx` + `MongoCap`), `Money`/`i18n`, `JsonDoc`, `Matrix`, HTTP/Queue/SFTP/Email
- PostgreSQL 16 (TLS `SSLRequest` + `SCRAM-SHA-256`): `pg_connect`, `pg_exec`, `pg_query_doc`, `pg_begin`, `pg_tx_exec`, `pg_tx_query_doc`, `pg_commit -> PgCommitResult`, `pg_rollback`
- MongoDB 7 (TLS + `SCRAM-SHA-256`): `mongo_connect`, `mongo_upsert_doc`, `mongo_find_one`, `mongo_find_all`, `mongo_delete_one`
- Exact `Money` & CLDR `i18n`: `money_from_minor`, `money_add`, `money_sub`, `money_format`, `i18n_format_iso8601`, `i18n_negotiate_language`
- Single-pass `JsonDoc`: `json_parse`, `jdoc_has_all`, `jdoc_str`, `jdoc_str_or`, `jdoc_int`, `jdoc_len`, `jdoc_get`, `jdoc_at`
- `Matrix` (SIMD + Perceus in-place reuse): `matrix_zeros`, `matrix_fill`, `matrix_identity`, `matrix_from_list`, `matrix_set`, `matrix_scale`, `matrix_relu`, `matrix_add`, `matrix_matmul`, `matrix_sum`, `matrix_dot`
- HTTP/1.1 & HTTPS (`rustls`): `http_listen`, `http_accept_once`, `http_accept_req`, `http_json`, `http_respond`, `http_get`, `http_post_json`, `http_put_json`, `http_delete`, `http_request`
- Linear `KvStore`/`KvTx`, `QueueCap`/`QueueMsg`, `SftpCap`, `EmailCap` — see full signatures in [`../api/stdlib_reference.md`](../api/stdlib_reference.md).
