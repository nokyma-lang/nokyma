def _volume_discount(gross: int, qty: int) -> int:
    if qty >= 10:
        return (gross * 10) // 100
    if qty >= 5:
        return (gross * 5) // 100
    return 0


def final_price_cents(unit_cents: int, qty: int, coupon_cents: int, max_discount_pct: int) -> int:
    if unit_cents <= 0 or qty <= 0:
        return 0
    gross = unit_cents * qty
    vol = _volume_discount(gross, qty)
    coup = max(0, coupon_cents)
    pct = max(0, min(100, max_discount_pct))
    floor_price = gross - (gross * pct) // 100
    return max(floor_price, gross - vol - coup)
