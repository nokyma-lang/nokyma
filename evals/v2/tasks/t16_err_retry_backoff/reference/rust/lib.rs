pub fn backoff_schedule(base_ms: i64, cap_ms: i64, attempts: i64, max_total_ms: i64) -> Vec<i64> {
    if base_ms <= 0 || cap_ms < base_ms || attempts <= 0 || max_total_ms <= 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut delay = base_ms;
    let mut total = 0;
    for _ in 0..attempts {
        let d = delay.min(cap_ms);
        if total + d > max_total_ms {
            break;
        }
        out.push(d);
        total += d;
        if delay < cap_ms {
            delay = delay.saturating_mul(2);
        }
    }
    out
}
