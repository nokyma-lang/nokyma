# Task (Bugfix): Penny-Safe Integer Split

The starter implementation of `split_cents(total_cents, parts)` drops remainder pennies when `total_cents` is not evenly divisible by `parts`.

Fix `split_cents(total_cents, parts)`:
- If `parts <= 0` or `total_cents < 0`, return an empty list.
- Otherwise return a list of length `parts` whose elements sum to `total_cents`, distributing the remainder (`total_cents % parts`) as `+1` cent to the first `rem` shares in order.
- Example: `split_cents(100, 3) == [34, 33, 33]`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `split.nk`
- **TypeScript**: `split.ts`
- **Python**: `split.py`
- **Rust**: `src/lib.rs`
