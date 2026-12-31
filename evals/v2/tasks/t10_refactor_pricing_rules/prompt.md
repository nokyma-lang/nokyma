# Task (Refactor): Composable Integer-Cent Pricing Pipeline

Refactor `final_price_cents(unit_cents, qty, coupon_cents, max_discount_pct)` using exact integer arithmetic (no floats):
1. `gross = unit_cents * qty` (if `unit_cents <= 0` or `qty <= 0`, return `0`).
2. Volume discount: if `qty >= 10`, subtract `gross * 10 / 100` (10%); else if `qty >= 5`, subtract `gross * 5 / 100` (5%).
3. Coupon discount: subtract `max(0, coupon_cents)`.
4. Floor cap: the final price must never drop below `gross - (gross * clamped_pct / 100)` where `clamped_pct` is `max_discount_pct` clamped to `[0, 100]`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `pricing.nk`
- **TypeScript**: `pricing.ts`
- **Python**: `pricing.py`
- **Rust**: `src/lib.rs`
