"""Summarize the alternating release samples from tests/p1_294.rs."""
import json
import statistics
import sys


def summarize(lines):
    cases = {}
    for line in lines:
        line = line.removeprefix("test paired_entries ... ")
        if not line.startswith("PAIR "):
            continue
        _, name, index, sites, steps, off, on = line.split()
        case = cases.setdefault(name, dict(sites=int(sites), steps=int(steps), pairs_ns=[]))
        rows = case["pairs_ns"]
        if (len(rows), case["sites"], case["steps"]) != (int(index), int(sites), int(steps)):
            raise ValueError(f"inconsistent sample for {name}")
        rows.append([int(off), int(on)])
    if set(cases) != {"collatz", "branches", "frames", "json", "maps", "channels"}:
        raise ValueError("incomplete trial")
    if len({len(c["pairs_ns"]) for c in cases.values()}) != 1:
        raise ValueError("uneven sample counts")
    for case in cases.values():
        off, on = map(statistics.median, zip(*case["pairs_ns"]))
        case.update(off_ns=off, on_ns=on, reduction_pct=round(100 * (1 - on / off), 2))
    return cases


if __name__ == "__main__":
    print(json.dumps(summarize(sys.stdin), indent=2))
