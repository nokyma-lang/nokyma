# Task: Multi-File Configuration Merger & Validator

Implement a two-module configuration loader:

1. Module `defaults`:
   - `default_config() -> Map<String, String>`: returns a map with `"host" => "127.0.0.1"`, `"port" => "8080"`, `"stage" => "prod"`.
2. Module `config` (imports `defaults`):
   - `merge_and_validate(overrides, required_keys) -> String`:
     - Merges `overrides` on top of `default_config()`.
     - Verifies every key in `required_keys` exists and is non-empty after trimming; if missing, returns `"ERR:MISSING:" + key` (for the first missing key).
     - Verifies `"port"` is an integer in `[1, 65535]`; otherwise returns `"ERR:INVALID_PORT"`.
     - On success, returns `"OK:" + host + ":" + port + ":" + stage`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `defaults.nk`, `config.nk`
- **TypeScript**: `defaults.ts`, `config.ts`
- **Python**: `defaults.py`, `config.py`
- **Rust**: `src/defaults.rs`, `src/config.rs`, `src/lib.rs`
