"""Measure JSON parsing, retained-node accounting and reads in the release probe."""
import json
from pathlib import Path
import platform
import statistics
import subprocess

from run_benchmarks import _percentile, get_git_sha


def main():
    rows = subprocess.check_output(["target/release/examples/phase_probe", "--json-reads"],
                                   text=True, timeout=180)
    report = {"arch": platform.machine(), "commit": get_git_sha(), "batch": 2000, "cases": {}}
    for line in rows.splitlines():
        case, mode, ns, allocs, size = line.split(",")
        modes = report["cases"].setdefault(case, {})
        entry = modes.setdefault(mode, {"batch_ns": [], "allocations": int(allocs), "bytes": int(size)})
        assert (entry["allocations"], entry["bytes"]) == (int(allocs), int(size))
        entry["batch_ns"].append(int(ns))
    assert set(report["cases"]) == {"one", "eight", "canonical", "mixed"}
    for case, modes in report["cases"].items():
        assert set(modes) == {"walk", "count", "tape", "vm"}
        for mode, entry in modes.items():
            samples = entry["batch_ns"]
            assert len(samples) == 30 and min(samples) > 0
            entry["median_ns"] = statistics.median(samples) / report["batch"]
            entry["p95_ns"] = _percentile(sorted(samples), 95) / report["batch"]
            print(case, mode, round(entry["median_ns"]), entry["allocations"], entry["bytes"])
        assert modes["count"]["allocations"] == modes["walk"]["allocations"]
        if case == "mixed":
            assert modes["vm"]["allocations"] == modes["count"]["allocations"]
            continue
        assert modes["vm"]["allocations"] <= 0.8 * modes["count"]["allocations"]
        if case != "canonical":
            assert modes["tape"]["allocations"] <= 0.8 * modes["walk"]["allocations"]
    Path("target/json-reads.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
