# Changelog

All notable changes to Nokyma (`nokymac`) are documented in this file.
This project follows [Semantic Versioning 2.0.0](https://semver.org/) and the [Compatibility & Stability Policy](docs/human_ready/compatibility_policy.md).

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
