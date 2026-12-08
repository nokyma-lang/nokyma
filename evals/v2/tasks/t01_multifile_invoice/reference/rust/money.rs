pub fn apply_bps(amount_cents: i64, bps: i64) -> i64 {
    if amount_cents <= 0 || bps <= 0 {
        return 0;
    }
    (amount_cents * bps + 5000) / 10000
}

pub fn add_cents(a: i64, b: i64) -> i64 {
    a + b
}
