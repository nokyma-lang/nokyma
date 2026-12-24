"""Unit and smoke tests for benchmarks/run_benchmarks.py and benchmarks/slos.json (Phase 27 #97)."""

from __future__ import annotations

import json
import math
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "benchmarks"))

import run_benchmarks as rb  # noqa: E402


def test_compute_stats_distribution() -> None:
    stats = rb.compute_stats([10.0, 20.0, 30.0, 40.0, 50.0])
    assert stats["runs"] == 5
    assert stats["min_ms"] == 10.0
    assert stats["p50_ms"] == 30.0
    assert stats["median_ms"] == 30.0
    assert stats["p95_ms"] == 48.0
    assert stats["p99_ms"] == 49.6
    assert stats["mean_ms"] == 30.0
    assert math.isclose(stats["stddev_ms"], 15.81, abs_tol=0.05)
    assert stats["ci95_half_width_ms"] > 0.0


def test_compute_stats_single_sample() -> None:
    stats = rb.compute_stats([42.5])
    assert stats["runs"] == 1
    assert stats["p50_ms"] == 42.5
    assert stats["p95_ms"] == 42.5
    assert stats["p99_ms"] == 42.5
    assert stats["stddev_ms"] == 0.0
    assert stats["ci95_half_width_ms"] == 0.0


def test_evaluate_slos_pass_and_violations() -> None:
    spec = {
        "workloads": {
            "json_parse": {
                "Nokyma AOT (zero-copy JSON)": {"max_p95_ms": 500.0, "max_peak_rss_mb": 32.0},
                "Nokyma VM (nokyma-json)": {"max_p95_ms": 2000.0, "max_peak_rss_mb": 64.0},
            },
            "workers_pool": {
                "Nokyma AOT (pthreads)": {"max_p95_ms": 500.0, "max_peak_rss_mb": 32.0},
            },
        }
    }

    passing = {
        "benchmarks": {
            "json_parse": {
                "Nokyma AOT (zero-copy JSON)": {"p95_ms": 120.0, "peak_rss_mb": 4.0},
                "Nokyma VM (nokyma-json)": {"p95_ms": 450.0, "peak_rss_mb": 16.0},
            },
            "workers_pool": {
                "Nokyma AOT (pthreads)": {"skipped": "subset"},
            },
        }
    }
    violations, checked = rb.evaluate_slos(passing, spec)
    assert checked == 2
    assert violations == []

    failing = {
        "benchmarks": {
            "json_parse": {
                "Nokyma AOT (zero-copy JSON)": {"p95_ms": 750.0, "peak_rss_mb": 40.0},
            }
        }
    }
    violations, checked = rb.evaluate_slos(failing, spec)
    assert checked == 1
    assert {v["metric"] for v in violations} == {"max_p95_ms", "max_peak_rss_mb"}


def test_slos_json_schema() -> None:
    slo_path = ROOT / "benchmarks" / "slos.json"
    assert slo_path.is_file()
    spec = json.loads(slo_path.read_text(encoding="utf-8"))
    assert "workloads" in spec and isinstance(spec["workloads"], dict)
    for workload, engines in spec["workloads"].items():
        assert isinstance(engines, dict) and engines, f"Empty SLOs for {workload}"
        for engine, budget in engines.items():
            for key in ("max_p95_ms", "max_peak_rss_mb"):
                assert key in budget, f"Missing {key} for {workload}/{engine}"
                val = budget[key]
                assert isinstance(val, (int, float)) and math.isfinite(val) and val > 0


def test_cli_smoke_json_parse_slo(tmp_path: Path) -> None:
    out_file = tmp_path / "bench_out.json"
    smoke_slo = tmp_path / "smoke_slo.json"
    smoke_slo.write_text(
        json.dumps(
            {
                "workloads": {
                    "json_parse": {
                        "Nokyma AOT (zero-copy JSON)": {
                            "max_p95_ms": 30000.0,
                            "max_peak_rss_mb": 256.0,
                        },
                        "Nokyma VM (nokyma-json)": {
                            "max_p95_ms": 30000.0,
                            "max_peak_rss_mb": 256.0,
                        },
                    }
                }
            }
        ),
        encoding="utf-8",
    )
    proc = subprocess.run(
        [
            sys.executable,
            str(ROOT / "benchmarks" / "run_benchmarks.py"),
            "--nokyma-only",
            "--workloads",
            "json_parse",
            "--runs",
            "2",
            "--warmup",
            "0",
            "--out",
            str(out_file),
            "--check-slo",
            str(smoke_slo),
        ],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, f"stderr:\n{proc.stderr}\nstdout:\n{proc.stdout}"
    data = json.loads(out_file.read_text(encoding="utf-8"))
    assert data["metadata"]["runs"] == 2
    assert data["metadata"]["git_sha"]
    assert "json_parse" in data["benchmarks"]
    aot = data["benchmarks"]["json_parse"]["Nokyma AOT (zero-copy JSON)"]
    assert "compile_ms" in aot and "p95_ms" in aot and "ci95_half_width_ms" in aot
    assert data["slo_check"]["ok"] is True
