# Task: Atomic Account Transfer with Rollback

Implement `transfer_atomic(balances, from_acct, to_acct, amount_cents) -> TransferOutcome { ok: Bool, error: String, balances: Map<String, Int> }`:
- Reject if `amount_cents <= 0` (`"INVALID_AMOUNT"`).
- Reject if `from_acct == to_acct` (`"SAME_ACCOUNT"`).
- Reject if `from_acct` or `to_acct` does not exist in `balances` (`"ACCOUNT_NOT_FOUND"`).
- Reject if `balances[from_acct] < amount_cents` (`"INSUFFICIENT_FUNDS"`).
- On ANY rejection, `balances` in the returned outcome MUST remain identical to the original input (atomic rollback).
- On success, return `ok = true`, `error = ""`, and updated balances.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `transfer.nk`
- **TypeScript**: `transfer.ts`
- **Python**: `transfer.py`
- **Rust**: `src/lib.rs`
