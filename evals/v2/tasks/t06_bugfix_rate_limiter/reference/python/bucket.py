from dataclasses import dataclass


@dataclass(frozen=True)
class BucketStep:
    allowed: bool
    remaining: int


def consume_bucket(current_tokens: int, capacity: int, refill_per_sec: int, elapsed_sec: int, cost: int) -> BucketStep:
    eff = max(0, elapsed_sec)
    available = min(capacity, current_tokens + eff * refill_per_sec)
    if cost <= 0 or available < cost:
        return BucketStep(allowed=False, remaining=available)
    return BucketStep(allowed=True, remaining=available - cost)
