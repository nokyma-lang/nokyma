# Task: Accept-Language Locale Negotiator

Implement `negotiate_locale(header, supported, default_locale) -> String`:
- Parse comma-separated tags from `header` (e.g. `"fr-CH, fr;q=0.9, es-MX;q=0.8"`).
- Default quality weight `q = 1000` (thousandths); parse `;q=0.x` or `;q=1.0` into integer `0..1000`. Ignore entries with `q == 0`.
- Select the highest-`q` tag that matches a `supported` locale either by exact match or by primary language prefix (`es-MX` matches `es`). Break ties by first appearance in `header`.
- If no tag matches, return `default_locale`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `locale_neg.nk`
- **TypeScript**: `locale_neg.ts`
- **Python**: `locale_neg.py`
- **Rust**: `src/lib.rs`
