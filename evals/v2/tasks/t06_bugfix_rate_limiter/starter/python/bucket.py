from dataclasses import dataclass


@dataclass(frozen=True)
class BucketStep:
    allowed: bool
    remaining: int


def consume_bucket(current_tokens: int, capacity: int, refill_per_sec: int, elapsed_sec: int, cost: int) -> BucketStep:
    available = current_tokens + elapsed_sec * refill_per_sec
    return BucketStep(allowed=True, remaining=available - cost)
