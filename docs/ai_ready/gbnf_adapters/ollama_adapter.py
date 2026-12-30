#!/usr/bin/env python3
"""Constrained-decoding & nokymac check --json verification adapter for Ollama."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import urllib.request


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate and verify Nokyma code via Ollama")
    ap.add_argument("--url", default="http://127.0.0.1:11434")
    ap.add_argument("--model", default="qwen2.5-coder:7b")
    ap.add_argument("--grammar", default=str(Path(__file__).resolve().parent.parent / "nokyma.gbnf"))
    ap.add_argument("--prompt", required=True)
    args = ap.parse_args()

    gbnf = Path(args.grammar).read_text(encoding="utf-8")
    system_prompt = (
        "Output ONLY valid Nokyma source code conforming strictly to this GBNF grammar:\n\n"
        + gbnf
    )
    payload = {
        "model": args.model,
        "stream": False,
        "options": {"temperature": 0.1},
        "system": system_prompt,
        "prompt": args.prompt,
    }
    req = urllib.request.Request(
        f"{args.url.rstrip('/')}/api/generate",
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    code = data.get("response", "")
    print(code)

    with tempfile.NamedTemporaryFile("w", suffix=".nk", delete=False) as tf:
        tf.write(code)
        tmp_path = tf.name
    res = subprocess.run(["nokymac", "check", "--json", tmp_path], capture_output=True, text=True)
    Path(tmp_path).unlink(missing_ok=True)
    print(res.stdout or res.stderr)
    return res.returncode


if __name__ == "__main__":
    raise SystemExit(main())
