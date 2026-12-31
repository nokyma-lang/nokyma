# Task: Cron Field Expander & Validator

Implement `expand_cron_field(expr, min_val, max_val) -> List<Int>`:
- Support comma-separated items where each item is one of:
  - `"*"` (all values in `[min_val, max_val]`)
  - `"*/S"` (step `S > 0` starting at `min_val`)
  - `"N"` (single integer in `[min_val, max_val]`)
  - `"A-B"` (inclusive range with `min_val <= A <= B <= max_val`)
- Return sorted, deduplicated integers. On ANY invalid syntax, out-of-range value, or step `<= 0`, return an empty list.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `cron_field.nk`
- **TypeScript**: `cron_field.ts`
- **Python**: `cron_field.py`
- **Rust**: `src/lib.rs`
