"""Check pinned consumer trees with the candidate compiler, without executing their CI scripts."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile


def run(*cmd):
    return subprocess.run(cmd, check=True, text=True, stdout=subprocess.PIPE,
                          timeout=90).stdout


def verify_pin(root, published):
    for name, template in [
        ('.github/workflows/ci.yml', 'NOKYMA_VERSION: "{tag}"'),
        ('Dockerfile', 'ARG NOKYMA_VERSION={tag}'),
        ('docs/wiki/Home.md', '{tag}'), ('docs/wiki/Inicio-ES.md', '{tag}')
    ]:
        text = (root / name).read_text()
        expected = template.format(tag=published)
        if not re.search(re.escape(expected) + r'(?![\w.-])', text):
            raise ValueError(f'{root / name} must reference {published}')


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
    version = 'v' + json.loads(run(cli, 'version', '--json'))['version']
    if version != json.loads(Path('docs/manifest.json').read_text())['version_tag']:
        raise ValueError('compiler and manifest versions differ')
    # Only update the release pin when verified release artifacts exist.
    published = 'v0.10.0-beta.4'
    print(f'Candidate {version}, consumer release {published}')
    for root in (args.examples, args.playground):
        verify_pin(root, published)
        print(root, run('git', '-C', root, 'rev-parse', 'HEAD').strip())
    for example in ('golden_validation', 'golden_workers', 'golden_crud', 'golden_tx', 'pet_shop'):
        run(cli, 'check', args.examples / example / ('server.nk' if example == 'pet_shop' else 'main.nk'))
    failures = {'04_unique_use_after_move.nk': 'NK1201',
                '05_non_exhaustive_match.nk': 'NK1401',
                '11_capability_denied.nk': 'NK1001'}
    for src in sorted((args.playground / 'snippets').glob('*.nk')):
        code = failures.pop(src.name, None)
        if code is None:
            run(cli, 'check', src)
        else:
            result = subprocess.run([cli, 'check', src], text=True, capture_output=True, timeout=30)
            if result.returncode != 1 or code not in result.stderr:
                raise ValueError(f'{src}: expected {code}, got {result.stderr}')
    if failures:
        raise ValueError(f'Missing negative fixtures: {failures}')
    verify_targets(cli, args.examples / "pet_shop/server.nk", "examples")
    verify_targets(cli, args.playground / "snippets/07_while_lists.nk", "playground")
    verify_repair(cli, args.examples / 'golden_workers/main.nk')
    verify_repair(cli, args.playground / 'snippets/07_while_lists.nk')
    verify_demo(cli, args.examples / 'golden_json/main.nk')
    verify_demo(cli, args.playground / 'snippets/32_json_integers.nk')


if __name__ == '__main__':
    main()
