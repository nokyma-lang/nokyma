"""Measure the trusted HTTP application on Linux. No implicit backend fallback."""
import argparse
import hashlib
import http.client
import json
import os
from pathlib import Path
import platform
import select
import statistics
import subprocess
import tempfile
import time

from run_benchmarks import get_git_sha

CLI = Path("target/release/nokymac")
PROBE = Path("target/release/examples/phase_probe")
SOURCE = Path("benchmarks/http_json/server.nk")
CLOCK = time.perf_counter_ns


def target(backend):
    proc = subprocess.run([CLI, "check", "--target", backend, "--target-report", SOURCE],
                          capture_output=True, timeout=30)
    report = json.loads(proc.stdout)
    expected = {"vm": "bytecode_vm", "aot": "c_aot"}[backend]
    if report["schema"] != 1 or report["target"] != expected or report["unknown_calls"]:
        raise ValueError(report)
    blockers = [(b["code"], b["item"]) for b in report["blockers"]]
    if (proc.returncode, report["declared_support"], blockers) == (0, "supported", []):
        return report
    if backend == "aot" and (proc.returncode, report["declared_support"], blockers) == (
            1, "blocked", [("NK2602", "http_accept_req")]):
        return report
    raise ValueError(report)


def isolated(source):
    for old, new in [('127.0.0.1:18991', '127.0.0.1:0'),
                     ('print("READY")', 'print("READY " + http_listener_addr(srv))')]:
        if source.count(old) != 1:
            raise ValueError(f"review fixture isolation for {old}")
        source = source.replace(old, new)
    return source


def command(engine, source, binary, grant):
    env = os.environ.copy()
    env.pop("NOKYMA_ALLOW_NET", None)
    if engine == "vm":
        return [CLI, "run", *(["--allow-net", grant] if grant else []), source], env
    if grant:
        env["NOKYMA_ALLOW_NET"] = grant
    return [binary], env


def check_denials(engine, source, binary):
    for grant in (None, "127.0.0.1:1"):
        cmd, env = command(engine, source, binary, grant)
        proc = subprocess.run(cmd, env=env, capture_output=True, timeout=10)
        diagnostic = proc.stderr + proc.stdout
        expected = b"NetCap" if not grant or engine == "vm" else b"http_listen failed"
        if proc.returncode <= 0 or b"READY" in diagnostic or expected not in diagnostic:
            raise RuntimeError(f"expected policy denial: {diagnostic!r}")


def ready(proc):
    deadline = time.monotonic() + 10
    output = b""
    while len(output) < 8192:
        if not select.select([proc.stdout], [], [], max(0, deadline - time.monotonic()))[0]:
            raise TimeoutError("server readiness")
        chunk = os.read(proc.stdout.fileno(), 4096)
        if not chunk:
            break
        output += chunk
        for line in output.split(b"\n")[:-1]:
            if line.startswith(b"READY 127.0.0.1:"):
                port = int(line.rsplit(b":", 1)[1])
                if 0 < port <= 65535:
                    return port
    raise RuntimeError(f"invalid readiness: {output!r}")


def verify(status, headers, body, seq):
    expected = json.dumps({"ok": True, "seq": seq}, separators=(",", ":")).encode()
    required = {"content-type": "application/json", "content-length": str(len(expected)),
                "x-content-type-options": "nosniff", "connection": "close"}
    if status != 200 or body != expected or any(
            [v for k, v in headers if k.lower() == key] != [value]
            for key, value in required.items()):
        raise ValueError((seq, status, headers, body))


def request(port, seq, stop=False):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        method, path, body = ("GET", "/__stop", None) if stop else (
            ("GET", "/items", None) if seq % 2 else ("POST", "/items", b'{"value":42}'))
        start = CLOCK()
        conn.request(method, path, body, {"Connection": "close", "Content-Type": "application/json"})
        response = conn.getresponse()
        data = response.read(4096)
        elapsed = CLOCK() - start
        verify(response.status, response.getheaders(), data, seq)
        return elapsed
    finally:
        conn.close()


def run_server(engine, source, binary, count):
    cmd, env = command(engine, source, binary, "127.0.0.1:*")
    start = CLOCK()
    with subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE) as proc:
        try:
            port = ready(proc)
            startup = CLOCK() - start
            samples = [request(port, i) for i in range(1, count + 1)]
            stop = CLOCK()
            request(port, count, stop=True)
            if proc.wait(timeout=10) != 0:
                raise RuntimeError(f"{engine} shutdown failed")
            return {"startup": startup, "requests": samples, "stop_to_exit": CLOCK() - stop}
        finally:
            if proc.poll() is None:
                proc.kill()


def measure(runs, count, require_native):
    reports = {key: target(key) for key in ("vm", "aot")}
    native = reports["aot"]["declared_support"] == "supported"
    if require_native and not native:
        raise RuntimeError("native HTTP blocked by http_accept_req (#304)")
    engines = ["vm", "native"] if native else ["vm"]
    rows = []
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "server.nk"
        binary = Path(directory) / "server"
        source.write_text(isolated(SOURCE.read_text()))
        for i in range(runs):
            order = engines if i % 2 == 0 else engines[::-1]
            row = {"order": order, "ns": {}}
            for engine in order:
                prep = subprocess.run([PROBE, source, binary], input=f"prepare-http-{engine}\n",
                                      text=True, stdout=subprocess.PIPE, check=True, timeout=120)
                row["ns"].update(json.loads(prep.stdout))
                if i == 0:
                    check_denials(engine, source, binary)
                row["ns"][engine] = run_server(engine, source, binary, count)
            rows.append(row)
    medians = {engine: statistics.median(t for row in rows for t in row["ns"][engine]["requests"])
               for engine in engines}
    return {"commit": get_git_sha(), "arch": platform.machine(), "targets": reports,
            "source_sha256": hashlib.sha256(SOURCE.read_bytes()).hexdigest(),
            "request_median_ns": medians, "raw": rows}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--requests", type=int, default=100)
    parser.add_argument("--require-native", action="store_true")
    args = parser.parse_args()
    if args.runs < 1 or args.requests < 2:
        parser.error("need at least one run and both request methods")
    result = measure(args.runs, args.requests, args.require_native)
    Path("target/http-application.json").write_text(json.dumps(result, indent=2) + "\n")
    print("AOT:", result["targets"]["aot"]["declared_support"], result["request_median_ns"])
