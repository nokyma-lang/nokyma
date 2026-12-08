from dataclasses import dataclass


@dataclass(frozen=True)
class Interval:
    start: int
    end: int


def merge_intervals(intervals: list[Interval]) -> list[Interval]:
    return list(intervals)
