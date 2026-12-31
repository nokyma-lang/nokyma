# Task: Bounded Concurrent Worker Pool

Implement `parallel_square_sum(inputs, workers, queue_cap) -> Int`:
- Process all integers in `inputs` concurrently using a bounded queue/channel of capacity `max(1, queue_cap)` and `max(1, workers)` workers.
- Each worker computes `x * x` and emits the result to the collector.
- Return the deterministic sum of squares (`0` for empty `inputs`) with clean worker termination (no deadlocks or leaked threads).

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `worker_pool.nk`
- **TypeScript**: `worker_pool.ts`
- **Python**: `worker_pool.py`
- **Rust**: `src/lib.rs`
