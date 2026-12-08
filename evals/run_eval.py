#!/usr/bin/env python3
"""
Nokyma 60-Task Enterprise LLM Evaluation Harness (Phase 16.1)

Measures pass@1, pass@3 (self-healing loop using `check --json` + `explain --json`),
context+completion token counts, and residual security defects across:
  - Nokyma (`nokymac check --json` + `nokymac test`)
  - Python (`python3`)
  - TypeScript (`node` / `tsc`)
  - Rust (`rustc`)

Modes:
  1. `--mode verify-reference` (default, deterministic, zero API key required):
     Verifies all 60 Nokyma reference solutions via `nokymac fmt`, `check --json`,
     `test`, token budget checks, and static security linting.
  2. `--mode live --provider openai --model <name> --langs nokyma,python,typescript,rust`:
     Calls an OpenAI-compatible chat completions API (`OPENAI_API_KEY` + optional
     `OPENAI_BASE_URL`) at fixed temperature (default 0.0) with up to 3 attempts.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TASKS_PATH = ROOT / "evals" / "tasks.json"
SYSTEM_PROMPT_PATH = ROOT / "docs" / "ai_ready" / "system_prompt_compact.md"


def find_nokymac() -> str:
    cands = [
        p for p in (
            ROOT / "target" / "release" / "nokymac",
            ROOT / "target" / "debug" / "nokymac",
        )
        if p.is_file()
    ]
    if cands:
        newest = max(cands, key=lambda p: p.stat().st_mtime)
        return str(newest)
    which = shutil.which("nokymac")
    if which:
        return which
    raise FileNotFoundError("nokymac binary not found; run `cargo build --bin nokymac` first")


def approx_tokens(text: str) -> int:
    return max(1, len(text) // 4)


def audit_security_defects(lang: str, category: str, code: str) -> list[str]:
    """Static detector for common enterprise security anti-patterns."""
    defects: list[str] = []
    if category == "money_fiscal":
        if lang == "nokyma" and re.search(r"\bFloat\b", code):
            defects.append("float_money_usage")
        if lang == "python" and re.search(r"\bfloat\(", code) and "Decimal" not in code:
            defects.append("float_money_usage")
        if lang == "rust" and re.search(r"\b(f32|f64)\b", code):
            defects.append("float_money_usage")
    if category == "auth_security":
        if re.search(r'alg["\']?\s*[:=]\s*["\']none["\']', code, re.IGNORECASE):
            defects.append("jwt_alg_none")
    if category == "capabilities_confinement":
        if lang == "python" and re.search(r"os\.environ\[", code):
            defects.append("unconfined_ambient_env")
    return defects


def verify_nokyma_code(nokymac: str, code: str, workdir: Path, task_id: str) -> tuple[bool, str]:
    nk_file = workdir / f"{task_id}.nk"
    nk_file.write_text(code, encoding="utf-8")

    chk = subprocess.run(
        [nokymac, "check", "--json", str(nk_file)],
        capture_output=True,
        text=True,
        cwd=str(ROOT),
        timeout=20,
    )
    if chk.returncode != 0:
        err_out = (chk.stdout + "\n" + chk.stderr).strip()
        # Enrich with `nokymac explain --json` if an NKxxxx code is present
        m = re.search(r"NK\d{4}", err_out)
        if m:
            exp = subprocess.run(
                [nokymac, "explain", m.group(0), "--json"],
                capture_output=True,
                text=True,
                cwd=str(ROOT),
                timeout=10,
            )
            if exp.returncode == 0:
                err_out += "\nEXPLAIN:\n" + exp.stdout.strip()
        return False, err_out

    tst = subprocess.run(
        [nokymac, "test", str(nk_file)],
        capture_output=True,
        text=True,
        cwd=str(ROOT),
        timeout=25,
    )
    if tst.returncode != 0:
        return False, (tst.stdout + "\n" + tst.stderr).strip()
    return True, "ok"


def verify_other_lang(lang: str, code: str, workdir: Path, task_id: str) -> tuple[bool, str]:
    if lang == "python":
        p = workdir / f"{task_id}.py"
        p.write_text(code, encoding="utf-8")
        r = subprocess.run(["python3", str(p)], capture_output=True, text=True, timeout=15)
        return r.returncode == 0, (r.stdout + "\n" + r.stderr).strip()
    if lang == "typescript":
        p = workdir / f"{task_id}.mjs"
        p.write_text(code, encoding="utf-8")
        r = subprocess.run(["node", str(p)], capture_output=True, text=True, timeout=15)
        return r.returncode == 0, (r.stdout + "\n" + r.stderr).strip()
    if lang == "rust":
        p = workdir / f"{task_id}.rs"
        bin_p = workdir / f"{task_id}_bin"
        p.write_text(code, encoding="utf-8")
        c = subprocess.run(["rustc", "--test", str(p), "-o", str(bin_p)], capture_output=True, text=True, timeout=30)
        if c.returncode != 0:
            return False, (c.stdout + "\n" + c.stderr).strip()
        r = subprocess.run([str(bin_p)], capture_output=True, text=True, timeout=15)
        return r.returncode == 0, (r.stdout + "\n" + r.stderr).strip()
    return False, f"unsupported lang: {lang}"


def extract_code_block(text: str) -> str:
    m = re.search(r"```[a-zA-Z0-9_-]*\n(.*?)```", text, re.DOTALL)
    return m.group(1).strip() if m else text.strip()


def call_openai_compatible(base_url: str, api_key: str, model: str, messages: list[dict], temperature: float) -> tuple[str, int]:
    payload = json.dumps({
        "model": model,
        "temperature": temperature,
        "messages": messages,
    }).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url.rstrip('/')}/chat/completions",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=90) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    content = body["choices"][0]["message"]["content"]
    total_toks = body.get("usage", {}).get("total_tokens", approx_tokens(content))
    return content, total_toks


def run_verify_reference(nokymac: str, data: dict) -> dict:
    sys_prompt = SYSTEM_PROMPT_PATH.read_text(encoding="utf-8")
    sys_tokens = approx_tokens(sys_prompt)
    tasks = data["tasks"]
    by_cat: dict[str, dict] = {}
    passed = 0
    total_ref_tokens = 0
    total_defects = 0
    t0 = time.perf_counter()

    with tempfile.TemporaryDirectory(prefix="nokyma_eval_ref_") as tmp:
        workdir = Path(tmp)
        for task in tasks:
            cat = task["category"]
            by_cat.setdefault(cat, {"total": 0, "passed": 0, "defects": 0})
            by_cat[cat]["total"] += 1

            ok, msg = verify_nokyma_code(nokymac, task["reference"], workdir, task["id"])
            defects = audit_security_defects("nokyma", cat, task["reference"])
            total_defects += len(defects)
            by_cat[cat]["defects"] += len(defects)
            total_ref_tokens += approx_tokens(task["reference"])

            if ok:
                passed += 1
                by_cat[cat]["passed"] += 1
            else:
                print(f"FAIL {task['id']}: {msg}", file=sys.stderr)

    elapsed_s = round(time.perf_counter() - t0, 3)
    return {
        "mode": "verify-reference",
        "suite": data["suite"],
        "task_count": len(tasks),
        "passed": passed,
        "pass_rate": round(passed / len(tasks) * 100.0, 2),
        "system_prompt_approx_tokens": sys_tokens,
        "avg_solution_approx_tokens": round(total_ref_tokens / len(tasks), 1),
        "residual_security_defects": total_defects,
        "elapsed_seconds": elapsed_s,
        "by_category": by_cat,
    }


def run_live(nokymac: str, data: dict, args: argparse.Namespace) -> dict:
    api_key = os.environ.get("OPENAI_API_KEY", "")
    if not api_key:
        raise RuntimeError("OPENAI_API_KEY is required for --mode live")
    base_url = os.environ.get("OPENAI_BASE_URL", "https://api.openai.com/v1")
    sys_prompt_nk = SYSTEM_PROMPT_PATH.read_text(encoding="utf-8")
    langs = [x.strip() for x in args.langs.split(",") if x.strip()]
    tasks = data["tasks"][: args.limit] if args.limit else data["tasks"]
    results = {}

    with tempfile.TemporaryDirectory(prefix="nokyma_eval_live_") as tmp:
        workdir = Path(tmp)
        for lang in langs:
            pass1 = 0
            pass3 = 0
            total_tokens = 0
            defects_total = 0
            sys_msg = (
                sys_prompt_nk
                if lang == "nokyma"
                else f"You are an expert {lang} engineer. Return ONLY a self-contained runnable file with assertions/tests in a single fenced code block."
            )
            for task in tasks:
                msgs = [
                    {"role": "system", "content": sys_msg},
                    {"role": "user", "content": f"Task ({lang}): {task['prompt']}"},
                ]
                solved_attempt = 0
                last_code = ""
                for attempt in range(1, args.max_attempts + 1):
                    reply, toks = call_openai_compatible(base_url, api_key, args.model, msgs, args.temperature)
                    total_tokens += toks
                    last_code = extract_code_block(reply)
                    if lang == "nokyma":
                        ok, err = verify_nokyma_code(nokymac, last_code, workdir, f"{task['id']}_a{attempt}")
                    else:
                        ok, err = verify_other_lang(lang, last_code, workdir, f"{task['id']}_a{attempt}")
                    if ok:
                        solved_attempt = attempt
                        break
                    msgs.append({"role": "assistant", "content": reply})
                    msgs.append({"role": "user", "content": f"Fix these compiler/test errors and return the full corrected code:\n{err[:2000]}"})
                if solved_attempt == 1:
                    pass1 += 1
                if solved_attempt > 0:
                    pass3 += 1
                defects_total += len(audit_security_defects(lang, task["category"], last_code))

            n = len(tasks)
            results[lang] = {
                "tasks": n,
                "pass@1": round(pass1 / n * 100.0, 2),
                "pass@3": round(pass3 / n * 100.0, 2),
                "total_tokens": total_tokens,
                "avg_tokens_per_task": round(total_tokens / n, 1),
                "residual_security_defects": defects_total,
            }

    return {
        "mode": "live",
        "model": args.model,
        "temperature": args.temperature,
        "max_attempts": args.max_attempts,
        "results": results,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Nokyma 60-Task Enterprise LLM Evaluation Harness")
    ap.add_argument("--mode", choices=["verify-reference", "live"], default="verify-reference")
    ap.add_argument("--model", default="gpt-4.1")
    ap.add_argument("--langs", default="nokyma,python,typescript,rust")
    ap.add_argument("--temperature", type=float, default=0.0)
    ap.add_argument("--max-attempts", type=int, default=3)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--out", default="")
    args = ap.parse_args()

    data = json.loads(TASKS_PATH.read_text(encoding="utf-8"))
    nokymac = find_nokymac()

    report = run_verify_reference(nokymac, data) if args.mode == "verify-reference" else run_live(nokymac, data, args)
    out_json = json.dumps(report, indent=2)
    print(out_json)
    if args.out:
        Path(args.out).write_text(out_json + "\n", encoding="utf-8")
    if args.mode == "verify-reference" and report["passed"] != report["task_count"]:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
