# Task (Bugfix): Token-Bucket Rate Limiter

The starter `consume_bucket(current_tokens, capacity, refill_per_sec, elapsed_sec, cost)` has two bugs:
1. It fails to clamp refilled tokens to `capacity` (and fails to ignore negative `elapsed_sec`).
2. It allows consumption when `available < cost` or `cost <= 0`.

Fix `consume_bucket(...) -> BucketStep { allowed: Bool, remaining: Int }`:
- Compute `eff_elapsed = max(0, elapsed_sec)`.
- Compute `available = min(capacity, current_tokens + eff_elapsed * refill_per_sec)`.
- If `cost <= 0`, return `{ allowed: false, remaining: available }`.
- If `available >= cost`, return `{ allowed: true, remaining: available - cost }`.
- Otherwise return `{ allowed: false, remaining: available }`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `bucket.nk`
- **TypeScript**: `bucket.ts`
- **Python**: `bucket.py`
- **Rust**: `src/lib.rs`
