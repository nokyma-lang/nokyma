# Task: Strict KEY=VALUE Config Parser

Implement `parse_kv_config(raw_text) -> String`:
- Split input by `\n`. Line numbers are 1-indexed.
- Skip blank lines and comment lines starting with `#` (after trimming).
- Each non-comment line must contain `=` with a non-empty trimmed key. Otherwise return `"ERR:LINE:" + line_number + ":SYNTAX"`.
- Duplicate keys must be rejected with `"ERR:LINE:" + line_number + ":DUPLICATE:" + key`.
- On success, return `"OK:" + count` where `count` is the number of parsed keys.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `kv_parser.nk`
- **TypeScript**: `kv_parser.ts`
- **Python**: `kv_parser.py`
- **Rust**: `src/lib.rs`
