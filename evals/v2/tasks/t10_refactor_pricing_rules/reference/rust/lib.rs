fn volume_discount(gross: i64, qty: i64) -> i64 {
    if qty >= 10 {
        (gross * 10) / 100
    } else if qty >= 5 {
        (gross * 5) / 100
    } else {
        0
    }
}

pub fn final_price_cents(unit_cents: i64, qty: i64, coupon_cents: i64, max_discount_pct: i64) -> i64 {
    if unit_cents <= 0 || qty <= 0 {
        return 0;
    }
    let gross = unit_cents * qty;
    let vol = volume_discount(gross, qty);
    let coup = coupon_cents.max(0);
    let pct = max_discount_pct.clamp(0, 100);
    let floor_price = gross - (gross * pct) / 100;
    (gross - vol - coup).max(floor_price)
}
