"""Check pinned consumer trees with the candidate compiler, without executing their CI scripts."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from ecosystem import LOCK, require, verify_candidate, verify_pin


def run(*cmd):
    return subprocess.run(cmd, check=True, text=True, stdout=subprocess.PIPE,
                          timeout=90).stdout


NEGATIVE = {
    "examples": {"prompt_injection_demo/attack_nokyma.nk": "NK1001",
                 "prompt_injection_demo/attack_nokyma_escalation.nk": "NK1003"},
    "playground": {"snippets/04_unique_use_after_move.nk": "NK1201",
                   "snippets/05_non_exhaustive_match.nk": "NK1401",
                   "snippets/11_capability_denied.nk": "NK1001"},
}


def check_fixture(cli, path, expected):
    proc = subprocess.run([cli, "check", "--json", path], capture_output=True, text=True, timeout=30)
    data = json.loads(proc.stdout)
    if expected:
        require(proc.returncode == 1 and data["ok"] is False and data["code"] == expected,
                f"{path}: expected {expected}, got {data}")
    else:
        require(proc.returncode == 0 and data["ok"] is True, f"{path}: {data}")


def check_tree(cli, root, name, lock):
    pin = lock["consumers"][name]
    git = ["git", "-C", root]
    require(run(*git, "rev-parse", "HEAD").strip() == pin["commit"], f"{name}: wrong commit")
    require(not run(*git, "status", "--porcelain", "--untracked-files=no"), f"{name}: dirty checkout")
    verify_pin(root, lock, name)
    pattern = "*.nk" if name == "examples" else "snippets/*.nk"
    sources = run(*git, "ls-files", "--", pattern).splitlines()
    require(len(sources) == pin["sources"] and NEGATIVE[name].keys() <= set(sources),
            f"{name}: changed fixture inventory")
    for path in sources:
        require((root / path).resolve().is_relative_to(root.resolve()), "File outside consumer tree")
        check_fixture(cli, root / path, NEGATIVE[name].get(path))
    print(f"{name}: {len(sources)} checked at {pin['commit']}")


def verify_demo(cli, source):
    vm = run(cli, 'run', source)
    with tempfile.TemporaryDirectory() as tmp:
        binary = Path(tmp) / 'demo'
        run(cli, 'build', '--native', '-o', binary, source)
        native = run(binary)
    for result in (vm, native):
        for line in ['9007199254740993', '1000']:
            if line not in result.splitlines():
                raise ValueError(f'{source}: expected {line}, got {result}')


def verify_repair(cli, src):
    """Repair a temporary regression and compare every byte with upstream."""
    original = src.read_bytes()
    broken = original.replace(b'let mut sum =', b'let sum =', 1)
    if broken == original:
        raise ValueError(f'{src}: missing mutable accumulator')
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / src.name
        path.write_bytes(broken)
        plan = json.loads(run(cli, 'check', '--fix', '--dry-run', '--json', path))
        if path.read_bytes() != broken or plan['written']:
            raise ValueError(f'{src}: preview modified source')
        run(cli, 'check', '--fix', '--atomic', '--expect-sha256', plan['source_sha256'], path)
        if path.read_bytes() != original:
            raise ValueError(f'{src}: repair differs from upstream')
        run(cli, 'check', path)


def verify_targets(cli, src, label):
    for target in ("vm", "aot"):
        proc = subprocess.run([cli, "check", "--target", target, "--target-report", src],
                              text=True, capture_output=True, timeout=90)
        data = json.loads(proc.stdout)
        blocked = bool(data["blockers"])
        if proc.returncode != int(blocked) or (blocked and (target == "vm" or label == "playground")):
            raise ValueError(f"{src}: unexpected {target} result {data}")
        directory = Path("target/application-reports")
        directory.mkdir(parents=True, exist_ok=True)
        (directory / f"{label}-{target}.json").write_text(json.dumps(data, indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('examples', type=Path)
    parser.add_argument('playground', type=Path)
    parser.add_argument('--compiler', default='target/debug/nokymac')
    args = parser.parse_args()
    cli = args.compiler
    lock = json.loads(LOCK.read_text())
    version = json.loads(run(cli, "version", "--json"))["version"]
    verify_candidate(Path("."), version, lock)
    print(f"Candidate v{version}, consumer release {lock['published']}")
    check_tree(cli, args.examples, "examples", lock)
    check_tree(cli, args.playground, "playground", lock)
    verify_targets(cli, args.examples / "pet_shop/server.nk", "examples")
    verify_targets(cli, args.playground / "snippets/07_while_lists.nk", "playground")
    verify_repair(cli, args.examples / 'golden_workers/main.nk')
    verify_repair(cli, args.playground / 'snippets/07_while_lists.nk')
    verify_demo(cli, args.examples / 'golden_json/main.nk')
    verify_demo(cli, args.playground / 'snippets/32_json_integers.nk')


if __name__ == '__main__':
    main()
