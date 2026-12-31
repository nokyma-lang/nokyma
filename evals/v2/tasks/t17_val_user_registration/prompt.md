# Task: Cumulative Multi-Field User Registration Validator

Implement `validate_registration(username, email, age) -> List<String>`:
Collect ALL failing rule codes in order (do NOT stop on first error):
1. `"USERNAME_LENGTH"`: trimmed `username` length must be in `[3, 20]`.
2. `"USERNAME_CHARS"`: trimmed `username` must contain only ASCII letters, digits, or `_` (only check when non-empty).
3. `"INVALID_EMAIL"`: `email` must contain exactly one `@` with non-empty local part and a domain containing `.` (not at start/end) and no spaces.
4. `"INVALID_AGE"`: `age` must be in `[13, 120]`.
Return an empty list if valid.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `registration.nk`
- **TypeScript**: `registration.ts`
- **Python**: `registration.py`
- **Rust**: `src/lib.rs`
