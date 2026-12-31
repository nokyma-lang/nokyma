# Task (Refactor): Structured Log Formatter with Secret Redaction

Refactor `format_log_line(level, message, secret_key, secret_val) -> String`:
- Emit a compact single-line JSON object with keys in exact order: `level`, `msg`, and `secret_key`.
- Escape `\`, `"`, and newline `\n` inside `message` so the output is always valid single-line JSON.
- If `secret_key` contains `"token"`, `"secret"`, or `"password"` (case-sensitive lowercase match), replace `secret_val` with `"[REDACTED]"`; otherwise emit `secret_val` escaped.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `logger.nk`
- **TypeScript**: `logger.ts`
- **Python**: `logger.py`
- **Rust**: `src/lib.rs`
