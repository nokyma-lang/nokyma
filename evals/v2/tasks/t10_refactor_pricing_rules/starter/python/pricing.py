def final_price_cents(unit_cents: int, qty: int, coupon_cents: int, max_discount_pct: int) -> int:
    return unit_cents * qty - coupon_cents
