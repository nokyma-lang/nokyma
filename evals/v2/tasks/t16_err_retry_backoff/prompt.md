# Task: Deterministic Exponential Backoff Schedule

Implement `backoff_schedule(base_ms, cap_ms, attempts, max_total_ms) -> List<Int>`:
- If `base_ms <= 0`, `cap_ms < base_ms`, `attempts <= 0`, or `max_total_ms <= 0`, return an empty list.
- For attempt index `i = 0 .. attempts - 1`, delay is `min(cap_ms, base_ms * 2^i)`.
- Stop adding delays if adding the next delay would exceed `max_total_ms`.
- Return the resulting list of delays in milliseconds.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `backoff.nk`
- **TypeScript**: `backoff.ts`
- **Python**: `backoff.py`
- **Rust**: `src/lib.rs`
