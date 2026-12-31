# Task: 2-Stage Concurrent Filter-Map Pipeline

Implement `run_even_double_pipeline(inputs, queue_cap) -> Int`:
- Stage 1 (producer -> filter): forwards only even integers (`x % 2 == 0`) through a bounded channel/queue (`max(1, queue_cap)`).
- Stage 2 (mapper): multiplies each filtered integer by `2` and forwards it to the output channel.
- Collector: sums all stage-2 outputs and returns the total (`0` if none). Both stages must shut down cleanly on an explicit termination signal.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `pipeline.nk`
- **TypeScript**: `pipeline.ts`
- **Python**: `pipeline.py`
- **Rust**: `src/lib.rs`
