"""Standard-library tests plus validation of a real paired artifact."""
import json
from pathlib import Path
import sys
import unittest

import paired
import run_benchmarks as runner


def check_report(data):
    assert data["schema"] == 1 and data["counters"]
    assert data["runs"] >= (2 if data["smoke"] else 30)
    assert set(data["workloads"]) == set(paired.CASES)
    phases = {"frontend", "ir", "bytecode_lower", "native_emit", "compile_link", "vm_setup",
              "vm_execute", "native_execute", "vm_process", "native_process", "vm_instrumented"}
    for name, result in data["workloads"].items():
        assert result["oracle"] == paired.fixture(name, data["smoke"])[1]
        assert len(result["raw"]) == data["runs"]
        assert isinstance(result["counter_overhead_pct"], (float, int))
        assert set(result["summary_ns"]) == phases
        for key in phases:
            values = [row["ns"][key] for row in result["raw"]]
            assert all(isinstance(t, int) and t >= 0 for t in values)
            assert result["summary_ns"][key] == paired.stats(values, runner._percentile)
        for i, row in enumerate(result["raw"]):
            assert row["order"] == (["native", "vm"] if i % 2 else ["vm", "native"])
            c = row["counters"]
            assert sum(c["opcodes"].values()) == c["steps"] > 0
            assert c["requested_bytes"] >= c["allocations"] > 0
            assert c["calls"] == sum(c["opcodes"].get(k, 0) for k in ("Call", "CallDirect"))
            if name == "tiny":
                assert c["calls"] == 0 and c["opcodes"]["Return"] == 1
            if name == "loops":
                assert c["calls"] == (256 if data["smoke"] else 200000)


class Contracts(unittest.TestCase):
    def test_bad_output(self):
        with self.assertRaises(ValueError):
            paired.validate(41, 42, "wrong")

    def test_oracles(self):
        self.assertEqual([paired.fixture(k, True)[1] for k in paired.CASES],
                         [42, 11515, 3200000, 32640, 65536])

    def test_legacy_is_separate(self):
        self.assertNotEqual(runner.parse_args([]).out, runner.parse_args(["--paired"]).out)
        with self.assertRaises(SystemExit):
            runner.main(["--paired", "--check-slo", "benchmarks/slos.json"])
        with self.assertRaises(SystemExit):
            runner.main(["--counters"])


if __name__ == "__main__":
    if len(sys.argv) > 1:
        check_report(json.loads(Path(sys.argv.pop()).read_text()))
    unittest.main()
