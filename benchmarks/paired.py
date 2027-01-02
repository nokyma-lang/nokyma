"""Paired VM and C AOT samples. Cold wall and entry clocks have different scopes."""
import datetime
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent
CASES = ("tiny", "loops", "json", "maps", "channels")


def fixture(name, smoke):
    """Reuse the actual benchmark bodies without printing inside the entry clock."""
    if name == "tiny":
        return "fn main() -> Int { return 42 }\n", 42
    directory, size = {"loops": ("compute_collatz", 200000), "json": ("json_parse", 20000),
                       "maps": ("map_100k", 100000), "channels": ("workers_pool", 20000)}[name]
    n = 256 if smoke else size
    src = (HERE / directory / "bench.nk").read_text().replace(str(size), str(n))
    src = "".join(line for line in src.splitlines(True) if not line.strip().startswith("print("))
    if name == "loops":
        expected = 0
        for value in range(1, n + 1):
            while value > 1:
                value = value * 3 + 1 if value % 2 else value // 2
                expected += 1
    elif name == "json":
        expected = n * json.loads('{"price_cents":12500}')["price_cents"]
    elif name == "maps":
        expected = n * (n - 1) // 2
    else:
        expected = n * n  # sum of the first n odd integers
    return src, expected


def validate(actual, expected, label):
    if actual != expected:
        raise ValueError(f"{label} returned {actual}, oracle expected {expected}")


def stats(values, percentile):
    return dict(median=statistics.median(values), p95=percentile(sorted(values), 95),
                stddev=statistics.stdev(values) if len(values) > 1 else 0)


def request(probe, command):
    print(command, file=probe.stdin, flush=True)
    line = probe.stdout.readline()
    if not line:
        raise RuntimeError(f"probe stopped during {command}")
    return json.loads(line)


def sample(probe, cli, source, binary, expected, index, counters):
    row = {"ns": {}, "order": ["vm", "native"] if index % 2 == 0 else ["native", "vm"]}
    ns = row["ns"]
    for backend in row["order"]:
        if backend == "vm":
            start = time.perf_counter_ns()
            cold = subprocess.run([cli, "run", "--json", source], capture_output=True,
                                  check=True, timeout=120)
            ns["vm_process"] = time.perf_counter_ns() - start
            validate(int(json.loads(cold.stdout)["result"]), expected, "VM process")
            modes = ["vm", "profile"] if counters else ["vm"]
            # Counterbalance probe order independently of backend order.
            for mode in modes[::-1] if index % 4 in (1, 2) else modes:
                result = request(probe, mode)
                validate(result["result"], expected, mode)
                if mode == "profile":
                    ns["vm_instrumented"] = result["vm_execute"]
                    row["counters"] = result["counters"]
                else:
                    ns["vm_execute"] = result["vm_execute"]
                    ns["vm_setup"] = result["vm_setup"]
        else:
            start = time.perf_counter_ns()
            native = subprocess.run([binary], capture_output=True, check=True, timeout=120)
            ns["native_process"] = time.perf_counter_ns() - start
            validate(int(native.stdout), expected, "native")
            timing, = [s for s in native.stderr.splitlines() if s.startswith(b"execution_ns=")]
            ns["native_execute"] = int(timing.split(b"=")[1])
    return row


def measure(name, args, cli, percentile):
    src, expected = fixture(name, args.smoke)
    rows = []
    with tempfile.TemporaryDirectory() as temp:
        path, binary = Path(temp) / "app.nk", Path(temp) / "native"
        path.write_text(src)
        with subprocess.Popen([cli.parent / "examples/phase_probe", path, binary],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as probe:
            # Discard the entire oracle preflight and all warmups, including build times.
            for i in range(-1-args.warmup, args.runs):
                phases = request(probe, "prepare")
                row = sample(probe, cli, path, binary, expected, i, args.counters)
                if i >= 0:
                    row["ns"].update(phases)
                    rows.append(row)
            probe.stdin.close()
            if probe.wait(timeout=10):
                raise RuntimeError("phase probe failed")
    summary = {k: stats([row["ns"][k] for row in rows], percentile) for k in rows[0]["ns"]}
    result = dict(oracle=expected, source_sha256=hashlib.sha256(src.encode()).hexdigest(),
                  raw=rows, summary_ns=summary)
    if args.counters:
        plain = summary["vm_execute"]["median"]
        result["counter_overhead_pct"] = (100 * (summary["vm_instrumented"]["median"] / plain - 1)
                                          if plain else None)
    return result


def run(args, cli, sha, percentile):
    if args.check_slo:
        raise SystemExit("Run --check-slo separately on the original workloads")
    names = args.workloads.split(",") if args.workloads else CASES
    if not set(names) <= set(CASES):
        raise SystemExit(f"Paired cases are {CASES}")
    cc = os.environ.get("CC", "gcc")
    cli = Path(cli).resolve()
    probe = cli.parent / "examples/phase_probe"
    if not probe.is_file():
        raise SystemExit("Build the phase_probe example with --features bench-counters alongside nokymac")
    data = dict(schema=1, git_sha=sha, arch=platform.machine(), platform=platform.platform(),
                compiler=subprocess.check_output([cc, "--version"], text=True).splitlines()[0],
                nokymac=json.loads(subprocess.check_output([cli, "version", "--json"])),
                timestamp=datetime.datetime.now(datetime.timezone.utc).isoformat(),
                rustc=subprocess.check_output(["rustc", "--version"], text=True).strip(),
                native_flags=os.environ.get("NOKYMA_AOT_CFLAGS", ""),
                native_cpu=os.environ.get("NOKYMA_NATIVE_CPU") == "1",
                profile=cli.parent.name, runs=args.runs, warmup=args.warmup, smoke=args.smoke,
                counters=args.counters, workloads={})
    for name in names:
        result = measure(name, args, cli, percentile)
        data["workloads"][name] = result
        print(name, "entry medians (ns)", *(result["summary_ns"][k]["median"]
                                            for k in ("vm_execute", "native_execute")))
    Path(args.out).write_text(json.dumps(data, indent=2, allow_nan=False) + "\n")
    return 0
