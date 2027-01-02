# Nokyma Backend Compatibility Matrix (`v0.10.0-beta.4` — Auto-Generated)

> Generated deterministically by `nokymac backends --markdown` from `src/codegen/compat.rs`.
> Unsupported features or primitives are rejected explicitly at `check --target <backend>` / `build` time with `NK2601` / `NK2602`.
> Legacy tree-walking `ir_vm` was retired in Phase 46 (`#218`) and unified into `bytecode_vm`.

## 1. Summary by Backend

| Backend ID | CLI Invocation | Stdlib Primitives Supported | Unsupported Behavior |
| :--- | :--- | :---: | :--- |
| `bytecode_vm` | `nokymac run` (default) | 344 / 344 (100%) | Full reference surface |
| `c_aot` | `nokymac build --native` / `--emit-c` | 77 / 344 | Rejects with `NK2601` / `NK2602` |
| `rust_emit` | `nokymac build --emit-rust` | 48 / 344 | Rejects with `NK2601` / `NK2602` |
| `wasm` | `nokymac build --target wasm` | 8 / 344 (pure deterministic + linear memory) | Rejects with `NK2601` / `NK2602` |

## 2. Feature Matrix

| Feature | `bytecode_vm` | `c_aot` | `rust_emit` | `wasm` |
| :--- | :---: | :---: | :---: | :---: |
| `scalars_control_flow_recursion` | Yes | Yes | Yes | Yes |
| `structs_interfaces_generic_adts` | Yes | Yes | Yes | Yes |
| `option_result_try_operator` | Yes | Yes | Yes | Yes |
| `ownership_borrow_borrow_mut_perceus` | Yes | Yes | Yes | Yes |
| `contracts_requires_ensures_where` | Yes | Yes | Yes | Yes |
| `maps_lists_strings` | Yes | Yes | Yes | Yes |
| `money_exact_arithmetic` | Yes | Yes | Yes | No (`NK2601`/`NK2602`) |
| `structured_concurrency_sync_spawn` | Yes | Yes | Yes | No (`NK2601`/`NK2602`) |
| `cancelable_channels` | Yes | Yes | No (`NK2601`/`NK2602`) | No (`NK2601`/`NK2602`) |
| `zero_copy_json_doc` | Yes | Yes | No (`NK2601`/`NK2602`) | No (`NK2601`/`NK2602`) |
| `simd_matrix_kernels` | Yes | Yes | No (`NK2601`/`NK2602`) | No (`NK2601`/`NK2602`) |
| `first_class_closures_indirect_calls` | Yes | Yes | No (`NK2601`/`NK2602`) | No (`NK2601`/`NK2602`) |
| `enterprise_io_drivers_pg_mongo_http_fs` | Yes | No (`NK2601`/`NK2602`) | No (`NK2601`/`NK2602`) | No (`NK2601`/`NK2602`) |

## 3. `c_aot` Supported Primitives (77)

`assert`, `base64_encode`, `cancel_token`, `channel`, `channel_bounded`, `channel_waiter_count`, `clock_fixed`, `clock_now_ms`, `current_cancel_token`, `fs_exists`, `fs_read_text`, `fs_sandbox`, `fs_write_text`, `hmac_sha256`, `http_accept_once`, `http_accept_req`, `http_aot_addr`, `http_aot_bind`, `http_aot_close`, `http_aot_serve_once`, `http_json`, `http_listen`, `http_listener_addr`, `http_respond`, `i18n_format_iso8601`, `is_cancelled`, `jdoc_int`, `jdoc_str`, `json_parse`, `json_valid`, `map_get`, `map_get_or`, `map_has`, `map_keys`, `map_len`, `map_new`, `map_remove`, `map_set`, `map_values`, `matrix_add`, `matrix_cols`, `matrix_dot`, `matrix_fill`, `matrix_from_list`, `matrix_get`, `matrix_hadamard`, `matrix_identity`, `matrix_matmul`, `matrix_relu`, `matrix_rows`, `matrix_scale`, `matrix_set`, `matrix_sub`, `matrix_sum`, `matrix_transpose`, `matrix_zeros`, `money_format`, `money_from_minor`, `net_narrow`, `net_sandbox`, `pg_connect`, `pg_exec`, `pg_query_json`, `print`, `recv`, `recv_cancelable`, `recv_timeout_cancelable`, `recv_timeout_or`, `send`, `send_cancelable`, `sha256`, `sleep_ms`, `str_slice`, `str_starts_with`, `to_float`, `to_int`, `to_string`

## 4. `rust_emit` Supported Primitives (48)

`abs`, `assert`, `channel_bounded`, `clamp`, `err_context`, `int_pow`, `list_range`, `list_reverse`, `map_get`, `map_get_or`, `map_has`, `map_keys`, `map_len`, `map_new`, `map_remove`, `map_set`, `max`, `min`, `money_add`, `money_currency`, `money_format`, `money_from_minor`, `money_minor`, `money_sub`, `print`, `recv`, `send`, `str_contains`, `str_ends_with`, `str_index_of`, `str_is_email`, `str_is_uuid`, `str_join`, `str_repeat`, `str_replace`, `str_slice`, `str_split`, `str_starts_with`, `str_to_lower`, `str_to_upper`, `str_trim`, `to_float`, `to_int`, `to_string`, `val_check`, `val_errors_json_i18n`, `val_is_ok`, `val_new`
