pub fn final_price_cents(unit_cents: i64, qty: i64, coupon_cents: i64, _max_discount_pct: i64) -> i64 {
    unit_cents * qty - coupon_cents
}
