#!/usr/bin/env python3
"""
Nokyma Reproducible Runtime, HTTP & Memory Benchmark Runner (Phase 16.2)

Compiles and runs equivalent benchmarks across:
  - Nokyma AOT (`nokymac build --native` -> gcc -O3)
  - Nokyma Bytecode VM (`nokymac run`)
  - C (`gcc -O3`)
  - Rust (`rustc -O`)
  - Go (`go build`)
  - Python 3 (`python3`)

Measures median wall-clock time (ms), peak RSS (MB via /usr/bin/time -f '%M'),
and HTTP/1.1 JSON loopback throughput (req/s) + p99 latency (ms).
"""

import json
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


def find_nokymac() -> str:
    rel = ROOT / "target" / "release" / "nokymac"
    if rel.is_file():
        return str(rel)
    dbg = ROOT / "target" / "debug" / "nokymac"
    if dbg.is_file():
        return str(dbg)
    return shutil.which("nokymac") or "nokymac"


def measure_cmd(cmd: list[str], runs: int = 3, timeout_s: float = 60.0) -> dict:
    times_ms = []
    rss_kb_vals = []
    last_out = ""
    has_gnu_time = os.path.isfile("/usr/bin/time")
    for _ in range(runs):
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
            return {
                "median_ms": None,
                "min_ms": None,
                "peak_rss_mb": round(rss_kb / 1024.0, 2),
                "timed_out_s": timeout_s,
            }
        if exit_code != 0:
            raise RuntimeError(f"Command failed ({cmd}): {err_str}\n{out_str}")
        last_out = out_str.strip()
        times_ms.append(elapsed)
        rss_kb_vals.append(rss_kb)

    return {
        "median_ms": round(statistics.median(times_ms), 2),
        "min_ms": round(min(times_ms), 2),
        "peak_rss_mb": round(max(rss_kb_vals) / 1024.0, 2),
        "output_sample": last_out.splitlines()[-1] if last_out else "",
    }


def measure_http_server(cmd: list[str], port: int, total_reqs: int = 500) -> dict:
    proc = subprocess.Popen(
        cmd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        cwd=str(ROOT),
    )
    try:
        # Wait for READY
        deadline = time.time() + 10.0
        ready = False
        while time.time() < deadline:
            line = proc.stdout.readline() if proc.stdout else ""
            if "READY" in line:
                ready = True
                break
        if not ready:
            raise RuntimeError(f"Server did not become ready: {cmd}")

        # Warmup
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

        lat_ms.sort()
        p50 = lat_ms[len(lat_ms) // 2]
        p99 = lat_ms[int(len(lat_ms) * 0.99)]
        return {
            "requests": total_reqs,
            "req_per_sec": round(total_reqs / total_s, 1),
            "p50_ms": round(p50, 3),
            "p99_ms": round(p99, 3),
        }
    finally:
        if proc.poll() is None:
            proc.kill()


def main() -> int:
    nokymac = find_nokymac()
    results: dict = {
        "hardware": {
            "platform": platform.platform(),
            "processor": platform.processor() or "x86_64",
            "cpu_count": os.cpu_count(),
            "nokymac": nokymac,
        },
        "benchmarks": {},
    }

    with tempfile.TemporaryDirectory(prefix="nokyma_bench_") as tmp:
        td = Path(tmp)

        # 1. Compute Collatz (1..=200,000)
        print("Running compute_collatz...")
        c_bin = td / "collatz_c"
        rs_bin = td / "collatz_rs"
        go_bin = td / "collatz_go"
        nk_aot = td / "collatz_nk"
        subprocess.run(["gcc", "-O3", str(BENCH_DIR / "compute_collatz/bench.c"), "-o", str(c_bin)], check=True)
        subprocess.run(["rustc", "-O", str(BENCH_DIR / "compute_collatz/bench.rs"), "-o", str(rs_bin)], check=True)
        subprocess.run(["go", "build", "-o", str(go_bin), str(BENCH_DIR / "compute_collatz/bench.go")], check=True)
        subprocess.run([nokymac, "build", "--native", "-o", str(nk_aot), str(BENCH_DIR / "compute_collatz/bench.nk")], check=True)

        results["benchmarks"]["compute_collatz"] = {
            "C (gcc -O3)": measure_cmd([str(c_bin)]),
            "Rust (rustc -O)": measure_cmd([str(rs_bin)]),
            "Nokyma AOT (-O3)": measure_cmd([str(nk_aot)]),
            "Go (1.24)": measure_cmd([str(go_bin)]),
            "Nokyma VM": measure_cmd([nokymac, "run", str(BENCH_DIR / "compute_collatz/bench.nk")]),
            "Python 3.12": measure_cmd(["python3", str(BENCH_DIR / "compute_collatz/bench.py")]),
        }

        # 2. Map 100k insert + 100k lookup
        print("Running map_100k...")
        rs_map = td / "map_rs"
        go_map = td / "map_go"
        nk_map = td / "map_nk"
        subprocess.run(["rustc", "-O", str(BENCH_DIR / "map_100k/bench.rs"), "-o", str(rs_map)], check=True)
        subprocess.run(["go", "build", "-o", str(go_map), str(BENCH_DIR / "map_100k/bench.go")], check=True)
        subprocess.run([nokymac, "build", "--native", "-o", str(nk_map), str(BENCH_DIR / "map_100k/bench.nk")], check=True)

        results["benchmarks"]["map_100k"] = {
            "Rust (HashMap)": measure_cmd([str(rs_map)]),
            "Go (map)": measure_cmd([str(go_map)]),
            "Nokyma AOT (NkMap)": measure_cmd([str(nk_map)]),
            "Python 3.12 (dict)": measure_cmd(["python3", str(BENCH_DIR / "map_100k/bench.py")]),
            "Nokyma VM": measure_cmd([nokymac, "run", str(BENCH_DIR / "map_100k/bench.nk")]),
        }

        # 3. JSON parse (20,000 objects)
        print("Running json_parse...")
        go_json = td / "json_go"
        nk_json = td / "json_nk"
        subprocess.run(["go", "build", "-o", str(go_json), str(BENCH_DIR / "json_parse/bench.go")], check=True)
        subprocess.run([nokymac, "build", "--native", "-o", str(nk_json), str(BENCH_DIR / "json_parse/bench.nk")], check=True)
        results["benchmarks"]["json_parse"] = {
            "Nokyma AOT (zero-copy JSON)": measure_cmd([str(nk_json)]),
            "Go (encoding/json)": measure_cmd([str(go_json)]),
            "Nokyma VM (nokyma-json)": measure_cmd([nokymac, "run", str(BENCH_DIR / "json_parse/bench.nk")]),
            "Python 3.12 (json)": measure_cmd(["python3", str(BENCH_DIR / "json_parse/bench.py")]),
        }

        # 4. Concurrent worker pool (4 workers, 20,000 messages)
        print("Running workers_pool...")
        rs_w = td / "workers_rs"
        go_w = td / "workers_go"
        nk_w = td / "workers_nk"
        subprocess.run(["rustc", "-O", str(BENCH_DIR / "workers_pool/bench.rs"), "-o", str(rs_w)], check=True)
        subprocess.run(["go", "build", "-o", str(go_w), str(BENCH_DIR / "workers_pool/bench.go")], check=True)
        subprocess.run([nokymac, "build", "--native", "-o", str(nk_w), str(BENCH_DIR / "workers_pool/bench.nk")], check=True)
        results["benchmarks"]["workers_pool"] = {
            "Go (goroutines)": measure_cmd([str(go_w)]),
            "Rust (mpsc threads)": measure_cmd([str(rs_w)]),
            "Nokyma AOT (pthreads)": measure_cmd([str(nk_w)]),
            "Python 3.12 (Queue)": measure_cmd(["python3", str(BENCH_DIR / "workers_pool/bench.py")]),
            "Nokyma VM (sync/spawn)": measure_cmd([nokymac, "run", str(BENCH_DIR / "workers_pool/bench.nk")]),
        }

        # 5. HTTP/1.1 JSON loopback (500 requests)
        print("Running http_json...")
        go_http = td / "http_go"
        subprocess.run(["go", "build", "-o", str(go_http), str(BENCH_DIR / "http_json/server.go")], check=True)
        results["benchmarks"]["http_json"] = {
            "Go (net/http)": measure_http_server([str(go_http)], 18992, 500),
            "Nokyma VM (nokyma-http)": measure_http_server([nokymac, "run", str(BENCH_DIR / "http_json/server.nk")], 18991, 500),
            "Python 3.12 (http.server)": measure_http_server(["python3", str(BENCH_DIR / "http_json/server.py")], 18993, 500),
        }

    out = json.dumps(results, indent=2)
    print(out)
    (BENCH_DIR / "results.json").write_text(out + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
