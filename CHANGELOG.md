# Changelog

All notable changes to Nokyma (`nokymac`) are documented in this file.
This project follows [Semantic Versioning 2.0.0](https://semver.org/) and the [Compatibility & Stability Policy](docs/human_ready/compatibility_policy.md).

## [1.3.0] - 2026-12-27

### Added
- **Ed25519-Signed Inter-Agent Contracts & CI Diff (`#175`)**:
  - `nokymac contract emit|verify|diff` generating `nokyma.contract.json` with canonical AST SHA-256, JSON Schema 2020-12, OpenAPI 3.1.0, and optional Ed25519 signatures, plus CI breaking-change detection.
- **Zero-Boilerplate Auto-MCP & A2A Agent Card (`#176`)**:
  - `nokymac agent-card`, `nokymac mcp-codegen`, and `nokymac mcp-serve` discovering `/// @mcp` / `/// @a2a` annotated functions without manual JSON Schema strings.
- **Macaroon Capability Attenuation, Persistent Anti-Replay & Key Rotation (`#177`)**:
  - `a2a_mint_macaroon`, `a2a_attenuate`, `a2a_verify_macaroon` (HMAC-SHA256 caveat chains for `host`, `method`, `path_prefix`, `exp_ms`, `capability`), plus `a2a_replay_check_kv`, `a2a_replay_init_pg`, and `a2a_replay_check_pg` in `std/a2a.nk`.
  - Key rotation & revocation (`trusted_keys`, `revoked_kids`) in `nokyma.policy.json`.
- **Durable Distributed `QueueCap` & W3C `traceparent` (`#178`)**:
  - `queue_open_durable` (atomic disk snapshot), `queue_open_pg` (PostgreSQL `FOR UPDATE SKIP LOCKED` + `NOTIFY` + `nokyma_queue_dlq`), `queue_push_idempotent`, `queue_msg_traceparent`, and `queue_msg_idempotency_key`.
  - W3C Trace Context helpers in `std/context.nk` (`w3c_traceparent_new`, `w3c_traceparent_valid`, `req_ctx_traceparent`, `req_ctx_from_traceparent`).
- **Unified Fast `BytecodeVm`, Full-Stack Gate E SLOs & Generic Trait Constraints (`#179`–`#181`)**:
  - Peephole superinstructions (`IncLocal`, `JumpIfLocalGeInt`, `JumpIfLocalGeLocal`) and amortized cancellation polling; `nokymac run --ir` unified into `BytecodeVm`.
  - Concurrent full-stack HTTP + `json_decode[T]` + transactional storage Gate E benchmark (`benchmarks/fullstack_http_pg/server.nk`) enforced in CI.
  - Generic trait bounds (`Eq`, `Ord`, `Hash`, user interfaces) on generic functions (`fn min_of[T: Ord]`, `fn fingerprint[T: Eq + Hash]`) and deterministic 64-bit FNV-1a `hash(x)`.
- **Hardened OS Sandbox, Deterministic WASM Target & Continuous Fuzzing (`#182`–`#183`)**:
  - `nokymac run --sandbox` (Linux `setrlimit`, `PR_SET_NO_NEW_PRIVS`, `seccomp-BPF` on `x86_64`/`aarch64`, Landlock LSM).
  - `nokymac build --target wasm` emitting standalone WebAssembly 1.0 binaries with zero ambient capabilities and deterministic `__nokyma_steps` fuel metering.
  - Continuous parser/typechecker & 3-backend differential fuzzing (`.github/workflows/fuzz.yml`), external security audit dossier (`docs/security_audit_v1_5.md`), and usage guide (`docs/guides/mcp_a2a_contracts_guide.md`).

## [1.2.0] - 2026-12-27

### Added
- **Typed JSON Decoding (`json_decode[T]`) & Canonical Encoding (`json_encode`)**:
  - Speculative call-site type arguments (`json_decode[T](raw) -> Result[T, DecodeError]`) validating structs, `Option[U]` (missing/`null` -> `Option::None`), `List[U]`, `Map[String, U]`, ADTs, and **non-aborting `where` refinement predicates** (`DecodeError { path, expected, found, message }`).
  - Compile-time rejection (`NK1001`) of non-data types (capabilities, linear handles, channels, closures).
- **Zero-Training LLM Core Stdlib**:
  - Non-panicking parsers: `parse_int`, `parse_float`, `parse_bool`.
  - Polymorphic numeric & scalar math: `abs`, `min`, `max`, `clamp`, `pow`, `int_pow`, `sqrt`, `floor`, `ceil`, `round`, `float_is_nan`, `float_is_finite`.
  - Complete string/character/URL/regex toolkit: `str_replace`, `str_replace_first`, `str_join`, `str_to_upper`, `str_to_lower`, `str_trim_start`, `str_trim_end`, `str_ends_with`, `str_last_index_of`, `str_repeat`, `str_pad_start`, `str_pad_end`, `str_lines`, `str_chars`, `str_char_at`, `str_is_digits`, `char_code`, `char_from_code`, `url_encode`, `url_decode`, and ReDoS-immune linear Thompson NFA `regex_match` / `regex_find`.
  - Polymorphic collections: `list_get`, `list_slice`, `list_concat`, `list_reverse`, `list_contains`, `list_index_of`, `list_sort`, `list_dedup`, `list_range`, `map_get_opt`, `map_values`, plus `list_fold`, `list_take`, `list_drop` in `std/collections.nk`.
  - Capability-gated randomness & stdio: `RandCap` (`rand_system`, `rand_seeded`, `random_int`, `random_hex`, `uuid_v4`) and `StdioCap` (`stdio_cap`, `stdio_read_line_opt`).
  - Encodings & safe media handling: `hex_encode`, `hex_decode_try`, `base64_encode`, `base64_decode_try`, `base64_decoded_len`, `base64_sha256`, `base64_image_mime` (raster magic-byte sniffing: JPEG/PNG/WebP only), `fs_write_base64_try`, `fs_read_base64_try`.
- **Self-Hosted Agent & Observability Modules**:
  - `std/mcp.nk`: JSON-RPC 2.0 MCP server dispatcher (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`) over HTTP or `StdioCap`, plus `NetCap` HTTP MCP client.
  - `std/a2a.nk`: Asymmetric per-agent Ed25519 `AgentEnvelope` (`a2a_seal`, `a2a_verify`) with audience binding (`aud`), `ClockCap` expiration (`exp_ms`), `trace_id`, and stateful replay protection.
  - `std/observability.nk`: Ergonomic Prometheus v3 HTTP/error/gauge helpers.
- **Prometheus v3 Observability & Binary HTTP**:
  - Canonical `# TYPE <family>` grouping, `metric_inc_labeled`, `metric_gauge_set`, `metric_gauge_set_labeled`, and `metric_histogram_observe` (`_bucket`, `_sum`, `_count`).
  - CRLF-safe `http_respond_typed`, `http_respond_typed_try`, `http_respond_file_try` (`X-Content-Type-Options: nosniff`, `Cache-Control`), `Authorization: Bearer <jwt>` fallback, and `http_put_json_try` / `http_delete_try` / `http_request_try`.
- **AI-First Diagnostics & Introspection**:
  - `NK1211` dedicated diagnostic across all 8 languages for exclusive mutable borrow / move aliasing conflicts.
  - Cross-language `MachineApplicable` synonym fix-its in `NK1003` (`sort` -> `list_sort`, `join` -> `str_join`, `upper` -> `str_to_upper`, etc.).
  - `implicit_drops` summary in `nokymac inspect` (emitted only when linear handles are present).
  - [Compatibility & Stability Policy](docs/human_ready/compatibility_policy.md) (`en` & `es`).

### Fixed
- Eliminated Spanish prose leaks in non-Spanish (`--lang en`..`zh`) diagnostics (`NK1401`, `NK1203`, `NK1206`, `NK1207`, `NK1208`).
- Implemented real `nk_err_context` in `--emit-rust` backend (replacing no-op) and added pure v1.2 stdlib helpers to `rust_emit.rs`.
- Fixed standalone AOT linking by resolving `libnokyma_rt_cabi.a` relative to `std::env::current_exe()` and bundling it in `Dockerfile`.
- Fixed `scripts/install.sh` to resolve `latest` via GitHub redirect, support both `x86_64` and `aarch64`, and install `libnokyma_rt_cabi.a`.

## [1.1.2] - 2026-12-20
- Shared-IR Rust emitter (`--emit-rust`), fallible `*_try` driver surface, cooperative cancellation tokens, and v2 comparative evaluation harness.

## [1.0.0] - 2026-11-15
- Initial GA release of `nokymac` with Perceus linear memory, zero-trust capabilities, Bytecode VM, ISO C11 AOT backend, 8-language diagnostics, and MCP introspection server.
