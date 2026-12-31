# Task: Multi-File Double-Entry Ledger

Implement a two-module double-entry accounting ledger:

1. Module `entry`:
   - Struct/record `Posting { account: String, amount_cents: Int }` (positive = credit, negative = debit).
   - `is_balanced(postings) -> Bool`: returns `true` iff `postings` is non-empty and the sum of `amount_cents` equals `0`.
2. Module `ledger` (must import from `entry`):
   - `account_balance(postings, account_name) -> Int`: returns the net sum of `amount_cents` for `account_name` ONLY if `is_balanced(postings)` is `true`; otherwise returns `-1` to signal an unbalanced journal.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `entry.nk`, `ledger.nk`
- **TypeScript**: `entry.ts`, `ledger.ts`
- **Python**: `entry.py`, `ledger.py`
- **Rust**: `src/entry.rs`, `src/ledger.rs`, `src/lib.rs`
