# Task: Luhn Checksum Validator

Implement `is_valid_luhn(raw) -> Bool`:
- Ignore spaces `' '` and hyphens `'-'`.
- Reject immediately if any other non-digit character is present or if fewer than 2 digits remain.
- Apply the standard Luhn algorithm from right to left (doubling every second digit from the right, subtracting 9 if > 9) and return `true` iff `sum % 10 == 0`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `luhn.nk`
- **TypeScript**: `luhn.ts`
- **Python**: `luhn.py`
- **Rust**: `src/lib.rs`
