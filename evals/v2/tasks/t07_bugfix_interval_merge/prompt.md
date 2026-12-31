# Task (Bugfix): Closed Interval Merger

The starter `merge_intervals(intervals)` fails when input intervals are unsorted or touch at endpoints (`[1, 3]` and `[3, 5]`).

Fix `merge_intervals(intervals)`:
- Each interval is `Interval { start: Int, end: Int }` with `start <= end`.
- Sort by `start` ascending (tie-break by `end` ascending).
- Merge overlapping OR touching intervals (`next.start <= current.end`).
- Return the merged sorted list.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `intervals.nk`
- **TypeScript**: `intervals.ts`
- **Python**: `intervals.py`
- **Rust**: `src/lib.rs`
