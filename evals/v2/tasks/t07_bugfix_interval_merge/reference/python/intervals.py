from dataclasses import dataclass


@dataclass(frozen=True)
class Interval:
    start: int
    end: int


def merge_intervals(intervals: list[Interval]) -> list[Interval]:
    if len(intervals) <= 1:
        return list(intervals)
    ordered = sorted(intervals, key=lambda iv: (iv.start, iv.end))
    out: list[Interval] = []
    cur = ordered[0]
    for nxt in ordered[1:]:
        if nxt.start <= cur.end:
            cur = Interval(cur.start, max(cur.end, nxt.end))
        else:
            out.append(cur)
            cur = nxt
    out.append(cur)
    return out
