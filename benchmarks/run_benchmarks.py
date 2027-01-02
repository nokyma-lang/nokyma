#!/usr/bin/env python3
"""
Nokyma Reproducible Runtime, HTTP & Memory Benchmark Runner (Phase 16.2 / Phase 27 #97)

Compiles and runs equivalent benchmarks across:
  - Nokyma AOT (`nokymac build --native` -> gcc -O3)
  - Nokyma Bytecode VM (`nokymac run`)
  - C (`gcc -O3`)
  - Rust (`rustc -O`)
  - Go (`go build`)
  - Python 3 (`python3`)

Features (Phase 27 Gate E):
  - Multi-run statistical reporting (warmup, p50/median, p95, p99, mean, stddev, 95% CI)
  - Separated compile-time (`compile_ms`) vs runtime latency and peak RSS (MB via /usr/bin/time -f '%M')
  - Optional workload subset (`--workloads`), `--nokyma-only`, `--skip-http`, and graceful skipping
    of missing external compilers (gcc, rustc, go)
  - Per-workload SLO regression enforcement (`--check-slo benchmarks/slos.json`)
  - Metadata tracking (git SHA, UTC timestamp, platform/CPU)
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import math
import os
import platform
import shutil
import statistics
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCH_DIR = ROOT / "benchmarks"
ALL_WORKLOADS = [
    "compute_collatz",
    "map_100k",
    "json_parse",
    "workers_pool",
    "http_json",
    "fullstack_http_pg",
]


def find_nokymac(override: str | None = None) -> str:
    if override:
        return override
    rel = ROOT / "target" / "release" / "nokymac"
    if rel.is_file():
        return str(rel)
    dbg = ROOT / "target" / "debug" / "nokymac"
    if dbg.is_file():
        return str(dbg)
    return shutil.which("nokymac") or "nokymac"


def get_git_sha() -> str:
    try:
        proc = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode == 0:
            return proc.stdout.strip()
    except OSError:
        pass
    return "unknown"


def _percentile(sorted_vals: list[float], pct: float) -> float:
    if not sorted_vals:
        return 0.0
    if len(sorted_vals) == 1:
        return sorted_vals[0]
    rank = (len(sorted_vals) - 1) * (pct / 100.0)
    lo = math.floor(rank)
    hi = math.ceil(rank)
    if lo == hi:
        return sorted_vals[lo]
    weight = rank - lo
    return sorted_vals[lo] * (1.0 - weight) + sorted_vals[hi] * weight


def compute_stats(samples: list[float]) -> dict:
    if not samples:
        raise ValueError("compute_stats requires at least one sample")
    s = sorted(samples)
    n = len(s)
    mean = statistics.fmean(s)
    stddev = statistics.stdev(s) if n > 1 else 0.0
    ci95 = 1.96 * stddev / math.sqrt(n) if n > 1 else 0.0
    p50 = _percentile(s, 50.0)
    p95 = _percentile(s, 95.0)
    p99 = _percentile(s, 99.0)
    return {
        "runs": n,
        "min_ms": round(s[0], 2),
        "p50_ms": round(p50, 2),
        "median_ms": round(p50, 2),
        "p95_ms": round(p95, 2),
        "p99_ms": round(p99, 2),
        "mean_ms": round(mean, 2),
        "stddev_ms": round(stddev, 2),
        "ci95_half_width_ms": round(ci95, 2),
    }


def measure_compile(cmd: list[str]) -> float:
    t0 = time.perf_counter()
    subprocess.run(cmd, check=True, cwd=str(ROOT))
    return round((time.perf_counter() - t0) * 1000.0, 2)


def measure_cmd(
    cmd: list[str],
    runs: int = 5,
    warmup: int = 1,
    timeout_s: float = 60.0,
    compile_ms: float | None = None,
) -> dict:
    times_ms: list[float] = []
    rss_kb_vals: list[int] = []
    last_out = ""
    has_gnu_time = os.path.isfile("/usr/bin/time")
    total_iters = warmup + runs

    for idx in range(total_iters):
        rss_file = None
        run_cmd = cmd
        if has_gnu_time:
            fd, rss_file = tempfile.mkstemp(prefix="nk_rss_")
            os.close(fd)
            run_cmd = ["/usr/bin/time", "-f", "%M", "-o", rss_file, *cmd]
        t0 = time.perf_counter()
        proc = subprocess.Popen(
            run_cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            cwd=str(ROOT),
        )
        deadline = time.perf_counter() + timeout_s
        rss_kb = 0
        timed_out = False
        while True:
            pid, status, rusage = os.wait4(proc.pid, os.WNOHANG)
            if pid != 0:
                rss_kb = rusage.ru_maxrss
                exit_code = os.waitstatus_to_exitcode(status)
                break
            if time.perf_counter() > deadline:
                proc.kill()
                _, _, rusage = os.wait4(proc.pid, 0)
                rss_kb = rusage.ru_maxrss
                timed_out = True
                exit_code = -9
                break
            time.sleep(0.005)

        elapsed = (time.perf_counter() - t0) * 1000.0
        out_str = proc.stdout.read() if proc.stdout else ""
        err_str = proc.stderr.read() if proc.stderr else ""
        if rss_file:
            try:
                raw_rss = Path(rss_file).read_text(encoding="utf-8").strip().splitlines()
                if raw_rss and raw_rss[-1].isdigit():
                    rss_kb = int(raw_rss[-1])
            except Exception:
                pass
            finally:
                try:
                    os.unlink(rss_file)
                except OSError:
                    pass
        if timed_out:
            entry: dict = {
                "median_ms": None,
                "p50_ms": None,
                "p95_ms": None,
                "p99_ms": None,
                "min_ms": None,
                "peak_rss_mb": round(rss_kb / 1024.0, 2),
                "timed_out_s": timeout_s,
            }
            if compile_ms is not None:
                entry["compile_ms"] = compile_ms
            return entry
        if exit_code != 0:
            raise RuntimeError(f"Command failed ({cmd}): {err_str}\n{out_str}")
        if idx >= warmup:
            last_out = out_str.strip()
            times_ms.append(elapsed)
            rss_kb_vals.append(rss_kb)

    entry = compute_stats(times_ms)
    entry["peak_rss_mb"] = round(max(rss_kb_vals) / 1024.0, 2)
    entry["warmup"] = warmup
    entry["output_sample"] = last_out.splitlines()[-1] if last_out else ""
    if compile_ms is not None:
        entry["compile_ms"] = compile_ms
    return entry


def measure_http_server(
    cmd: list[str],
    port: int,
    total_reqs: int = 500,
    compile_ms: float | None = None,
) -> dict:
    proc = subprocess.Popen(
        cmd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        cwd=str(ROOT),
    )
    try:
        deadline = time.time() + 10.0
        ready = False
        while time.time() < deadline:
            line = proc.stdout.readline() if proc.stdout else ""
            if "READY" in line:
                ready = True
                break
        if not ready:
            raise RuntimeError(f"Server did not become ready: {cmd}")

        for _ in range(10):
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=5) as r:
                r.read()

        lat_ms = []
        t_start = time.perf_counter()
        for _ in range(total_reqs):
            t0 = time.perf_counter()
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=5) as r:
                r.read()
            lat_ms.append((time.perf_counter() - t0) * 1000.0)
        total_s = time.perf_counter() - t_start

        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/__stop", timeout=5) as r:
                r.read()
        except Exception:
            pass
        proc.wait(timeout=5)

        stats = compute_stats(lat_ms)
        entry = {
            "requests": total_reqs,
            "req_per_sec": round(total_reqs / total_s, 1),
            "p50_ms": round(stats["p50_ms"], 3),
            "p95_ms": round(stats["p95_ms"], 3),
            "p99_ms": round(stats["p99_ms"], 3),
            "stddev_ms": round(stats["stddev_ms"], 3),
        }
        if compile_ms is not None:
            entry["compile_ms"] = compile_ms
        return entry
    finally:
        if proc.poll() is None:
            proc.kill()


def measure_fullstack_http_server(
    cmd: list[str],
    port: int,
    total_reqs: int = 120,
    concurrency: int = 4,
) -> dict:
    """Measure concurrent POST JSON + transactional persistence + isolated peak RSS."""
    from concurrent.futures import ThreadPoolExecutor

    time_bin = "/usr/bin/time"
    wrapped = [time_bin, "-v"] + cmd if Path(time_bin).exists() else cmd
    proc = subprocess.Popen(
        wrapped,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        cwd=str(ROOT),
    )
    try:
        deadline = time.time() + 10.0
        ready = False
        while time.time() < deadline:
            line = proc.stdout.readline() if proc.stdout else ""
            if "READY" in line:
                ready = True
                break
        if not ready:
            raise RuntimeError(f"Fullstack server did not become ready: {cmd}")

        payload = json.dumps({"sku": "pet-food-pro", "qty": 3, "unit_cents": 1950}).encode("utf-8")

        def send_one(_idx: int) -> float:
            req = urllib.request.Request(
                f"http://127.0.0.1:{port}/orders",
                data=payload,
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            t0 = time.perf_counter()
            with urllib.request.urlopen(req, timeout=5) as r:
                body = r.read()
                if r.status != 201 or b'"total_cents":5850' not in body:
                    raise RuntimeError(f"Unexpected fullstack response: {r.status} {body!r}")
            return (time.perf_counter() - t0) * 1000.0

        # Warmup
        for w in range(4):
            send_one(w)

        t_start = time.perf_counter()
        with ThreadPoolExecutor(max_workers=concurrency) as pool:
            lat_ms = list(pool.map(send_one, range(total_reqs)))
        total_s = time.perf_counter() - t_start

        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/__stop", timeout=5) as r:
                r.read()
        except Exception:
            pass
        _, stderr_txt = proc.communicate(timeout=5)
        peak_rss_mb = 0.0
        for line in (stderr_txt or "").splitlines():
            if "Maximum resident set size" in line:
                try:
                    kb = float(line.split(":")[-1].strip())
                    peak_rss_mb = round(kb / 1024.0, 2)
                except ValueError:
                    pass

        stats = compute_stats(lat_ms)
        return {
            "requests": total_reqs,
            "concurrency": concurrency,
            "req_per_sec": round(total_reqs / total_s, 1),
            "p50_ms": round(stats["p50_ms"], 3),
            "p95_ms": round(stats["p95_ms"], 3),
            "p99_ms": round(stats["p99_ms"], 3),
            "stddev_ms": round(stats["stddev_ms"], 3),
            "peak_rss_mb": peak_rss_mb,
        }
    finally:
        if proc.poll() is None:
            proc.kill()


def evaluate_slos(results: dict, slo_spec: dict) -> tuple[list[dict], int]:
    """Compare measured benchmark results against per-workload SLO budgets.

    Returns (violations, checked_count). Skipped/missing workloads are ignored so
    subset runs (`--workloads json_parse,workers_pool`) enforce only executed entries.
    """
    violations: list[dict] = []
    checked = 0
    bench_results = results.get("benchmarks", {})
    slo_workloads = slo_spec.get("workloads", {})

    for workload, engine_budgets in slo_workloads.items():
        measured_engines = bench_results.get(workload)
        if not isinstance(measured_engines, dict):
            continue
        for engine, budget in engine_budgets.items():
            entry = measured_engines.get(engine)
            if not isinstance(entry, dict) or "skipped" in entry:
                continue
            checked += 1
            if entry.get("timed_out_s") is not None:
                violations.append(
                    {
                        "workload": workload,
                        "engine": engine,
                        "metric": "timeout",
                        "actual": entry["timed_out_s"],
                        "limit": budget.get("max_p95_ms"),
                    }
                )
                continue
            max_p95 = budget.get("max_p95_ms")
            if max_p95 is not None:
                actual_p95 = entry.get("p95_ms")
                if actual_p95 is None or actual_p95 > max_p95:
                    violations.append(
                        {
                            "workload": workload,
                            "engine": engine,
                            "metric": "max_p95_ms",
                            "actual": actual_p95,
                            "limit": max_p95,
                        }
                    )
            max_rss = budget.get("max_peak_rss_mb")
            if max_rss is not None:
                actual_rss = entry.get("peak_rss_mb")
                if actual_rss is None or actual_rss > max_rss:
                    violations.append(
                        {
                            "workload": workload,
                            "engine": engine,
                            "metric": "max_peak_rss_mb",
                            "actual": actual_rss,
                            "limit": max_rss,
                        }
                    )
    return violations, checked


def _run_external_compiled(
    compiler: str,
    compile_cmd: list[str],
    run_cmd: list[str],
    runs: int,
    warmup: int,
) -> dict:
    if shutil.which(compiler) is None:
        return {"skipped": f"{compiler} not found"}
    c_ms = measure_compile(compile_cmd)
    return measure_cmd(run_cmd, runs=runs, warmup=warmup, compile_ms=c_ms)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(description="Nokyma multi-run benchmark runner & SLO gate")
    p.add_argument("--paired", action="store_true", help="Separate build, process and entry clocks")
    p.add_argument("--counters", action="store_true", help="Paired VM instrumentation and overhead")
    p.add_argument("--smoke", action="store_true", help="Use reduced paired fixtures")
    p.add_argument("--runs", type=int, default=5, help="Measured runs per target (default: 5)")
    p.add_argument("--warmup", type=int, default=1, help="Warmup runs discarded per target (default: 1)")
    p.add_argument(
        "--workloads",
        type=str,
        default="",
        help=f"Comma-separated subset of workloads ({','.join(ALL_WORKLOADS)})",
    )
    p.add_argument("--nokyma-only", action="store_true", help="Benchmark only Nokyma AOT and VM")
    p.add_argument("--skip-http", action="store_true", help="Skip http_json loopback benchmark")
    p.add_argument("--check-slo", type=str, default=None, help="Path to SLO JSON file to enforce")
    p.add_argument("--out", type=str, default=None, help="Output JSON path")
    p.add_argument("--nokymac", type=str, default=None, help="Explicit path to nokymac binary")
    args = p.parse_args(argv)
    if args.out is None:
        args.out = str(BENCH_DIR / ("paired-results.json" if args.paired else "results.json"))
    return args


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if args.runs < 1:
        raise SystemExit("--runs must be >= 1")
    if args.warmup < 0:
        raise SystemExit("--warmup must be >= 0")

    if args.paired:
        import paired
        return paired.run(args, find_nokymac(args.nokymac), get_git_sha(), _percentile)
    if args.counters or args.smoke:
        raise SystemExit("--smoke and --counters require --paired")
    if args.workloads:
        selected = [w.strip() for w in args.workloads.split(",") if w.strip()]
        unknown = [w for w in selected if w not in ALL_WORKLOADS]
        if unknown:
            raise SystemExit(f"Unknown workloads: {', '.join(unknown)}")
    else:
        selected = list(ALL_WORKLOADS)
    if args.skip_http and "http_json" in selected:
        selected.remove("http_json")

    nokymac = find_nokymac(args.nokymac)
    results: dict = {
        "metadata": {
            "git_sha": get_git_sha(),
            "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
            "runs": args.runs,
            "warmup": args.warmup,
            "nokyma_only": args.nokyma_only,
            "workloads": selected,
        },
        "hardware": {
            "platform": platform.platform(),
            "processor": platform.processor() or platform.machine() or "unknown",
            "cpu_count": os.cpu_count(),
            "nokymac": nokymac,
        },
        "benchmarks": {},
    }

    with tempfile.TemporaryDirectory(prefix="nokyma_bench_") as tmp:
        td = Path(tmp)

        if "compute_collatz" in selected:
            print("Running compute_collatz...")
            src_nk = str(BENCH_DIR / "compute_collatz/bench.nk")
            nk_aot = td / "collatz_nk"
            c_ms = measure_compile([nokymac, "build", "--native", "-o", str(nk_aot), src_nk])
            entries: dict = {}
            if not args.nokyma_only:
                entries["C (gcc -O3)"] = _run_external_compiled(
                    "gcc",
                    ["gcc", "-O3", str(BENCH_DIR / "compute_collatz/bench.c"), "-o", str(td / "collatz_c")],
                    [str(td / "collatz_c")],
                    args.runs,
                    args.warmup,
                )
                entries["Rust (rustc -O)"] = _run_external_compiled(
                    "rustc",
                    ["rustc", "-O", str(BENCH_DIR / "compute_collatz/bench.rs"), "-o", str(td / "collatz_rs")],
                    [str(td / "collatz_rs")],
                    args.runs,
                    args.warmup,
                )
            entries["Nokyma AOT (-O3)"] = measure_cmd([str(nk_aot)], args.runs, args.warmup, compile_ms=c_ms)
            if not args.nokyma_only:
                entries["Go (1.24)"] = _run_external_compiled(
                    "go",
                    ["go", "build", "-o", str(td / "collatz_go"), str(BENCH_DIR / "compute_collatz/bench.go")],
                    [str(td / "collatz_go")],
                    args.runs,
                    args.warmup,
                )
            entries["Nokyma VM"] = measure_cmd([nokymac, "run", src_nk], args.runs, args.warmup)
            if not args.nokyma_only:
                entries["Python 3.12"] = measure_cmd(
                    ["python3", str(BENCH_DIR / "compute_collatz/bench.py")], args.runs, args.warmup
                )
            results["benchmarks"]["compute_collatz"] = entries

        if "map_100k" in selected:
            print("Running map_100k...")
            src_nk = str(BENCH_DIR / "map_100k/bench.nk")
            nk_map = td / "map_nk"
            c_ms = measure_compile([nokymac, "build", "--native", "-o", str(nk_map), src_nk])
            entries = {}
            if not args.nokyma_only:
                entries["Rust (HashMap)"] = _run_external_compiled(
                    "rustc",
                    ["rustc", "-O", str(BENCH_DIR / "map_100k/bench.rs"), "-o", str(td / "map_rs")],
                    [str(td / "map_rs")],
                    args.runs,
                    args.warmup,
                )
                entries["Go (map)"] = _run_external_compiled(
                    "go",
                    ["go", "build", "-o", str(td / "map_go"), str(BENCH_DIR / "map_100k/bench.go")],
                    [str(td / "map_go")],
                    args.runs,
                    args.warmup,
                )
            entries["Nokyma AOT (NkMap)"] = measure_cmd([str(nk_map)], args.runs, args.warmup, compile_ms=c_ms)
            if not args.nokyma_only:
                entries["Python 3.12 (dict)"] = measure_cmd(
                    ["python3", str(BENCH_DIR / "map_100k/bench.py")], args.runs, args.warmup
                )
            entries["Nokyma VM"] = measure_cmd([nokymac, "run", src_nk], args.runs, args.warmup)
            results["benchmarks"]["map_100k"] = entries

        if "json_parse" in selected:
            print("Running json_parse...")
            src_nk = str(BENCH_DIR / "json_parse/bench.nk")
            nk_json = td / "json_nk"
            c_ms = measure_compile([nokymac, "build", "--native", "-o", str(nk_json), src_nk])
            entries = {
                "Nokyma AOT (zero-copy JSON)": measure_cmd([str(nk_json)], args.runs, args.warmup, compile_ms=c_ms),
            }
            if not args.nokyma_only:
                entries["Go (encoding/json)"] = _run_external_compiled(
                    "go",
                    ["go", "build", "-o", str(td / "json_go"), str(BENCH_DIR / "json_parse/bench.go")],
                    [str(td / "json_go")],
                    args.runs,
                    args.warmup,
                )
            entries["Nokyma VM (nokyma-json)"] = measure_cmd([nokymac, "run", src_nk], args.runs, args.warmup)
            if not args.nokyma_only:
                entries["Python 3.12 (json)"] = measure_cmd(
                    ["python3", str(BENCH_DIR / "json_parse/bench.py")], args.runs, args.warmup
                )
            results["benchmarks"]["json_parse"] = entries

        if "workers_pool" in selected:
            print("Running workers_pool...")
            src_nk = str(BENCH_DIR / "workers_pool/bench.nk")
            nk_w = td / "workers_nk"
            c_ms = measure_compile([nokymac, "build", "--native", "-o", str(nk_w), src_nk])
            entries = {}
            if not args.nokyma_only:
                entries["Go (goroutines)"] = _run_external_compiled(
                    "go",
                    ["go", "build", "-o", str(td / "workers_go"), str(BENCH_DIR / "workers_pool/bench.go")],
                    [str(td / "workers_go")],
                    args.runs,
                    args.warmup,
                )
                entries["Rust (mpsc threads)"] = _run_external_compiled(
                    "rustc",
                    ["rustc", "-O", str(BENCH_DIR / "workers_pool/bench.rs"), "-o", str(td / "workers_rs")],
                    [str(td / "workers_rs")],
                    args.runs,
                    args.warmup,
                )
            entries["Nokyma AOT (pthreads)"] = measure_cmd([str(nk_w)], args.runs, args.warmup, compile_ms=c_ms)
            if not args.nokyma_only:
                entries["Python 3.12 (Queue)"] = measure_cmd(
                    ["python3", str(BENCH_DIR / "workers_pool/bench.py")], args.runs, args.warmup
                )
            entries["Nokyma VM (sync/spawn)"] = measure_cmd([nokymac, "run", src_nk], args.runs, args.warmup)
            results["benchmarks"]["workers_pool"] = entries

        if "http_json" in selected:
            print("Running http_json...")
            entries = {}
            if not args.nokyma_only:
                if shutil.which("go") is not None:
                    go_http = td / "http_go"
                    go_c_ms = measure_compile(
                        ["go", "build", "-o", str(go_http), str(BENCH_DIR / "http_json/server.go")]
                    )
                    entries["Go (net/http)"] = measure_http_server([str(go_http)], 18992, 500, compile_ms=go_c_ms)
                else:
                    entries["Go (net/http)"] = {"skipped": "go not found"}
            entries["Nokyma VM (nokyma-http)"] = measure_http_server(
                [
                    nokymac,
                    "run",
                    "--allow-net",
                    "127.0.0.1:18991",
                    str(BENCH_DIR / "http_json/server.nk"),
                ],
                18991,
                500,
            )
            if not args.nokyma_only:
                entries["Python 3.12 (http.server)"] = measure_http_server(
                    ["python3", str(BENCH_DIR / "http_json/server.py")], 18993, 500
                )
            results["benchmarks"]["http_json"] = entries

        if "fullstack_http_pg" in selected:
            print("Running fullstack_http_pg...")
            entries = {}
            if not args.nokyma_only:
                if shutil.which("go"):
                    go_fs = td / "fullstack_go"
                    go_c_ms = measure_compile(
                        ["go", "build", "-o", str(go_fs), str(BENCH_DIR / "fullstack_http_pg/server.go")]
                    )
                    entries["Go (net/http + encoding/json + TX)"] = measure_fullstack_http_server(
                        [str(go_fs)],
                        18996,
                        total_reqs=120,
                        concurrency=4,
                    )
                    entries["Go (net/http + encoding/json + TX)"]["compile_ms"] = round(go_c_ms, 2)
                else:
                    entries["Go (net/http + encoding/json + TX)"] = {"skipped": "go not found"}
            entries["Nokyma VM (HTTP + json_decode + TX)"] = measure_fullstack_http_server(
                [
                    nokymac,
                    "run",
                    "--allow-env",
                    "BENCH_PG_ENDPOINT,BENCH_PG_USER,BENCH_PG_PASS,BENCH_PG_DB",
                    "--allow-net",
                    "127.0.0.1:18995",
                    str(BENCH_DIR / "fullstack_http_pg/server.nk"),
                ],
                18995,
                total_reqs=120,
                concurrency=4,
            )
            results["benchmarks"]["fullstack_http_pg"] = entries

    exit_code = 0
    if args.check_slo:
        slo_spec = json.loads(Path(args.check_slo).read_text(encoding="utf-8"))
        violations, checked = evaluate_slos(results, slo_spec)
        results["slo_check"] = {
            "ok": len(violations) == 0 and checked > 0,
            "slo_file": args.check_slo,
            "checked": checked,
            "violations": violations,
        }
        if violations or checked == 0:
            exit_code = 1

    out = json.dumps(results, indent=2)
    print(out)
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(out + "\n", encoding="utf-8")
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
