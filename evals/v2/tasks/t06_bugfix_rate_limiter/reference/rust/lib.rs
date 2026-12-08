#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BucketStep {
    pub allowed: bool,
    pub remaining: i64,
}

pub fn consume_bucket(current_tokens: i64, capacity: i64, refill_per_sec: i64, elapsed_sec: i64, cost: i64) -> BucketStep {
    let eff = elapsed_sec.max(0);
    let available = (current_tokens + eff * refill_per_sec).min(capacity);
    if cost <= 0 || available < cost {
        return BucketStep { allowed: false, remaining: available };
    }
    BucketStep { allowed: true, remaining: available - cost }
}
