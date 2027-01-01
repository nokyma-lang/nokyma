# Contratos de Módulos Nokyma (`.nk`), Documentación `///` y API REST

> Generado automáticamente por `nokymac doc` verificando mediante compilación todos los bloques de ejemplo ```` ```nokyma ````.

## 2. Manifiestos Semánticos y Ejemplos Compilados por Módulo

### `std/a2a.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `ClockCap, KvStore, NetCap, PgCap, RandCap, SignCap`
- **Capacidades instanciadas:** `KvStore`

```nokyma
# Nokyma AI Contract Header: std/a2a.nk
security_profile: CAPABILITY_GATED (required=[ClockCap, KvStore, NetCap, PgCap, RandCap, SignCap], minted=[KvStore])
/// Self-hosted Agent-to-Agent (A2A) authenticated messaging envelope using opaque
/// `SignCap` Ed25519 signing capabilities, audience binding (`aud`), deterministic
/// `ClockCap` expiration (`exp_ms`), trace & conversation correlation (`trace_id`,
/// `in_reply_to`, `seq`, `schema_sha256`), and TTL-pruned replay protection.
/// 
/// Signed agent-to-agent message envelope.
struct AgentEnvelope = { id: String, iss: String, aud: String, iat_ms: Int, exp_ms: Int, trace_id: String, in_reply_to: String, seq: Int, kind: String, schema_sha256: String, payload_json: String, sig_hex: String }
/// Result of verifying an `AgentEnvelope`: returns both the verified envelope and the
/// TTL-pruned replay-guard map (recording `envelope.id`) so callers can reject replays
/// without unbounded memory growth.
struct A2aVerified = { envelope: AgentEnvelope, replay_seen: Map[String, Int] }
/// Closed ADT of first-party caveats for type-safe Macaroon attenuation.
/// Using `Caveat` prevents caveat-kind typos at compile time.
adt Caveat = Host(String) | Method(String) | PathPrefix(String) | Capability(String) | ExpiresAt(Int)
/// Wire representation of a first-party caveat restricting a delegated macaroon token.
/// Supported kinds: `"host"`, `"method"`, `"path_prefix"`, `"exp_ms"`, `"capability"`.
/// Any other kind is rejected fail-closed by `a2a_verify_macaroon`.
struct CapabilityCaveat = { kind: String, value: String }
/// Cross-process attenuated capability token (Macaroon-style length-prefixed HMAC-SHA256 chain).
/// Any holder can call `a2a_attenuate_caveat` (or `a2a_attenuate`) to append narrower caveats
/// without knowing `root_key`; stripping, reordering, or re-labeling any caveat breaks the chain.
struct MacaroonToken = { id: String, location: String, caveats: List[CapabilityCaveat], signature: String }
/// Verified remote A2A agent identity returned by `a2a_discover`.
struct DiscoveredAgent = { name: String, version: String, url: String, contract_sha256: String, pubkey_hex: String, raw_card_json: String }
/// Length-prefixed canonical framing (`<len>:<text>`) that prevents delimiter injection
/// across concatenated fields in cryptographic signing inputs and HMAC chains.
fn a2a_lp(s: String) -> String
fn a2a_canonical_signing_input(id: String, iss: String, aud: String, iat_ms: Int, exp_ms: Int, trace_id: String, in_reply_to: String, seq: Int, kind: String, schema_sha256: String, payload_json: String) -> String
/// Prunes expired message IDs (`exp_ms < now_ms`) from an in-memory replay map so
/// long-running A2A agents keep replay memory bounded.
fn a2a_prune_replay(replay_seen: Map[String, Int], now_ms: Int) -> Map[String, Int]
/// Seals and signs an `AgentEnvelope` using an opaque `SignCap` (private key material is
/// never passed as a raw hex string).
fn a2a_seal(clock: borrow ClockCap, rand: borrow RandCap, signer: borrow SignCap, iss: String, aud: String, ttl_ms: Int, trace_id: String, in_reply_to: String, seq: Int, kind: String, schema_sha256: String, payload_json: String) -> AgentEnvelope
/// Convenience wrapper for `a2a_seal` when `in_reply_to`, `seq`, and explicit
/// `schema_sha256` are not needed (defaults to `""`, `0`, and `sha256(canonical_payload)`).
fn a2a_seal_simple(clock: borrow ClockCap, rand: borrow RandCap, signer: borrow SignCap, iss: String, aud: String, ttl_ms: Int, trace_id: String, kind: String, payload_json: String) -> AgentEnvelope
/// Verifies a raw JSON `AgentEnvelope` against:
/// 1. Schema decoding (`json_decode[AgentEnvelope]`)
/// 2. Audience binding (`env.aud == expected_aud`)
/// 3. Clock expiration (`now_ms <= env.exp_ms` and `env.iat_ms <= now_ms + 30000`)
/// 4. Stateful replay guard with automatic TTL pruning (`env.id` not active in `replay_seen`)
/// 5. Asymmetric Ed25519 signature against `trusted_pubkeys[env.iss]`
fn a2a_verify(clock: borrow ClockCap, raw_json: String, expected_aud: String, trusted_pubkeys: Map[String, String], replay_seen: Map[String, Int]) -> Result[A2aVerified, String]
/// Mints a root capability token bound to `location` and `id` using length-prefixed HMAC framing.
fn a2a_mint_macaroon(root_key: String, id: String, location: String) -> MacaroonToken
/// Attenuates an existing `MacaroonToken` by appending a caveat `(kind, value)` and chaining
/// the HMAC-SHA256 tag with unambiguous length-prefixed framing (`<len>:<kind>|<len>:<value>`).
fn a2a_attenuate(token: MacaroonToken, kind: String, value: String) -> MacaroonToken
/// Type-safe Macaroon attenuation using the closed `Caveat` ADT.
fn a2a_attenuate_caveat(token: MacaroonToken, caveat: Caveat) -> MacaroonToken
/// Verifies a `MacaroonToken` HMAC chain against `root_key` **first** (constant-time),
/// and then enforces every caveat fail-closed against the incoming request context
/// (`req_host`, `req_method`, `req_path`, `req_cap`, `now_ms`). Unknown caveat kinds are rejected.
fn a2a_verify_macaroon(root_key: String, token: MacaroonToken, req_host: String, req_method: String, req_path: String, req_cap: String, now_ms: Int) -> Result[Bool, String]
/// Durable sliding-window replay guard backed by transactional `KvStore`.
/// Rejects replayed `msg_id` within its active TTL window; records fresh IDs atomically.
fn a2a_replay_check_kv(store: borrow KvStore, clock: borrow ClockCap, msg_id: String, ttl_ms: Int) -> Result[Bool, String]
  implicit_drop KvTx:auto_rollback_on_early_exit
/// Initializes the PostgreSQL durable sliding-window replay table.
fn a2a_replay_init_pg(pg: borrow PgCap) -> Result[Int, DriverError]
/// Durable cross-process sliding-window replay guard backed by PostgreSQL.
fn a2a_replay_check_pg(pg: borrow PgCap, clock: borrow ClockCap, msg_id: String, ttl_ms: Int) -> Result[Bool, String]
/// Verifies a signed A2A Agent Card JSON (`/.well-known/agent.json`) against an expected
/// Ed25519 public key (if non-empty) and validates the Ed25519 signature over
/// `nokyma-agent-card-v1|<name>|<version>|<url>|<nokyma_contract_sha256>`.
fn a2a_verify_agent_card(card_json: String, expected_pubkey_hex: String) -> Result[DiscoveredAgent, String]
/// Discovers a remote A2A 1.0 agent by fetching `<base_url>/.well-known/agent-card.json`
/// (with backward-compatible fallback to `/.well-known/agent.json`) over `NetCap`
/// and cryptographically verifying its Ed25519 Agent Card signature.
fn a2a_discover(net: borrow NetCap, base_url: String, expected_pubkey_hex: String) -> Result[DiscoveredAgent, String]
/// Negotiates a fail-closed attenuated `MacaroonToken` scoped to a discovered A2A agent's
/// location, HTTP method, path prefix, and expiration timestamp.
fn a2a_negotiate_macaroon(root_key: String, token_id: String, agent: DiscoveredAgent, method: String, path_prefix: String, exp_ms: Int) -> MacaroonToken
/// Sends an authenticated A2A task (`POST <agent.url>/a2a/tasks/send`) carrying a negotiated
/// `MacaroonToken` in the `Authorization: Bearer` header over `NetCap`.
fn a2a_send_task(net: borrow NetCap, agent: DiscoveredAgent, task_id: String, skill: String, args_json: String, macaroon: MacaroonToken) -> Result[String, String]
```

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
/// Reduces `xs` from left to right starting from `init` using accumulator closure `f`.
fn list_fold(xs: List[A], init: B, f: Fn(B, A) -> B) -> B
/// Returns a new list containing at most the first `n` elements of `xs`.
fn list_take(xs: List[T], n: Int) -> List[T]
/// Returns a new list with the first `n` elements of `xs` omitted.
fn list_drop(xs: List[T], n: Int) -> List[T]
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

### `std/context.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `RandCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: std/context.nk
security_profile: CAPABILITY_GATED (required=[RandCap], minted=[])
struct RequestContext = { trace_id: String, lang: String, method: String, path: String, principal_sub: String, principal_roles: String }
/// Creates a per-request context negotiating the user's preferred language from `Accept-Language`.
fn req_ctx_new(trace_id: String, accept_lang: String, method: String, path: String) -> RequestContext
/// Returns a new RequestContext enriched with a verified principal's subject and roles.
fn req_ctx_with_principal(ctx: RequestContext, sub: String, roles: String) -> RequestContext
/// Emits a structured JSON log line automatically correlated with trace_id, route, and principal.
fn req_log(ctx: RequestContext, level: String, msg: String, extra: Map[String, String]) -> String
/// Generates a W3C Trace Context `traceparent` header (`00-<32hex>-<16hex>-01`) using `RandCap`.
fn w3c_traceparent_new(rand: borrow RandCap) -> String
/// Validates basic W3C `traceparent` structure (`00-<32chars>-<16chars>-<2chars>`, total 55 chars).
fn w3c_traceparent_valid(tp: String) -> Bool
/// Returns a W3C `traceparent` string derived from `ctx.trace_id` (passing through valid headers).
fn req_ctx_traceparent(ctx: RequestContext) -> String
/// Builds a `RequestContext` preserving an incoming W3C `traceparent` (for HTTP or QueueMsg workers).
fn req_ctx_from_traceparent(tp: String, accept_lang: String, method: String, path: String) -> RequestContext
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

### `std/http_middleware.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `ClockCap, HttpReply, RandCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: std/http_middleware.nk
security_profile: CAPABILITY_GATED (required=[ClockCap, HttpReply, RandCap], minted=[])
/// Typed HTTP response value returned by handlers and short-circuiting middlewares.
struct HttpResponse = { status: Int, content_type: String, body: String }
/// Typed HTTP request envelope carrying `RequestContext`, body, bearer token, and headers.
struct HttpRequest = { ctx: RequestContext, body: String, token: String, headers: Map[String, String] }
/// Structured, redacted error payload serialized as canonical JSON by middleware error helpers.
struct MwErrorPayload = { error: String, message: String, trace_id: String }
/// Explicit middleware continuation or deterministic short-circuit response.
adt MwOutcome = MwContinue(HttpRequest) | MwRespond(HttpResponse)
/// Constructs a JSON `HttpResponse` (`application/json; charset=utf-8`).
fn http_resp_json(status: Int, body_json: String) -> HttpResponse
  requires status >= 100 and status <= 599
/// Constructs a plain-text `HttpResponse`.
fn http_resp_text(status: Int, body_text: String) -> HttpResponse
  requires status >= 100 and status <= 599
/// Constructs a structured JSON error `HttpResponse` correlated with `trace_id`.
fn http_resp_error(status: Int, code: String, message: String, trace_id: String) -> HttpResponse
  requires status >= 400 and status <= 599
/// Maps any recoverable `DriverError` to a redacted HTTP error response (zero credential leaks).
fn http_resp_from_driver_error(err: DriverError, trace_id: String) -> HttpResponse
/// Builds a typed `HttpRequest` with negotiated `Accept-Language` and correlation `trace_id`.
fn http_req_new(method: String, path: String, body: String, token: String, accept_lang: String, trace_id: String) -> HttpRequest
/// Ensures every request carries a valid W3C `traceparent` ID using explicit `borrow RandCap`.
fn mw_trace_id(req: HttpRequest, rng: borrow RandCap) -> HttpRequest
/// Verifies an HS256 JWT using explicit `ClockCap` and enforces `required_role` (or any valid JWT when `""`).
/// Short-circuits with `401` / `403` so protected handlers never execute for unauthorized callers.
fn mw_require_jwt_hs256(req: HttpRequest, secret: String, clk: ClockCap, required_role: String) -> MwOutcome
/// Lifts an `HttpRequest` into a composable `MwOutcome` pipeline (`mw_start(req) |> mw_then(...) |> mw_finish(...)`).
fn mw_start(req: HttpRequest) -> MwOutcome
/// Applies the next middleware step only if the pipeline has not short-circuited with `MwRespond`.
fn mw_then(outcome: MwOutcome, step: Fn(HttpRequest) -> MwOutcome) -> MwOutcome
/// Terminates a middleware pipeline by invoking `handler` only when all preceding middlewares continued.
fn mw_finish(outcome: MwOutcome, handler: Fn(HttpRequest) -> HttpResponse) -> HttpResponse
/// Measures request duration via explicit `ClockCap` and records Prometheus counter + latency histogram.
fn mw_with_metrics(req: HttpRequest, route_label: String, clk: ClockCap, handler: Fn(HttpRequest) -> HttpResponse) -> HttpResponse
/// Linear transport boundary: consumes `unique HttpReply` exactly once to emit `HttpResponse`.
fn http_send_response(reply: unique HttpReply, resp: HttpResponse) -> Int
  implicit_drop HttpReply:auto_http_500_if_unanswered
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
/// Decodes RFC 3986 percent-encoding (`%XX` UTF-8) and `+` -> space in URL segments/queries.
fn route_url_decode(raw: String) -> String
/// Parses `key=value&key2=value2` from a request target into `Map[String, String]`.
fn route_parse_query(raw_target: String) -> Map[String, String]
/// Matches a declarative route pattern (e.g. `"/pets/:id/quote"`) against an HTTP target.
fn route_match(pattern: String, raw_target: String) -> Bool
/// Extracts named `:param` segments from `raw_target` according to `pattern`.
fn route_params(pattern: String, raw_target: String) -> Map[String, String]
```

### `std/mcp.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `NetCap, StdioCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: std/mcp.nk
security_profile: CAPABILITY_GATED (required=[NetCap, StdioCap], minted=[])
/// Self-hosted Model Context Protocol (MCP) JSON-RPC 2.0 server dispatcher and HTTP client.
/// Enables any Nokyma service to expose deterministic, capability-bounded tools over HTTP
/// or stdio (`StdioCap`) and call remote MCP servers over `NetCap`.
/// Tool descriptor published by `tools/list`.
struct McpTool = { name: String, description: String, input_schema_json: String }
struct McpIdInt = { id: Int }
struct McpIdStr = { id: String }
struct McpMethodProbe = { method: String }
struct McpCallParams = { name: String, arguments: Option[Map[String, String]] }
struct McpCallRequest = { params: McpCallParams }
/// JSON-RPC 2.0 response builder for successful results.
fn mcp_jsonrpc_ok(id_json: String, result_json: String) -> String
/// JSON-RPC 2.0 response builder for protocol or tool errors.
fn mcp_jsonrpc_error(id_json: String, code: Int, message: String) -> String
/// Formats a tool result payload as MCP `content: [{type: "text", text: ...}]`.
fn mcp_tool_text_result(text: String, is_error: Bool) -> String
fn mcp_extract_id_json(raw: String) -> String
fn mcp_extract_id_safe(raw: String) -> String
fn mcp_render_tools_list(tools: List[McpTool]) -> String
/// Dispatches a single MCP JSON-RPC 2.0 request frame (`initialize`,
/// `notifications/initialized`, `ping`, `tools/list`, `tools/call`).
/// `handler` receives `(tool_name, args_json)` and returns `Result[String, String]`.
fn mcp_dispatch_jsonrpc(server_name: String, server_version: String, tools: List[McpTool], raw_request: String, handler: Fn(String, String) -> Result[String, String]) -> String
/// Runs a line-delimited JSON-RPC 2.0 MCP server loop over `StdioCap` until EOF.
fn mcp_serve_stdio(stdio: borrow StdioCap, server_name: String, server_version: String, tools: List[McpTool], handler: Fn(String, String) -> Result[String, String]) -> Int
/// Calls a remote MCP HTTP server's `tools/list` endpoint using `NetCap`.
fn mcp_client_list_tools(net: borrow NetCap, endpoint_url: String) -> Result[String, DriverError]
/// Calls a tool on a remote MCP HTTP server using `NetCap`.
fn mcp_client_call_tool(net: borrow NetCap, endpoint_url: String, tool_name: String, args_json: String) -> Result[String, DriverError]
```

### `std/observability.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/observability.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Ergonomic Prometheus v3 / OpenTelemetry observability helpers for Nokyma services.
/// Builds low-cardinality label maps and records HTTP counters, latencies, and structured logs.
/// Creates a 1-label map `{k1: v1}`.
fn obs_labels1(k1: String, v1: String) -> Map[String, String]
/// Creates a 2-label map `{k1: v1, k2: v2}`.
fn obs_labels2(k1: String, v1: String, k2: String, v2: String) -> Map[String, String]
/// Creates a 3-label map `{k1: v1, k2: v2, k3: v3}`.
fn obs_labels3(k1: String, v1: String, k2: String, v2: String, k3: String, v3: String) -> Map[String, String]
/// Records an HTTP request in both a labeled counter (`<prefix>_requests_total`) and
/// a latency histogram (`<prefix>_request_duration_seconds`).
fn obs_record_http(prefix: String, method: String, route: String, status: Int, duration_ms: Float) -> Float
/// Records an application error counter labeled by `kind` and `route`.
fn obs_record_error(prefix: String, kind: String, route: String) -> Int
/// Updates a labeled gauge value.
fn obs_set_gauge(name: String, label_key: String, label_val: String, value: Float) -> Float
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
  implicit_drop KvTx:auto_rollback_on_early_exit
/// Resolves an active session subject if present and not expired; returns `""` otherwise.
fn session_get_sub(kv: KvStore, sid: String, clk: ClockCap) -> String
/// Immediately revokes a session by deleting its key transactionally.
fn session_revoke(kv: KvStore, sid: String) -> Unit
  implicit_drop KvTx:auto_rollback_on_early_exit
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

