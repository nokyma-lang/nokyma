# Contratos de Módulos Nokyma (`.nk`), Documentación `///` y API REST

> Generado automáticamente por `nokymac doc` verificando mediante compilación todos los bloques de ejemplo ```` ```nokyma ````.

## 2. Manifiestos Semánticos y Ejemplos Compilados por Módulo

### `std/auth.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `ClockCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: std/auth.nk
security_profile: CAPABILITY_GATED (required=[ClockCap], minted=[])
struct AuthPrincipal = { sub: String, roles: String, scopes: String }
/// Extracts the raw JWT from an `Authorization: Bearer <token>` header.
fn auth_extract_bearer(header: String) -> String
/// Verifies an HS256 JWT against `ClockCap` and returns a `?`-compatible `Result[AuthPrincipal, String]`.
fn auth_verify_hs256(secret: String, token: String, clk: ClockCap) -> Result[AuthPrincipal, String]
/// Verifies an asymmetric Ed25519 (EdDSA) JWT against `ClockCap` and returns a `?`-compatible `Result[AuthPrincipal, String]`.
fn auth_verify_eddsa(pub_hex: String, token: String, clk: ClockCap) -> Result[AuthPrincipal, String]
/// Checks whether `principal` holds `role` in its comma-separated roles claim.
fn auth_has_role(p: AuthPrincipal, role: String) -> Bool
/// Checks whether `principal` holds `scope` in its comma-separated scopes claim.
fn auth_has_scope(p: AuthPrincipal, scope: String) -> Bool
fn _auth_subject_via_try(secret: String, token: String, clk: ClockCap) -> Result[String, String]
```

### `std/collections.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/collections.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Generic paginated response container for APIs and queries.
struct Page = { items: List[T], total: Int, page: Int, page_size: Int }
/// Sums all integers in a list deterministically.
fn list_sum(xs: List[Int]) -> Int
/// Returns true if `target` is present in `xs`.
fn list_contains_str(xs: List[String], target: String) -> Bool
/// Merges two string maps, with keys from `override_map` taking precedence.
fn map_merge_str(base: Map[String, String], override_map: Map[String, String]) -> Map[String, String]
/// Returns the first element of `xs` or `fallback` when the list is empty.
fn first_or(xs: List[T], fallback: T) -> T
/// Applies closure `f` to every element of `xs` and returns a new list.
fn list_map(xs: List[A], f: Fn(A) -> B) -> List[B]
/// Keeps only elements of `xs` for which predicate closure `pred` returns true.
fn list_filter(xs: List[T], pred: Fn(T) -> Bool) -> List[T]
/// Returns true if integer `target` is present in `xs`.
fn list_contains_int(xs: List[Int], target: Int) -> Bool
/// Returns true if `pred` holds for at least one element of `xs`.
fn list_any(xs: List[T], pred: Fn(T) -> Bool) -> Bool
/// Returns true if `pred` holds for every element of `xs`.
fn list_all(xs: List[T], pred: Fn(T) -> Bool) -> Bool
/// Returns the first element of `xs` satisfying `pred`, or `Option::None`.
fn list_find(xs: List[T], pred: Fn(T) -> Bool) -> Option[T]
```

### `std/concurrency.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/concurrency.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Worker task that pulls integer jobs from `jobs`, computes `x * x`, and sends results to `results`.
/// Stops cleanly when it receives sentinel `-1`.
task square_worker(jobs: Channel[Int], results: Channel[Int]) -> Unit
/// Feeder task that pushes `inputs` into bounded `jobs` (exercising backpressure) followed by `worker_count` sentinels.
task square_feeder(inputs: List[Int], worker_count: Int, jobs: Channel[Int]) -> Unit
/// Runs a bounded Share-Nothing fan-out/fan-in worker pool across `worker_count` OS threads,
/// returning the deterministic sum of squares of `inputs`.
fn parallel_sum_of_squares(inputs: List[Int], worker_count: Int, queue_cap: Int) -> Int
  requires worker_count > 0
  requires queue_cap > 0
```

### `std/context.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/context.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
struct RequestContext = { trace_id: String, lang: String, method: String, path: String, principal_sub: String, principal_roles: String }
/// Creates a per-request context negotiating the user's preferred language from `Accept-Language`.
fn req_ctx_new(trace_id: String, accept_lang: String, method: String, path: String) -> RequestContext
/// Returns a new RequestContext enriched with a verified principal's subject and roles.
fn req_ctx_with_principal(ctx: RequestContext, sub: String, roles: String) -> RequestContext
/// Emits a structured JSON log line automatically correlated with trace_id, route, and principal.
fn req_log(ctx: RequestContext, level: String, msg: String, extra: Map[String, String]) -> String
```

### `std/http_client.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `NetCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: std/http_client.nk
security_profile: CAPABILITY_GATED (required=[NetCap], minted=[])
struct NativeHttpResponse = { status: Int, body: String }
/// Parses a raw HTTP/1.1 wire response into status code and body.
fn parse_http_response(raw: String) -> NativeHttpResponse
/// Executes a real HTTP/1.1 GET request over raw TCP confined by NetCap.
fn http_native_get(net: NetCap, host_port: String, path: String) -> NativeHttpResponse
```

### `std/http_router.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/http_router.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Declarative HTTP path router, `:param` extractor, and RFC query string parser.
/// Eliminates hand-rolled character-offset slicing across Nokyma HTTP services.
fn route_replace_all(raw: String, needle: String, rep: String) -> String
/// Returns only the path component of a request target (strips `?query` if present).
fn route_path_only(raw_target: String) -> String
/// Returns the raw query string after `?` (or `""` if none is present).
fn route_query_string(raw_target: String) -> String
/// Decodes common URL query escapes (`+` -> space, `%20`, `%2F`, `%3A`, `%40`).
fn route_url_decode(raw: String) -> String
/// Parses `key=value&key2=value2` from a request target into `Map[String, String]`.
fn route_parse_query(raw_target: String) -> Map[String, String]
/// Matches a declarative route pattern (e.g. `"/pets/:id/quote"`) against an HTTP target.
fn route_match(pattern: String, raw_target: String) -> Bool
/// Extracts named `:param` segments from `raw_target` according to `pattern`.
fn route_params(pattern: String, raw_target: String) -> Map[String, String]
```

### `std/option.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/option.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Returns true if the option holds a value (`Option::Some`).
fn option_is_some(opt: Option[T]) -> Bool
/// Returns true if the option is empty (`Option::None`).
fn option_is_none(opt: Option[T]) -> Bool
/// Unwraps `Option::Some(v)` or returns `fallback` on `Option::None`.
fn option_unwrap_or(opt: Option[T], fallback: T) -> T
/// Transforms the contained value of `Option::Some(v)` with `f`, preserving `Option::None`.
fn option_map(opt: Option[A], f: Fn(A) -> B) -> Option[B]
/// Converts `Option[T]` into `Result[T, E]`, mapping `Option::None` to `Result::Err(err)`.
fn option_ok_or(opt: Option[T], err: E) -> Result[T, E]
/// Chains an `Option`-returning function over `Option::Some(v)`, propagating `Option::None`.
fn option_and_then(opt: Option[A], f: Fn(A) -> Option[B]) -> Option[B]
fn _opt_add_pair(a: Option[Int], b: Option[Int]) -> Option[Int]
```

### `std/resp.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `NetCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: std/resp.nk
security_profile: CAPABILITY_GATED (required=[NetCap], minted=[])
/// Encodes a single RESP2 bulk string frame (`$len\r\nval\r\n`).
fn resp_bulk(s: String) -> String
/// Parses a RESP2 simple string (`+PONG\r\n`) or bulk string (`$len\r\nval\r\n`).
fn resp_parse_reply(raw: String) -> String
/// Sends a native RESP2 `PING` command over a NetCap-confined TCP socket.
fn resp_ping(net: NetCap, addr: String) -> String
/// Sends a native RESP2 `GET <key>` command over a NetCap-confined TCP socket.
fn resp_get(net: NetCap, addr: String, key: String) -> String
```

### `std/result.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/result.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// DEPRECATED (v1.0 legacy concrete result). Prefer the predeclared generic
/// `Result[T, E] = Ok(T) | Err(E)` and, for driver failures, `Result[T, DriverError]`.
adt StdResult = Ok(String) | Err(String)
/// Stable machine-readable code for an `ErrorKind` (identical to the runtime's codes).
fn error_kind_code(kind: ErrorKind) -> String
/// Category of a driver failure.
fn driver_error_kind(err: DriverError) -> ErrorKind
/// Redacted, bounded diagnostic detail of a driver failure (not a stable contract).
fn driver_error_detail(err: DriverError) -> String
/// Human/agent readable one-line description: "<code>: <detail>".
fn driver_error_describe(err: DriverError) -> String
/// Adds a context prefix to a `DriverError` detail while preserving its `ErrorKind`.
fn driver_error_with_context(err: DriverError, ctx: String) -> DriverError
/// DEPRECATED: use `result_succeeded` on `Result[T, E]`.
fn result_is_ok(r: StdResult) -> Bool
/// DEPRECATED: use `result_value_or` on `Result[T, E]`.
fn result_unwrap_or(r: StdResult, fallback: String) -> String
/// DEPRECATED: use `result_driver_context` on `Result[T, DriverError]`.
fn result_with_context(r: StdResult, ctx: String) -> StdResult
/// Unwraps `Result::Ok(v)` or returns `fallback` on `Result::Err`.
fn result_value_or(r: Result[T, E], fallback: T) -> T
/// Returns true if a generic `Result` holds its success variant (`Result::Ok`).
fn result_succeeded(r: Result[T, E]) -> Bool
/// Returns true if a generic `Result` holds its error variant (`Result::Err`).
fn result_is_err(r: Result[T, E]) -> Bool
/// Transforms `Result::Ok(v)` using `f`, preserving `Result::Err(e)`.
fn result_map(r: Result[T, E], f: Fn(T) -> U) -> Result[U, E]
/// Transforms `Result::Err(e)` using `f`, preserving `Result::Ok(v)`.
fn result_map_err(r: Result[T, E], f: Fn(E) -> F) -> Result[T, F]
/// Chains a `Result`-returning function over `Result::Ok(v)`, propagating `Result::Err(e)`.
fn result_and_then(r: Result[T, E], f: Fn(T) -> Result[U, E]) -> Result[U, E]
/// Converts `Result[T, E]` into `Option[T]`, discarding any `Result::Err`.
fn result_ok(r: Result[T, E]) -> Option[T]
/// Enriches a `Result[T, DriverError]` error with a context prefix while preserving `ErrorKind`.
fn result_driver_context(r: Result[T, DriverError], ctx: String) -> Result[T, DriverError]
```

### `std/session.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `ClockCap, KvStore`
- **Capacidades instanciadas:** `KvStore`

```nokyma
# Nokyma AI Contract Header: std/session.nk
security_profile: CAPABILITY_GATED (required=[ClockCap, KvStore], minted=[KvStore])
/// Stores a revocable session entry (`exp_ms|sub`) transactionally inside `kv`.
fn session_put(kv: KvStore, sid: String, sub: String, ttl_ms: Int, clk: ClockCap) -> Unit
/// Resolves an active session subject if present and not expired; returns `""` otherwise.
fn session_get_sub(kv: KvStore, sid: String, clk: ClockCap) -> String
/// Immediately revokes a session by deleting its key transactionally.
fn session_revoke(kv: KvStore, sid: String) -> Unit
```

### `std/validation.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/validation.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Checks that a string field is non-empty after trimming.
fn val_required(acc: List[String], field: String, value: String) -> List[String]
/// Checks that a string field is a valid email address.
fn val_email(acc: List[String], field: String, value: String) -> List[String]
/// Checks that a string field is a canonical UUID.
fn val_uuid(acc: List[String], field: String, value: String) -> List[String]
/// Checks that an integer field is >= `min_val`.
fn val_min_int(acc: List[String], field: String, value: Int, min_val: Int) -> List[String]
/// Checks that a string field's length is within `[min_len, max_len]`.
fn val_len_between(acc: List[String], field: String, value: String, min_len: Int, max_len: Int) -> List[String]
```

