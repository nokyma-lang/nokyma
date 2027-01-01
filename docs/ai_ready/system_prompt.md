# Nokyma System Prompt & Stdlib Reference (`v0.10.0-beta.4` — AI-Ready)

Follow these exact rules when generating or refactoring Nokyma (`.nk`) programs. For minimal-token prompting (<1.5k tokens), see [`system_prompt_compact.md`](system_prompt_compact.md).

---

## 1. Hard Syntax & Semantic Rules (Edition 2027 / `v0.10.0-beta.4`)

1. **NO SEMICOLONS (`;`).** Statements are separated by newlines. Boolean operators are `and`, `or`, `not` (never `&&`, `||`, `!`). Strings use **double quotes `"..."` only** (never `'...'`). `nokymac check --fix` deterministically rewrites `!`, `'...'`, `&&`/`||`, `;`, `module::X`, and `s.field = v` in 0 LLM turns.
2. **Edition 2027 Ergonomics:**
   - **Canonical `for` loops & compound assignment:** `for i in 0..n { ... }`, `for i in 1..=n { ... }`, `for x in xs { ... }`, `for (k, v) in m { ... }`; `+=`, `-=`, `*=`, `/=`.
   - **Functional Struct Update (`with`):** Structs are immutable value types (never `s.field = val`). Use `s = s with { field: val }` or `xs[i] = xs[i] with { field: val }`.
   - **Typed String Interpolation:** `"{user.name} ({count})"` (never `${...}`; escape literal braces with `{{}}`).
   - **Nominal Newtypes:** `newtype UserId = String` -> construct `UserId("u1")`, unwrap `.value`.
   - **Type-Prefixed UFCS:** `s.trim().to_upper()`, `s.len()`, `xs.reverse()`, `m.set("k", 1)`, `m.get_or("k", 0)`, `m.has("k")`, `m.len()`.
   - **Named & Default Args:** `fn greet(name: String, suffix: String = "!") -> String` -> `greet("Luna", suffix: "?")`.
   - **Unified Post-Colon Modifiers:** `net: borrow NetCap`, `tx: unique PgTx`, `buf: borrow mut Matrix`.
3. **String Escapes & Doc-Comments (`///`):** Standard `\"`, `\\`, `\n`, `\r`, `\t`, `\/` are unescaped by the lexer. Attach `///` doc-comments (and `/// @mcp` / `/// @a2a` annotations) above declarations.
4. **Immutability & Wildcard Discard (`let _ =`):** `let x = 1` is immutable; reassignment and `xs.push(v)` require `let mut`. Pure calls (`map_set`, `str_trim`, etc.) enforce `must_use`. Discarding a `unique` linear resource (`PgTx`, `KvTx`, `HttpReply`, `QueueMsg`) is a compile-time error (`NK1203`).
5. **Refined Types Use Implicit `value`:** `type PositiveInt = Int where value > 0`.
6. **User-Defined Generic Structs, ADTs, Closures & Flat Imports:**
   - Generic structs & sum types: `struct Page[T] { items: List[T], total: Int }`, `type Res[T] = Ok(T) | Err(String)` (matched exhaustively with `match`).
   - Closures: `(x: Int) => x + 1` with typed function signatures `Fn(Int) -> Int`.
   - Flat imports by default: `import "models.nk"` puts `Type` and `fn` directly into scope (never `models::Type` or `models::fn(...)`; use `::` only for ADT variants `Type::Variant(...)`, or explicit `import "std/http_router.nk" as router`).
7. **Interfaces & Implementations (`interface` / `impl`):**
   - Declare contracts with `Self`; every `impl` inherits all `requires` and `ensures` contracts from its `interface`.
8. **Zero Ambient Authority & Recoverable Drivers (`*_try`):** Disk, network, environment, multi-stage config, databases, queues, SFTP, and email require explicit root capabilities (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `PgCap`, `MongoCap`, `ClockCap`, `RandCap`). In service/application code, always prefer the recoverable `*_try` variants (`pg_connect_try`, `pg_exec_try`, `pg_query_doc_try`, `pg_begin_try`, `pg_tx_exec_try`, `pg_commit_try`, `mongo_connect_try`, `mongo_find_one_try`, `mongo_find_all_try`, `mongo_upsert_doc_try`, `fs_read_text_try`, `http_get_try`) returning `Result[T, DriverError]` (`DriverError::Failure(ErrorKind, String)` — redacted, never leaking credentials; never auto-retry `ErrorKind::AmbiguousWrite` without idempotency). See `docs/ai_ready/driver_failure_inventory.json`.
9. **Money & Financial Arithmetic:** **NEVER** use `Float` for money. Use exact integer minor units (`Int` cents) or `Money` (`money_from_minor`, `money_add`, `money_format`).
10. **Single-Pass JSON & Typed HTTP (`JsonDoc`, `json_decode` & `http_json`):**
    - Prefer `json_decode` (generic DTO decoding `Result[T, String]`) or `json_parse(raw)` -> `jdoc_*` queries.
    - Prefer `reply |> http_json(status, MyStruct { ... })` (`Unit`) over manually escaped strings.
11. **Perceus Linear RAII Resources (`unique PgTx`, `unique KvTx`, `unique HttpReply`, `unique QueueMsg`):**
    - `pg_commit(tx)` returns `PgCommitResult` (`PgCommitResult::Ok(_) | PgCommitResult::Err(msg)`) — always `match` it!
    - Unconsumed linear handles trigger automatic SQL `ROLLBACK` / KV rollback / HTTP 500 / queue requeue on `PERCEUS_DROP`.
12. **Consolidated 4-Backend Matrix (`bytecode_vm`, `c_aot`, `rust_emit`, `wasm`):**
    - Run `nokymac backends [--json|--markdown]` or `nokymac check --target <vm|aot|rust|wasm> <file.nk>` before targeting a native/WASM backend; unsupported reachable features/primitives fail explicitly at compile time with `NK2601` / `NK2602` (see [`backend_compatibility_matrix.md`](backend_compatibility_matrix.md)).
    - `bytecode_vm` (`nokymac run`): all 344 primitives including enterprise I/O (`pg_*`, `mongo_*`, `http_*`, TLS).
    - `c_aot` (`nokymac build --native`): native ISO C11 (`-O3`), closures, `Map`, zero-copy JSON, SIMD `Matrix`, `pthreads` (~0.5 MB RSS).
    - `wasm` (`nokymac build --target wasm`): pure deterministic WebAssembly 1.0 MVP with linear memory (`String`, `List`, `struct`) and `__nokyma_steps` fuel metering.
    - `rust_emit` (`nokymac build --emit-rust`): IR-backed readable Rust output.
13. **Agent Tooling Loop (`new`, `inspect`, `impact`, `perms`, `ast`, `patch`, `mcp-serve`):**
    - `nokymac new <mcp-tool|a2a-agent|api-service> <dir>`: scaffold verified projects.
    - `nokymac perms <file.nk> --json [--fail-on-escalation baseline.json]`: static capability manifest & CI escalation gate.
    - `nokymac ast --json <file.nk>` + `nokymac patch <file.nk> --ops <ops.json>`: zero-syntax-error structural edits with atomic rollback (MCP: `nokyma_ast`, `nokyma_patch_ops`, `nokyma_apply_edit`).
    - `nokymac mcp-serve <file.nk> --http 127.0.0.1:8085`: unified MCP `2026-07-28` (`POST /mcp`) + A2A `1.0` (`GET /.well-known/agent-card.json`, `POST /a2a` for `SendMessage`/`GetTask`/`CancelTask`), loopback-only by default (`--allow-public-bind` + `--auth-key` required for external interfaces).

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

## 3. Embedded Self-Hosted `std/*.nk` Modules (15 Modules)

Always available via `import "std/<name>.nk"` (embedded directly in the `nokymac` binary):
- `std/a2a.nk`, `std/auth.nk`, `std/collections.nk`, `std/concurrency.nk`, `std/context.nk`, `std/http_client.nk`, `std/http_router.nk`, `std/mcp.nk`, `std/observability.nk`, `std/option.nk`, `std/resp.nk`, `std/result.nk`, `std/session.nk`, `std/validation.nk`.

---

## 4. Core Stdlib Surface (344 Builtin Primitives — Full Catalog in `docs/api/stdlib_reference.md`)

### Core, Maps, Strings & Concurrency
- `print(T) -> Unit`, `assert(Bool[, String]) -> Unit`, `to_string(T) -> String`, `json_stringify(T) -> String`, `json_decode` (`Result[T, String]`)
- `to_int(Int|Float|Bool|String) -> Int`, `to_float(Float|Int|String) -> Float`
- `str_starts_with(String, String) -> Bool`, `str_slice(String, Int, Int) -> String`, `str_trim`, `str_to_upper`, `str_to_lower`, `str_split`, `str_replace`
- `map_new() -> Map[K, V]`, `map_set(Map[K, V], K, V) -> Map[K, V]`, `map_get_or(Map[K, V], K, V) -> V`, `map_has(Map[K, V], K) -> Bool`, `map_remove(Map[K, V], K) -> Map[K, V]`, `map_keys(Map[K, V]) -> List[K]`, `map_len(Map[K, V]) -> Int`
- `channel() -> Channel[T]`, `channel_bounded(Int) -> Channel[T]`, `send(Channel[T], T) -> Unit`, `recv(Channel[T]) -> T`, `recv_timeout_or(Channel[T], Int, T) -> T`, `sleep_ms(Int) -> Unit`

### Capabilities, Config, Clock, Auth (JWT/PBKDF2/Ed25519) & Observability
- Root capabilities enter **only** as `fn main(...)` parameters granted by host flags (`--allow-fs`, `--allow-net`, `--allow-env`, `--allow-clock`, `--allow-rand`, `--allow-stdio`); attenuate via `fs_narrow`, `fs_readonly`, `net_narrow`, `env_narrow`.
- `env_get_or`, `config_load`, `config_str`, `config_int`, `config_bool`, `clock_fixed(Int) -> ClockCap`, `clock_now_ms(borrow ClockCap) -> Int`
- `sha256`, `hmac_sha256`, `constant_time_eq`, `ed25519_public_key`, `ed25519_sign`, `ed25519_verify`, `sign_cap_create`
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
