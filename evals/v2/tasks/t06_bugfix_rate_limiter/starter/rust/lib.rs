#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BucketStep {
    pub allowed: bool,
    pub remaining: i64,
}

pub fn consume_bucket(current_tokens: i64, capacity: i64, refill_per_sec: i64, elapsed_sec: i64, cost: i64) -> BucketStep {
    let available = current_tokens + elapsed_sec * refill_per_sec;
    BucketStep { allowed: true, remaining: available - cost }
}
