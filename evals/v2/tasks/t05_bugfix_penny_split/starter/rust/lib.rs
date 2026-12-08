pub fn split_cents(total_cents: i64, parts: i64) -> Vec<i64> {
    if parts <= 0 || total_cents < 0 {
        return Vec::new();
    }
    let base = total_cents / parts;
    vec![base; parts as usize]
}
