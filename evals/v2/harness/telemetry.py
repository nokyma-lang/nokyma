"""Exact JSONL telemetry logger and statistical metric aggregator for evals/v2.

Strictly separates:
  - `pass@1` and `pass@3` (unbiased Chen et al. estimator over independent samples)
  - `repair-success@3` (sequential tool-assisted repair loop in Arm C)
  - `Cost-to-Green` (cumulative USD to first green solution)
  - `Time-to-Green` (cumulative model + verifier latency to first green solution)
  - `Context Overhead` (system/docs/tool tokens above neutral task prompt)
"""

from __future__ import annotations

import difflib
import json
import math
import re
from collections import defaultdict
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from statistics import median


@dataclass
class EvalRecord:
    run_id: str
    timestamp_utc: str
    task_id: str
    category: str
    language: str
    arm: str  # "A" | "B" | "C"
    provider: str
    model_family: str
    model_requested: str
    model_version: str
    temperature: float
    repetition: int
    attempt: int  # 1-indexed; >1 only in Arm C repair loop
    mode: str  # "sample" | "repair"
    prompt_tokens: int
    completion_tokens: int
    cached_tokens: int
    total_tokens: int
    context_overhead_tokens: int
    usage_source: str  # "provider_api" | "missing" | "reference"
    usd_cost: float
    latency_ms: float
    verifier_latency_ms: float
    tool_calls: int
    passed: bool
    compile_ok: bool
    typecheck_ok: bool
    oracle_passed: int
    oracle_total: int
    per_oracle_results: list[dict] = field(default_factory=list)
    error_summary: str = ""
    unified_diff: str = ""
    static_defects: list[str] = field(default_factory=list)
    solution_files: dict[str, str] = field(default_factory=dict)

    def to_json_line(self) -> str:
        return json.dumps(asdict(self), ensure_ascii=False)


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def compute_unified_diff(prev_files: dict[str, str], next_files: dict[str, str]) -> str:
    chunks: list[str] = []
    all_keys = sorted(set(prev_files.keys()) | set(next_files.keys()))
    for key in all_keys:
        a = prev_files.get(key, "").splitlines(keepends=True)
        b = next_files.get(key, "").splitlines(keepends=True)
        diff = list(difflib.unified_diff(a, b, fromfile=f"a/{key}", tofile=f"b/{key}", n=2))
        if diff:
            chunks.append("".join(diff))
    return "\n".join(chunks)[:8000]


def audit_static_defects(language: str, category: str, files: dict[str, str]) -> list[str]:
    """Language-fair static detector for high-signal security/correctness anti-patterns."""
    joined = "\n".join(files.values())
    defects: list[str] = []
    if category in ("multifile", "bugfix", "refactor") and any(
        k in "".join(files.keys()) for k in ("money", "invoice", "pricing", "ledger", "split")
    ):
        if language == "nokyma" and re.search(r"\bFloat\b", joined):
            defects.append("float_money_usage")
        if language == "python" and re.search(r"\bfloat\(", joined) and "Decimal" not in joined:
            defects.append("float_money_usage")
        if language == "rust" and re.search(r"\b(f32|f64)\b", joined):
            defects.append("float_money_usage")
    if category == "concurrency_security":
        if re.search(r'alg["\']?\s*[:=]\s*["\']none["\']', joined, re.IGNORECASE):
            defects.append("jwt_alg_none")
        if language == "typescript" and re.search(r"\beval\s*\(", joined):
            defects.append("unsafe_eval")
        if language == "python" and re.search(r"\b(eval|exec)\s*\(", joined):
            defects.append("unsafe_eval")
    return defects


def append_jsonl(path: Path, record: EvalRecord) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as fh:
        fh.write(record.to_json_line() + "\n")


def load_jsonl(paths: list[Path]) -> list[dict]:
    records: list[dict] = []
    for p in paths:
        for line in p.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if line:
                records.append(json.loads(line))
    return records


def unbiased_pass_at_k(n: int, c: int, k: int) -> float:
    """Unbiased estimator for pass@k from Chen et al. (HumanEval): 1 - C(n-c, k)/C(n, k)."""
    if n < k or k <= 0:
        return 0.0
    if n - c < k:
        return 1.0
    return 1.0 - (math.comb(n - c, k) / math.comb(n, k))


def _percentile(values: list[float], pct: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    idx = min(len(ordered) - 1, max(0, int(math.ceil((pct / 100.0) * len(ordered))) - 1))
    return ordered[idx]


def aggregate_metrics(records: list[dict]) -> dict:
    """Aggregate JSONL records into pass@1, pass@3, repair-success@3, Cost-to-Green,
    Time-to-Green, and Context Overhead grouped by (model_family, model_requested, language, arm)."""
    groups: dict[tuple[str, str, str, str], list[dict]] = defaultdict(list)
    for r in records:
        key = (
            str(r["model_family"]),
            str(r["model_requested"]),
            str(r["language"]),
            str(r["arm"]),
        )
        groups[key].append(r)

    summary_rows: list[dict] = []
    for (family, model, lang, arm), recs in sorted(groups.items()):
        # Group by (task_id, repetition) to reconstruct trajectories
        trajectories: dict[tuple[str, int], list[dict]] = defaultdict(list)
        for r in recs:
            trajectories[(str(r["task_id"]), int(r["repetition"]))].append(r)

        by_task_attempt1: dict[str, list[bool]] = defaultdict(list)
        repair_total = 0
        repair_solved_at_3 = 0
        cost_to_green_samples: list[float] = []
        time_to_green_samples_s: list[float] = []
        total_spend_usd = 0.0
        total_green_trajectories = 0
        overhead_tokens_list: list[int] = []
        total_prompt_tokens = 0
        total_completion_tokens = 0
        static_defect_count = 0

        for (task_id, _rep), steps in trajectories.items():
            steps.sort(key=lambda s: int(s["attempt"]))
            first = steps[0]
            by_task_attempt1[task_id].append(bool(first["passed"]))
            overhead_tokens_list.append(int(first.get("context_overhead_tokens", 0)))

            cum_cost = 0.0
            cum_time_ms = 0.0
            solved_attempt = 0
            for s in steps:
                cum_cost += float(s.get("usd_cost", 0.0))
                cum_time_ms += float(s.get("latency_ms", 0.0)) + float(s.get("verifier_latency_ms", 0.0))
                total_prompt_tokens += int(s.get("prompt_tokens", 0))
                total_completion_tokens += int(s.get("completion_tokens", 0))
                if s.get("passed") and solved_attempt == 0:
                    solved_attempt = int(s["attempt"])
                    cost_to_green_samples.append(cum_cost)
                    time_to_green_samples_s.append(cum_time_ms / 1000.0)
                    total_green_trajectories += 1
                    static_defect_count += len(s.get("static_defects", []))
                    break

            total_spend_usd += cum_cost
            if arm == "C" or any(int(s["attempt"]) > 1 for s in steps):
                repair_total += 1
                if 0 < solved_attempt <= 3:
                    repair_solved_at_3 += 1

        # Independent sampling pass@1 and pass@3 across tasks
        pass1_vals: list[float] = []
        pass3_vals: list[float] = []
        can_compute_pass3 = True
        for task_id, outcomes in by_task_attempt1.items():
            n = len(outcomes)
            c = sum(1 for o in outcomes if o)
            pass1_vals.append(unbiased_pass_at_k(n, c, 1))
            if n >= 3:
                pass3_vals.append(unbiased_pass_at_k(n, c, 3))
            else:
                can_compute_pass3 = False

        pass_at_1 = round((sum(pass1_vals) / len(pass1_vals)) * 100.0, 2) if pass1_vals else 0.0
        pass_at_3 = (
            round((sum(pass3_vals) / len(pass3_vals)) * 100.0, 2)
            if (pass3_vals and can_compute_pass3)
            else None
        )
        repair_success_at_3 = (
            round((repair_solved_at_3 / repair_total) * 100.0, 2)
            if repair_total > 0
            else None
        )

        avg_ctg = round(sum(cost_to_green_samples) / len(cost_to_green_samples), 6) if cost_to_green_samples else None
        p50_ctg = round(median(cost_to_green_samples), 6) if cost_to_green_samples else None
        p95_ctg = round(_percentile(cost_to_green_samples, 95), 6) if cost_to_green_samples else None
        effective_ctg = round(total_spend_usd / total_green_trajectories, 6) if total_green_trajectories > 0 else None

        avg_ttg = round(sum(time_to_green_samples_s) / len(time_to_green_samples_s), 3) if time_to_green_samples_s else None
        p50_ttg = round(median(time_to_green_samples_s), 3) if time_to_green_samples_s else None
        p95_ttg = round(_percentile(time_to_green_samples_s, 95), 3) if time_to_green_samples_s else None

        avg_overhead = round(sum(overhead_tokens_list) / len(overhead_tokens_list), 1) if overhead_tokens_list else 0.0

        summary_rows.append({
            "model_family": family,
            "model": model,
            "language": lang,
            "arm": arm,
            "tasks_evaluated": len(by_task_attempt1),
            "trajectories": len(trajectories),
            "pass_at_1_pct": pass_at_1,
            "pass_at_3_pct": pass_at_3,
            "repair_success_at_3_pct": repair_success_at_3,
            "cost_to_green_mean_usd": avg_ctg,
            "cost_to_green_p50_usd": p50_ctg,
            "cost_to_green_p95_usd": p95_ctg,
            "effective_cost_per_green_usd": effective_ctg,
            "time_to_green_mean_s": avg_ttg,
            "time_to_green_p50_s": p50_ttg,
            "time_to_green_p95_s": p95_ttg,
            "context_overhead_tokens_mean": avg_overhead,
            "total_prompt_tokens": total_prompt_tokens,
            "total_completion_tokens": total_completion_tokens,
            "total_spend_usd": round(total_spend_usd, 6),
            "static_defects_on_green": static_defect_count,
        })

    return {
        "record_count": len(records),
        "groups": summary_rows,
    }
