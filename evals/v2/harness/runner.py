#!/usr/bin/env python3
"""CLI runner for Nokyma Phase 25 (Gate C) — Neutral LLM Benchmark v2.

Subcommands:
  verify-arm-budgets   Validate Arm B token-budget parity across all 4 languages (+/-5%).
  verify-reference     Verify all 24+ reference solutions against hidden external oracles
                       across Nokyma, TypeScript, Python, and Rust using real toolchains.
  live                 Execute multi-model, multi-arm, multi-repetition live benchmark
                       recording exact provider API tokens, USD Cost-to-Green, and JSONL logs.
  analyze              Compute pass@1, pass@3, repair-success@3, Cost-to-Green,
                       Time-to-Green, and Context Overhead from JSONL artifact logs.
  blind-prepare        Generate anonymized blind quality review packets from JSONL logs.
  blind-score          Decode completed blind reviews and compute Defect Escape Rate (DER).
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import uuid
from pathlib import Path

EVALS_V2_ROOT = Path(__file__).resolve().parent.parent
if str(EVALS_V2_ROOT) not in sys.path:
    sys.path.insert(0, str(EVALS_V2_ROOT))

from harness.blind_review import prepare_blind_packets, score_blind_reviews  # noqa: E402
from harness.providers import call_provider, infer_provider, load_pricing  # noqa: E402
from harness.telemetry import (  # noqa: E402
    EvalRecord,
    aggregate_metrics,
    append_jsonl,
    audit_static_defects,
    compute_unified_diff,
    load_jsonl,
    utc_now_iso,
)
from harness.verifiers import find_nokymac, verify_solution  # noqa: E402

ALL_LANGS = ("nokyma", "typescript", "python", "rust")
CONTEXTS_DIR = EVALS_V2_ROOT / "contexts"
TASKS_DIR = EVALS_V2_ROOT / "tasks"
MANIFEST_PATH = TASKS_DIR / "manifest.json"


def estimate_piece_tokens(text: str) -> int:
    """Deterministic pre-flight token estimator for Arm B parity validation ONLY.
    Never used for live billing/telemetry (which uses exact provider API usage)."""
    return len(re.findall(r"\w+|[^\w\s]", text))


def check_arm_b_budgets(max_deviation_pct: float = 5.0) -> dict:
    stats: dict[str, dict] = {}
    for lang in ALL_LANGS:
        p = CONTEXTS_DIR / f"arm_b_{lang}.md"
        text = p.read_text(encoding="utf-8")
        stats[lang] = {
            "chars": len(text),
            "words": len(text.split()),
            "pieces": estimate_piece_tokens(text),
        }
    mean_chars = sum(v["chars"] for v in stats.values()) / len(ALL_LANGS)
    mean_pieces = sum(v["pieces"] for v in stats.values()) / len(ALL_LANGS)
    ok = True
    for lang, s in stats.items():
        s["char_deviation_pct"] = round(((s["chars"] - mean_chars) / mean_chars) * 100.0, 2)
        s["piece_deviation_pct"] = round(((s["pieces"] - mean_pieces) / mean_pieces) * 100.0, 2)
        if abs(s["char_deviation_pct"]) > max_deviation_pct or abs(s["piece_deviation_pct"]) > max_deviation_pct:
            ok = False
    return {
        "ok": ok,
        "max_deviation_pct": max_deviation_pct,
        "mean_chars": round(mean_chars, 1),
        "mean_pieces": round(mean_pieces, 1),
        "languages": stats,
    }


def load_manifest() -> dict:
    return json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))


def load_dir_files(directory: Path) -> dict[str, str]:
    if not directory.is_dir():
        return {}
    out: dict[str, str] = {}
    for p in sorted(directory.rglob("*")):
        if p.is_file():
            out[p.relative_to(directory).as_posix()] = p.read_text(encoding="utf-8")
    return out


def parse_multi_file_response(text: str, default_filename: str) -> dict[str, str]:
    """Extract `// FILE: path` or `# FILE: path` fenced blocks from model output."""
    blocks = re.findall(r"```[a-zA-Z0-9_+-]*\n(.*?)```", text, re.DOTALL)
    files: dict[str, str] = {}
    for block in blocks:
        lines = block.splitlines()
        if not lines:
            continue
        m = re.match(r"^\s*(?://|#)\s*FILE:\s*(.+?)\s*$", lines[0])
        if m:
            rel = m.group(1).strip()
            files[rel] = "\n".join(lines[1:]).strip() + "\n"
    if not files and blocks:
        files[default_filename] = blocks[0].strip() + "\n"
    elif not files:
        files[default_filename] = text.strip() + "\n"
    return files


def build_system_prompt(arm: str, language: str) -> str:
    arm_a = (CONTEXTS_DIR / "arm_a_zero.md").read_text(encoding="utf-8").strip()
    if arm == "A":
        return arm_a
    arm_b = (CONTEXTS_DIR / f"arm_b_{language}.md").read_text(encoding="utf-8").strip()
    return f"{arm_a}\n\n---\n\n{arm_b}"


def build_user_prompt(task: dict, task_dir: Path, language: str) -> str:
    neutral_prompt = (task_dir / "prompt.md").read_text(encoding="utf-8").strip()
    expected_files = task["expected_files"][language]
    starter_files = load_dir_files(task_dir / "starter" / language)

    lines = [
        f"Target language: **{language}**",
        f"Required output file path(s): {', '.join(f'`{f}`' for f in expected_files)}",
        "",
        neutral_prompt,
    ]
    if starter_files:
        lines.extend(["", "## Starter Files (modify/fix as required)"])
        for rel, content in starter_files.items():
            lines.extend(["", f"### `{rel}`", "```", content.rstrip(), "```"])
    return "\n".join(lines)


def cmd_verify_arm_budgets(args: argparse.Namespace) -> int:
    report = check_arm_b_budgets(args.max_deviation_pct)
    print(json.dumps(report, indent=2))
    return 0 if report["ok"] else 1


def cmd_verify_reference(args: argparse.Namespace) -> int:
    manifest = load_manifest()
    langs = [x.strip() for x in args.langs.split(",") if x.strip()]
    tasks = manifest["tasks"]
    if args.task:
        tasks = [t for t in tasks if t["id"] == args.task]
    if args.limit > 0:
        tasks = tasks[: args.limit]

    nokymac = find_nokymac() if "nokyma" in langs else None
    results_by_lang: dict[str, dict] = {
        lang: {
            "total": 0,
            "passed": 0,
            "failed_tasks": [],
            "total_oracle_cases": 0,
            "total_verifier_ms": 0.0,
            "static_defects": 0,
        }
        for lang in langs
    }

    for task in tasks:
        task_id = task["id"]
        task_dir = TASKS_DIR / task_id
        for lang in langs:
            ref_files = load_dir_files(task_dir / "reference" / lang)
            if not ref_files:
                raise FileNotFoundError(f"Missing reference files for {task_id}/{lang}")
            vr = verify_solution(lang, task_dir, ref_files, nokymac_bin=nokymac)
            defects = audit_static_defects(lang, task["category"], ref_files)
            bucket = results_by_lang[lang]
            bucket["total"] += 1
            bucket["total_oracle_cases"] += vr.oracle_total
            bucket["total_verifier_ms"] = round(bucket["total_verifier_ms"] + vr.verifier_latency_ms, 2)
            bucket["static_defects"] += len(defects)
            if vr.passed:
                bucket["passed"] += 1
            else:
                bucket["failed_tasks"].append({"task_id": task_id, "error": vr.error_summary[:500]})
                print(f"FAIL [{lang}] {task_id}: {vr.error_summary[:300]}", file=sys.stderr)

    all_ok = all(b["passed"] == b["total"] for b in results_by_lang.values())
    report = {
        "mode": "verify-reference",
        "suite": manifest["suite"],
        "task_count": len(tasks),
        "all_passed": all_ok,
        "by_language": results_by_lang,
    }
    out = json.dumps(report, indent=2)
    print(out)
    if args.out:
        Path(args.out).write_text(out + "\n", encoding="utf-8")
    return 0 if all_ok else 1


def cmd_live(args: argparse.Namespace) -> int:
    manifest = load_manifest()
    pricing = load_pricing(Path(args.pricing_file) if args.pricing_file else None)
    models = [x.strip() for x in args.models.split(",") if x.strip()]
    langs = [x.strip() for x in args.langs.split(",") if x.strip()]
    arms = [x.strip().upper() for x in args.arms.split(",") if x.strip()]
    tasks = manifest["tasks"]
    if args.task:
        wanted = {x.strip() for x in args.task.split(",") if x.strip()}
        tasks = [t for t in tasks if t["id"] in wanted]
    if args.limit > 0:
        tasks = tasks[: args.limit]

    nokymac = find_nokymac() if "nokyma" in langs else None
    run_id = args.run_id or f"gatec-{uuid.uuid4().hex[:10]}"
    out_jsonl = Path(args.out)

    for model in models:
        provider = infer_provider(model)
        for arm in arms:
            max_attempts = args.max_repairs if arm == "C" else 1
            for lang in langs:
                sys_prompt = build_system_prompt(arm, lang)
                overhead_est = estimate_piece_tokens(sys_prompt) - estimate_piece_tokens(
                    (CONTEXTS_DIR / "arm_a_zero.md").read_text(encoding="utf-8")
                )
                for task in tasks:
                    task_id = task["id"]
                    task_dir = TASKS_DIR / task_id
                    starter_files = load_dir_files(task_dir / "starter" / lang)
                    default_file = task["expected_files"][lang][0]
                    user_prompt = build_user_prompt(task, task_dir, lang)

                    for rep in range(1, args.reps + 1):
                        messages = [
                            {"role": "system", "content": sys_prompt},
                            {"role": "user", "content": user_prompt},
                        ]
                        prev_files = dict(starter_files)
                        for attempt in range(1, max_attempts + 1):
                            resp = call_provider(
                                model=model,
                                messages=messages,
                                temperature=args.temperature,
                                provider=provider,
                                pricing=pricing,
                            )
                            raw_parsed = parse_multi_file_response(resp.content, default_file)
                            if attempt > 1 and prev_files:
                                parsed_files = dict(prev_files)
                                parsed_files.update(raw_parsed)
                            else:
                                parsed_files = raw_parsed
                            vr = verify_solution(
                                lang,
                                task_dir,
                                parsed_files,
                                nokymac_bin=nokymac,
                                include_explain=(arm == "C"),
                            )
                            diff_txt = compute_unified_diff(prev_files, parsed_files)
                            defects = audit_static_defects(lang, task["category"], parsed_files)

                            rec = EvalRecord(
                                run_id=run_id,
                                timestamp_utc=utc_now_iso(),
                                task_id=task_id,
                                category=task["category"],
                                language=lang,
                                arm=arm,
                                provider=resp.provider,
                                model_family=resp.model_family,
                                model_requested=resp.model_requested,
                                model_version=resp.model_version,
                                temperature=args.temperature,
                                repetition=rep,
                                attempt=attempt,
                                mode="sample" if attempt == 1 else "repair",
                                prompt_tokens=resp.prompt_tokens,
                                completion_tokens=resp.completion_tokens,
                                cached_tokens=resp.cached_tokens,
                                total_tokens=resp.total_tokens,
                                context_overhead_tokens=max(0, overhead_est),
                                usage_source=resp.usage_source,
                                usd_cost=resp.usd_cost,
                                latency_ms=resp.latency_ms,
                                verifier_latency_ms=round(vr.verifier_latency_ms, 2),
                                tool_calls=vr.tool_calls,
                                passed=vr.passed,
                                compile_ok=vr.compile_ok,
                                typecheck_ok=vr.typecheck_ok,
                                oracle_passed=vr.oracle_passed,
                                oracle_total=vr.oracle_total,
                                per_oracle_results=[
                                    {"name": c.name, "passed": c.passed, "detail": c.detail}
                                    for c in vr.per_oracle_results
                                ],
                                error_summary=vr.error_summary,
                                unified_diff=diff_txt,
                                static_defects=defects,
                                solution_files=parsed_files,
                            )
                            append_jsonl(out_jsonl, rec)
                            prev_files = parsed_files
                            if vr.passed or attempt >= max_attempts:
                                break
                            messages.append({"role": "assistant", "content": resp.content})
                            messages.append({
                                "role": "user",
                                "content": (
                                    "Verification failed. Fix the issues below and return the complete "
                                    "updated source file(s) using the exact `FILE:` fenced format:\n\n"
                                    f"{vr.error_summary}"
                                ),
                            })

    summary = aggregate_metrics(load_jsonl([out_jsonl]))
    print(json.dumps(summary, indent=2))
    return 0


def cmd_analyze(args: argparse.Namespace) -> int:
    paths = [Path(p) for p in args.inputs]
    summary = aggregate_metrics(load_jsonl(paths))
    out = json.dumps(summary, indent=2)
    print(out)
    if args.out:
        Path(args.out).write_text(out + "\n", encoding="utf-8")
    return 0


def cmd_blind_prepare(args: argparse.Namespace) -> int:
    report = prepare_blind_packets(
        [Path(p) for p in args.inputs],
        Path(args.out_dir),
        seed=args.seed,
        max_per_bucket=args.max_per_bucket,
    )
    print(json.dumps(report, indent=2))
    return 0


def cmd_blind_score(args: argparse.Namespace) -> int:
    report = score_blind_reviews(Path(args.reviews), Path(args.blind_key))
    print(json.dumps(report, indent=2))
    return 0


def compute_phase26_delta(nokymac_bin: str | None = None) -> dict[str, Any]:
    """Deterministic offline Phase 26 delta: incremental inspect Context Overhead & MCP auto-fix repair rate."""
    nokymac = nokymac_bin or find_nokymac()

    # 1. Context Overhead delta across multi-file & refactor Nokyma reference tasks AND std/*.nk modules
    target_prefixes = (
        "t01_", "t02_", "t03_", "t04_",
        "t09_", "t10_", "t11_", "t12_",
    )
    repo_root = EVALS_V2_ROOT.parent.parent

    def _measure_group(files: list[Path]) -> dict[str, Any]:
        rows: list[dict[str, Any]] = []
        tot_src = 0
        tot_man = 0
        tot_idx = 0
        for nk_file in files:
            rel = str(nk_file.relative_to(repo_root))
            src = nk_file.read_text(encoding="utf-8")
            src_tok = estimate_piece_tokens(src)
            p_full = subprocess.run(
                [nokymac, "inspect", "--json", rel],
                cwd=str(repo_root),
                capture_output=True,
                text=True,
                check=False,
            )
            if p_full.returncode != 0:
                raise RuntimeError(f"nokymac inspect --json failed on {rel}: {p_full.stderr or p_full.stdout}")
            p_idx = subprocess.run(
                [nokymac, "inspect", "--index", "--json", rel],
                cwd=str(repo_root),
                capture_output=True,
                text=True,
                check=False,
            )
            if p_idx.returncode != 0:
                raise RuntimeError(f"nokymac inspect --index failed on {rel}: {p_idx.stderr or p_idx.stdout}")
            man_tok = estimate_piece_tokens(p_full.stdout.strip())
            idx_tok = estimate_piece_tokens(p_idx.stdout.strip())
            tot_src += src_tok
            tot_man += man_tok
            tot_idx += idx_tok
            rows.append({
                "file": rel,
                "source_tokens": src_tok,
                "full_manifest_tokens": man_tok,
                "index_tokens": idx_tok,
                "reduction_vs_manifest_pct": round((1.0 - (idx_tok / max(1, man_tok))) * 100.0, 2),
                "reduction_vs_source_pct": round((1.0 - (idx_tok / max(1, src_tok))) * 100.0, 2),
            })
        return {
            "files_measured": len(rows),
            "total_source_tokens": tot_src,
            "total_full_manifest_tokens": tot_man,
            "total_index_tokens": tot_idx,
            "reduction_vs_manifest_pct": round((1.0 - (tot_idx / max(1, tot_man))) * 100.0, 2),
            "reduction_vs_source_pct": round((1.0 - (tot_idx / max(1, tot_src))) * 100.0, 2),
            "files": rows,
        }

    eval_files = [
        p for p in sorted(TASKS_DIR.glob("*/reference/nokyma/*.nk"))
        if p.parents[2].name.startswith(target_prefixes)
    ]
    std_files = sorted((repo_root / "std").glob("*.nk"))

    eval_ctx = _measure_group(eval_files)
    std_ctx = _measure_group(std_files)
    reduction_pct = eval_ctx["reduction_vs_manifest_pct"]
    std_reduction_pct = std_ctx["reduction_vs_manifest_pct"]

    # 2. Deterministic MCP fix-it repair-loop delta on top Phase 25 failure modes
    fixit_cases = [
        (
            "immutability_nk1205",
            "NK1205",
            "fn main() -> Int {\n    let counter = 1\n    counter = 2\n    return counter\n}\n",
        ),
        (
            "type_string_nk1001",
            "NK1001",
            "fn main() -> String {\n    let msg: String = 42\n    return msg\n}\n",
        ),
        (
            "type_float_nk1001",
            "NK1001",
            "fn ratio() -> Float {\n    return 7\n}\n",
        ),
        (
            "type_int_nk1001",
            "NK1001",
            "fn whole() -> Int {\n    let n: Int = 3.5\n    return n\n}\n",
        ),
        (
            "typo_var_nk1002",
            "NK1002",
            "fn main() -> Int {\n    let counter = 5\n    return couter\n}\n",
        ),
        (
            "typo_fn_nk1003",
            "NK1003",
            "fn double_val(x: Int) -> Int {\n    return x * 2\n}\nfn main() -> Int {\n    return doble_val(21)\n}\n",
        ),
    ]

    requests: list[str] = []
    for idx, (_, _, src) in enumerate(fixit_cases, start=1):
        requests.append(json.dumps({
            "jsonrpc": "2.0",
            "id": idx * 2 - 1,
            "method": "tools/call",
            "params": {"name": "nokyma_check", "arguments": {"source": src}},
        }))
        requests.append(json.dumps({
            "jsonrpc": "2.0",
            "id": idx * 2,
            "method": "tools/call",
            "params": {"name": "nokyma_apply_fix", "arguments": {"source": src, "auto_fix": True}},
        }))

    mcp_proc = subprocess.run(
        [nokymac, "mcp"],
        input="\n".join(requests) + "\n",
        capture_output=True,
        text=True,
        check=False,
    )
    if mcp_proc.returncode != 0:
        raise RuntimeError(f"nokymac mcp failed: {mcp_proc.stderr}")

    resp_by_id: dict[int, dict[str, Any]] = {}
    for line in mcp_proc.stdout.splitlines():
        line = line.strip()
        if not line:
            continue
        obj = json.loads(line)
        resp_by_id[int(obj["id"])] = obj

    repaired_results: list[dict[str, Any]] = []
    repaired_ok = 0
    for idx, (case_id, expected_code, _) in enumerate(fixit_cases, start=1):
        chk_payload = json.loads(resp_by_id[idx * 2 - 1]["result"]["content"][0]["text"])
        fix_payload = json.loads(resp_by_id[idx * 2]["result"]["content"][0]["text"])
        code_ok = chk_payload.get("code") == expected_code
        applied_ok = bool(fix_payload.get("ok")) and bool(fix_payload.get("applied"))
        if code_ok and applied_ok:
            repaired_ok += 1
        repaired_results.append({
            "case": case_id,
            "expected_code": expected_code,
            "observed_code": chk_payload.get("code"),
            "applicability": (fix_payload.get("fix") or {}).get("applicability"),
            "repaired_in_1_step": code_ok and applied_ok,
        })

    repair_rate_pct = round((repaired_ok / len(fixit_cases)) * 100.0, 2)
    ctx_ok = (reduction_pct >= 50.0) and (std_reduction_pct >= 70.0)
    return {
        "mode": "deterministic_offline_phase26_delta",
        "context_overhead": {
            "evals_v2_tasks": eval_ctx,
            "std_modules": std_ctx,
            "reduction_pct": reduction_pct,
            "threshold_evals_vs_manifest_pct": 50.0,
            "threshold_std_vs_manifest_pct": 70.0,
            "passed": ctx_ok,
        },
        "fixit_repair_loop": {
            "cases_total": len(fixit_cases),
            "repaired_in_1_step": repaired_ok,
            "repair_success_at_1_pct": repair_rate_pct,
            "llm_repair_tokens_required_for_covered": 0,
            "passed": repaired_ok == len(fixit_cases),
            "cases": repaired_results,
        },
        "passed": ctx_ok and (repaired_ok == len(fixit_cases)),
    }


def cmd_verify_phase26_delta(args: argparse.Namespace) -> int:
    report = compute_phase26_delta(args.nokymac or None)
    out = json.dumps(report, indent=2)
    print(out)
    if args.out:
        Path(args.out).write_text(out + "\n", encoding="utf-8")
    return 0 if report["passed"] else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="Nokyma Phase 25 (Gate C) Neutral LLM Benchmark v2")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_arm = sub.add_parser("verify-arm-budgets", help="Verify Arm B token-budget parity across languages")
    p_arm.add_argument("--max-deviation-pct", type=float, default=5.0)
    p_arm.set_defaults(func=cmd_verify_arm_budgets)

    p_ref = sub.add_parser("verify-reference", help="Verify all reference solutions against hidden external oracles")
    p_ref.add_argument("--langs", default="nokyma,typescript,python,rust")
    p_ref.add_argument("--task", default="")
    p_ref.add_argument("--limit", type=int, default=0)
    p_ref.add_argument("--out", default="")
    p_ref.set_defaults(func=cmd_verify_reference)

    p_p26 = sub.add_parser("verify-phase26-delta", help="Measure deterministic Phase 26 context-overhead & MCP fix-it delta")
    p_p26.add_argument("--nokymac", default="")
    p_p26.add_argument("--out", default="")
    p_p26.set_defaults(func=cmd_verify_phase26_delta)

    p_live = sub.add_parser("live", help="Run live multi-model benchmark with exact API usage telemetry")
    p_live.add_argument("--models", required=True, help="Comma-separated models across 3+ families")
    p_live.add_argument("--langs", default="nokyma,typescript,python,rust")
    p_live.add_argument("--arms", default="A,B,C")
    p_live.add_argument("--reps", type=int, default=5)
    p_live.add_argument("--temperature", type=float, default=0.2)
    p_live.add_argument("--max-repairs", type=int, default=3)
    p_live.add_argument("--task", default="")
    p_live.add_argument("--limit", type=int, default=0)
    p_live.add_argument("--pricing-file", default="")
    p_live.add_argument("--run-id", default="")
    p_live.add_argument("--out", required=True, help="Output JSONL artifact path")
    p_live.set_defaults(func=cmd_live)

    p_an = sub.add_parser("analyze", help="Compute benchmark metrics from JSONL artifact logs")
    p_an.add_argument("inputs", nargs="+")
    p_an.add_argument("--out", default="")
    p_an.set_defaults(func=cmd_analyze)

    p_bp = sub.add_parser("blind-prepare", help="Prepare anonymized blind review packets")
    p_bp.add_argument("inputs", nargs="+")
    p_bp.add_argument("--out-dir", required=True)
    p_bp.add_argument("--seed", type=int, default=20261208)
    p_bp.add_argument("--max-per-bucket", type=int, default=0)
    p_bp.set_defaults(func=cmd_blind_prepare)

    p_bs = sub.add_parser("blind-score", help="Score completed blind reviews and compute Defect Escape Rate")
    p_bs.add_argument("--reviews", required=True)
    p_bs.add_argument("--blind-key", required=True)
    p_bs.set_defaults(func=cmd_blind_score)

    args = ap.parse_args()
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
