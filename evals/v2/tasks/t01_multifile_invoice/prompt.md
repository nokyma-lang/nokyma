# Task: Multi-File Integer Invoice Calculator

Implement a two-module invoice calculator using exact integer minor units (cents — no floating-point arithmetic):

1. Module `money`:
   - `apply_bps(amount_cents, bps) -> int`: returns `floor_half_up(amount_cents * bps / 10000)` using exact integer arithmetic (`(amount_cents * bps + 5000) / 10000` for non-negative inputs).
   - `add_cents(a, b) -> int`: returns `a + b`.
2. Module `invoice` (must import from `money`):
   - `compute_invoice_total(line_totals_cents, discount_bps, vat_bps) -> int`:
     - Sums all `line_totals_cents` using `add_cents`.
     - Subtracts `apply_bps(subtotal, discount_bps)` (clamped at 0 if discount exceeds subtotal).
     - Adds `apply_bps(discounted, vat_bps)` and returns the final total in cents.
