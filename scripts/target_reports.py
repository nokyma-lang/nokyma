"""Snapshot reachable blockers. Run from repository root after cargo build --locked."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

BIN = Path("target/debug/nokymac")
OUT = Path("target/application-reports")
BASE = Path("tests/fixtures/target-reports.json")
APPS = [f"tests/fixtures/pet_shop/{name}.nk" for name in
        ("server", "create_pet", "e2e_verify", "enterprise_v1", "outbox_relay")]
APPS += [f"benchmarks/{name}/server.nk" for name in ("http_json", "fullstack_http_pg")]


def report(path, target="aot"):
    args = [BIN, "check", "--target", target, "--target-report", path]
    result = subprocess.run(args, capture_output=True)
    data = json.loads(result.stdout)
    assert result.returncode == int(bool(data["blockers"])), (path, data)
    assert all(data[k] == "not_checked" for k in ("link", "execution", "semantic_parity"))
    for entry in data["blockers"] + data["unknown_calls"]:
        source = Path(entry["file"]).read_bytes()
        assert entry["path"][0] in data["roots"]
        assert entry["spans"]
        for a, b in entry["spans"]:
            assert 0 <= a < b <= len(source)
            if entry["code"] == "NK2602" and entry["span_kind"] == "callee_tokens":
                assert source[a:b].decode() == entry["item"]
    return data


def controls(root):
    path = root / "main.nk"
    lib = root / "helper.nk"
    lib.write_text('fn unused() -> String { return str_trim(" 🚀 ") }\n')
    path.write_text('import "helper.nk"\nfn main() -> Int { return 1 }\n')
    assert report(path, "wasm")["declared_support"] == "supported"
    path.write_text('import "helper.nk"\nfn main() -> String { return unused() }\n')
    hit, = report(path, "wasm")["blockers"]
    assert hit["path"] == ["main", "unused"] and Path(hit["file"]) == lib
    path.write_text('fn recur() -> String { return str_trim(recur()) }\n'
                    'fn main() -> String { return recur() }\n')
    hit, = report(path, "wasm")["blockers"]
    assert hit["path"] == ["main", "recur"]
    path.write_text('fn apply(f: Fn(Int) -> Int, x: Int) -> Int { return f(x) }\n'
                    'fn main() -> Int { let add = (n: Int) => n + 1\n return apply(add, 41) }\n')
    uncertain = report(path)
    assert uncertain["declared_support"] == "unknown" and uncertain["unknown_calls"]
    assert len(report(path, "rust")["blockers"]) == 2


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    current = {}
    for path in APPS:
        assert report(path, "vm")["declared_support"] != "blocked"
        data = report(path)
        assert data == report(path)
        raw = json.dumps(data, sort_keys=True, indent=2) + "\n"
        (OUT / (path.replace("/", "-") + ".json")).write_text(raw)
        items = sorted({b["item"] for b in data["blockers"]})
        current[path] = dict(items=items, sites=len(data["blockers"]),
                             sha256=hashlib.sha256(raw.encode()).hexdigest())
        print(path, len(items), len(data["blockers"]))
    if "--update" in sys.argv:
        BASE.write_text(json.dumps(current, indent=2) + "\n")
    expected = json.loads(BASE.read_text())
    previous = expected
    if "--base" in sys.argv:
        revision = sys.argv[sys.argv.index("--base") + 1]
        baseline = subprocess.run(["git", "show", f"{revision}:{BASE}"], capture_output=True)
        if baseline.returncode == 0:
            previous = json.loads(baseline.stdout)
    delta = {}
    for path, state in current.items():
        old = previous.get(path, {"items": [], "sites": 0})
        before, after = set(old["items"]), set(state["items"])
        delta[path] = dict(added=sorted(after-before), removed=sorted(before-after),
                           sites=state["sites"]-old["sites"],
                           changed=state != old)
    (OUT / "delta.json").write_text(json.dumps(delta, indent=2) + "\n")
    assert current == expected, delta
    with tempfile.TemporaryDirectory() as directory:
        controls(Path(directory))


if __name__ == "__main__":
    main()
