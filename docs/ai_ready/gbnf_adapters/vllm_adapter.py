#!/usr/bin/env python3
"""Constrained-decoding adapter for vLLM (`extra_body.guided_grammar`) + nokymac check."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import urllib.request


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate GBNF-constrained Nokyma via vLLM")
    ap.add_argument("--base-url", default="http://127.0.0.1:8000/v1")
    ap.add_argument("--model", default="Qwen/Qwen2.5-Coder-7B-Instruct")
    ap.add_argument("--api-key", default="EMPTY")
    ap.add_argument("--grammar", default=str(Path(__file__).resolve().parent.parent / "nokyma.gbnf"))
    ap.add_argument("--prompt", required=True)
    args = ap.parse_args()

    gbnf = Path(args.grammar).read_text(encoding="utf-8")
    payload = {
        "model": args.model,
        "temperature": 0.1,
        "max_tokens": 512,
        "messages": [
            {"role": "system", "content": "Output valid Nokyma source code only."},
            {"role": "user", "content": args.prompt},
        ],
        "guided_grammar": gbnf,
    }
    req = urllib.request.Request(
        f"{args.base_url.rstrip('/')}/chat/completions",
        data=json.dumps(payload).encode("utf-8"),
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {args.api_key}",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    code = data["choices"][0]["message"]["content"]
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
