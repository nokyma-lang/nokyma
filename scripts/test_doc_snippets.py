#!/usr/bin/env python3
"""Executable Documentation Gate (Phase 63 / #261).

Extracts all ```nokyma (and ```nk) fenced code blocks from README.md, README.es.md,
docs/wiki/*.md, docs/api/llms.txt, and docs/ai_ready/system_prompt*.md, and verifies
them with `nokymac check --lang en`.

Supported fence tags after ```nokyma:
  - (none)       : MUST pass `nokymac check`
  - compile-fail : MUST fail `nokymac check` (negative security/type examples)
  - ignore       : explicitly skipped (partial syntax fragments / pseudo-code)
"""

from __future__ import annotations

import argparse
import glob
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

DEFAULT_PATTERNS = [
    "README.md",
    "README.es.md",
    "docs/wiki/*.md",
    "docs/api/llms.txt",
    "docs/ai_ready/system_prompt.md",
    "docs/ai_ready/system_prompt_compact.md",
]

FENCE_OPEN_RE = re.compile(r"^```(?:nokyma|nk)(?:\s+(.*))?$")


def extract_snippets(path: Path) -> list[tuple[int, str, str]]:
    """Returns list of (start_line_1based, mode, code) tuples."""
    snippets: list[tuple[int, str, str]] = []
    lines = path.read_text(encoding="utf-8").splitlines()
    in_block = False
    mode = "check"
    start_line = 0
    buf: list[str] = []

    for idx, line in enumerate(lines, start=1):
        stripped = line.strip()
        if not in_block:
            m = FENCE_OPEN_RE.match(stripped)
            if m:
                tags = (m.group(1) or "").split()
                if "ignore" in tags or "pseudo" in tags or "no-run" in tags:
                    mode = "ignore"
                elif "compile-fail" in tags or "compile_fail" in tags:
                    mode = "compile-fail"
                else:
                    mode = "check"
                in_block = True
                start_line = idx
                buf = []
        else:
            if stripped == "```":
                snippets.append((start_line, mode, "\n".join(buf) + "\n"))
                in_block = False
            else:
                buf.append(line)
    if in_block:
        raise ValueError(f"{path}:{start_line}: unclosed Nokyma example")
    return snippets


def main() -> int:
    parser = argparse.ArgumentParser(description="Compile-check all Nokyma doc snippets.")
    parser.add_argument(
        "--nokymac",
        default="target/debug/nokymac",
        help="Path to nokymac binary (default: target/debug/nokymac)",
    )
    parser.add_argument(
        "files",
        nargs="*",
        help="Optional explicit markdown/text files to check (defaults to core docs/wiki/prompts)",
    )
    args = parser.parse_args()

    nokymac = Path(args.nokymac).resolve()
    if not nokymac.exists():
        print(f"ERROR: nokymac binary not found at {nokymac}", file=sys.stderr)
        return 2

    target_files: list[Path] = []
    if args.files:
        target_files = [Path(f) for f in args.files]
    else:
        seen: set[Path] = set()
        for pat in DEFAULT_PATTERNS:
            for match in sorted(glob.glob(pat)):
                p = Path(match)
                if p.is_file() and p not in seen:
                    seen.add(p)
                    target_files.append(p)

    inventory = json.loads((Path(__file__).resolve().parents[1] / "docs/ecosystem.json").read_text())["wiki_examples"]
    checked = 0
    compile_fail_ok = 0
    ignored = 0
    failures: list[str] = []

    with tempfile.TemporaryDirectory(prefix="nokyma_doc_snippets_") as tmpdir:
        tmp_path = Path(tmpdir)
        for fpath in target_files:
            for position, (line_no, mode, code) in enumerate(extract_snippets(fpath)):
                if mode == "ignore":
                    ignored += 1
                    continue
                snippet_file = tmp_path / f"snippet_{checked + compile_fail_ok}.nk"
                snippet_file.write_text(code, encoding="utf-8")
                proc = subprocess.run(
                    [str(nokymac), "check", "--json", "--lang", "en", str(snippet_file)],
                    capture_output=True,
                    text=True,
                )
                if mode == "check":
                    checked += 1
                    if proc.returncode != 0:
                        err = (proc.stderr or proc.stdout).strip()
                        failures.append(f"{fpath}:{line_no} (expected pass):\n{err}")
                elif mode == "compile-fail":
                    compile_fail_ok += 1
                    expected = None
                    if fpath.parent.name == "wiki" and fpath.stem in inventory:
                        expected = inventory[fpath.stem][position]
                    actual = json.loads(proc.stdout).get("code") if proc.returncode == 1 else None
                    if not actual or (expected and expected != actual):
                        failures.append(f"{fpath}:{line_no}: expected {expected or 'a diagnostic'}, got {actual}")

    if failures:
        print(
            f"FAIL: {len(failures)} executable doc snippet(s) failed "
            f"(checked={checked}, compile-fail={compile_fail_ok}, ignored={ignored}):",
            file=sys.stderr,
        )
        for fail in failures:
            print(f"  - {fail}", file=sys.stderr)
        return 1

    print(
        f"OK: {checked} doc snippet(s) compiled + {compile_fail_ok} compile-fail verified "
        f"({ignored} ignored) across {len(target_files)} doc files."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
