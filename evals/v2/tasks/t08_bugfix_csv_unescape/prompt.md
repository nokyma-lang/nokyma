# Task (Bugfix): Quoted CSV Row Parser

The starter `parse_csv_row(line)` naively splits on `,`, breaking on quoted fields containing commas or escaped double quotes (`""`).

Fix `parse_csv_row(line) -> List<String>`:
- Handle standard RFC 4180 double-quoted fields: `"a,b"` -> `a,b`.
- Handle escaped quotes inside quoted fields: `"say ""hi"""` -> `say "hi"`.
- Preserve empty fields (`"a,,b"` -> `["a", "", "b"]`).

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `csv_row.nk`
- **TypeScript**: `csv_row.ts`
- **Python**: `csv_row.py`
- **Rust**: `src/lib.rs`
