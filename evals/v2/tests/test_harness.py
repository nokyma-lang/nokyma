"""Unit and integration tests for evals/v2 (Phase 25 — Gate C harness)."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

EVALS_V2 = Path(__file__).resolve().parent.parent
if str(EVALS_V2) not in sys.path:
    sys.path.insert(0, str(EVALS_V2))

from harness.blind_review import prepare_blind_packets, score_blind_reviews  # noqa: E402
from harness.providers import compute_usd_cost, infer_provider  # noqa: E402
from harness.runner import (  # noqa: E402
    ALL_LANGS,
    TASKS_DIR,
    check_arm_b_budgets,
    load_dir_files,
    load_manifest,
    parse_multi_file_response,
)
from harness.telemetry import (  # noqa: E402
    EvalRecord,
    aggregate_metrics,
    append_jsonl,
    load_jsonl,
    unbiased_pass_at_k,
    utc_now_iso,
)
from harness.verifiers import verify_solution  # noqa: E402


def test_arm_b_token_budget_parity() -> None:
    report = check_arm_b_budgets(max_deviation_pct=5.0)
    assert report["ok"] is True, f"Arm B budget drift: {report}"
    for lang in ALL_LANGS:
        assert abs(report["languages"][lang]["char_deviation_pct"]) <= 5.0
        assert abs(report["languages"][lang]["piece_deviation_pct"]) <= 5.0


def test_manifest_and_task_structure_integrity() -> None:
    manifest = load_manifest()
    tasks = manifest["tasks"]
    assert len(tasks) >= 24, f"Expected >=24 tasks, got {len(tasks)}"
    categories = {t["category"] for t in tasks}
    assert categories == {
        "multifile",
        "bugfix",
        "refactor",
        "error_handling",
        "validation",
        "concurrency_security",
    }
    for t in tasks:
        tdir = TASKS_DIR / t["id"]
        assert (tdir / "prompt.md").is_file()
        for lang in ALL_LANGS:
            assert load_dir_files(tdir / "reference" / lang), f"missing ref {t['id']}/{lang}"
            assert load_dir_files(tdir / "oracles" / lang), f"missing oracle {t['id']}/{lang}"
            if t["has_starter"]:
                assert load_dir_files(tdir / "starter" / lang), f"missing starter {t['id']}/{lang}"


def test_bugfix_starters_fail_hidden_oracles() -> None:
    """Anti-false-positive check: buggy starter code MUST fail the hidden oracle."""
    tdir = TASKS_DIR / "t05_bugfix_penny_split"
    for lang in ALL_LANGS:
        starter = load_dir_files(tdir / "starter" / lang)
        res = verify_solution(lang, tdir, starter)
        assert res.passed is False, f"Buggy starter for {lang} unexpectedly passed oracle!"


def test_path_traversal_rejected_in_verifiers() -> None:
    tdir = TASKS_DIR / "t05_bugfix_penny_split"
    res = verify_solution("python", tdir, {"../escape.py": "x = 1\n"})
    assert res.passed is False
    assert "unsafe relative file path" in res.error_summary


def test_unbiased_pass_at_k_math() -> None:
    assert unbiased_pass_at_k(5, 0, 1) == 0.0
    assert unbiased_pass_at_k(5, 5, 3) == 1.0
    # n=5, c=2, k=3 -> 1 - C(3,3)/C(5,3) = 1 - 1/10 = 0.9
    assert pytest.approx(unbiased_pass_at_k(5, 2, 3), rel=1e-6) == 0.9
    # n=5, c=1, k=1 -> 0.2
    assert pytest.approx(unbiased_pass_at_k(5, 1, 1), rel=1e-6) == 0.2


def test_provider_pricing_and_inference() -> None:
    assert infer_provider("gpt-4.1") == "openai"
    assert infer_provider("claude-sonnet-4-20250514") == "anthropic"
    assert infer_provider("gemini-2.5-pro") == "google"
    # gpt-4.1: input $2/1M, cached $0.50/1M, output $8/1M
    cost = compute_usd_cost("gpt-4.1-2025-04-14", prompt_tokens=1000, completion_tokens=500, cached_tokens=200)
    expected = (800 / 1e6) * 2.0 + (200 / 1e6) * 0.5 + (500 / 1e6) * 8.0
    assert pytest.approx(cost, rel=1e-6) == expected


def test_telemetry_aggregation_separates_pass_k_and_repair(tmp_path: Path) -> None:
    log_path = tmp_path / "run.jsonl"
    # 5 repetitions on Arm C:
    # rep 1: passes on attempt 1
    # rep 2: fails attempt 1, passes attempt 2 (repair)
    # rep 3: fails attempt 1, fails attempt 2, passes attempt 3 (repair)
    # rep 4..5: fail all 3 attempts
    trajectories = [
        (1, [(1, True, 0.01, 500.0)]),
        (2, [(1, False, 0.01, 500.0), (2, True, 0.015, 600.0)]),
        (3, [(1, False, 0.01, 500.0), (2, False, 0.015, 600.0), (3, True, 0.02, 700.0)]),
        (4, [(1, False, 0.01, 500.0), (2, False, 0.015, 600.0), (3, False, 0.02, 700.0)]),
        (5, [(1, False, 0.01, 500.0), (2, False, 0.015, 600.0), (3, False, 0.02, 700.0)]),
    ]
    for rep, steps in trajectories:
        for attempt, ok, cost, lat in steps:
            append_jsonl(
                log_path,
                EvalRecord(
                    run_id="test-run",
                    timestamp_utc=utc_now_iso(),
                    task_id="t01_multifile_invoice",
                    category="multifile",
                    language="nokyma",
                    arm="C",
                    provider="openai",
                    model_family="openai",
                    model_requested="gpt-4.1",
                    model_version="gpt-4.1-2025-04-14",
                    temperature=0.2,
                    repetition=rep,
                    attempt=attempt,
                    mode="sample" if attempt == 1 else "repair",
                    prompt_tokens=1000,
                    completion_tokens=300,
                    cached_tokens=0,
                    total_tokens=1300,
                    context_overhead_tokens=650,
                    usage_source="provider_api",
                    usd_cost=cost,
                    latency_ms=lat,
                    verifier_latency_ms=100.0,
                    tool_calls=2,
                    passed=ok,
                    compile_ok=True,
                    typecheck_ok=True,
                    oracle_passed=2 if ok else 0,
                    oracle_total=2,
                    solution_files={"money.nk": "fn add_cents(a: Int, b: Int) -> Int { return a + b }\n"},
                ),
            )

    summary = aggregate_metrics(load_jsonl([log_path]))
    assert len(summary["groups"]) == 1
    g = summary["groups"][0]
    # Attempt-1 successes: 1 of 5 => pass@1 = 20%, pass@3 = 1 - C(4,3)/C(5,3) = 60%
    assert g["pass_at_1_pct"] == 20.0
    assert g["pass_at_3_pct"] == 60.0
    # Repair-success@3: 3 of 5 trajectories solved within 3 attempts = 60%
    assert g["repair_success_at_3_pct"] == 60.0
    # Cost-to-Green on solved trajectories: (0.01 + 0.025 + 0.045) / 3 = 0.026667
    assert pytest.approx(g["cost_to_green_mean_usd"], rel=1e-4) == (0.01 + 0.025 + 0.045) / 3.0
    assert g["context_overhead_tokens_mean"] == 650.0


def test_blind_review_prepare_and_defect_escape_rate(tmp_path: Path) -> None:
    log_path = tmp_path / "sweep.jsonl"
    for idx, lang in enumerate(("nokyma", "nokyma", "python", "python"), start=1):
        append_jsonl(
            log_path,
            EvalRecord(
                run_id="r1",
                timestamp_utc=utc_now_iso(),
                task_id="t01_multifile_invoice",
                category="multifile",
                language=lang,
                arm="B",
                provider="openai",
                model_family="openai",
                model_requested="gpt-4.1",
                model_version="gpt-4.1",
                temperature=0.2,
                repetition=idx,
                attempt=1,
                mode="sample",
                prompt_tokens=900,
                completion_tokens=200,
                cached_tokens=0,
                total_tokens=1100,
                context_overhead_tokens=600,
                usage_source="provider_api",
                usd_cost=0.005,
                latency_ms=400.0,
                verifier_latency_ms=50.0,
                tool_calls=2,
                passed=True,
                compile_ok=True,
                typecheck_ok=True,
                oracle_passed=2,
                oracle_total=2,
                solution_files={"a.txt": f"solution {idx}\n"},
            ),
        )

    out_dir = tmp_path / "blind"
    prep = prepare_blind_packets([log_path], out_dir, seed=42)
    assert prep["packets_created"] == 4

    key = json.loads((out_dir / "blind_key.secret.json").read_text(encoding="utf-8"))["submissions"]
    template = json.loads((out_dir / "review_sheet_template.json").read_text(encoding="utf-8"))
    for row in template:
        lang = key[row["submission_id"]]["language"]
        row["reviewer_id"] = "rev_1"
        row["readability"] = 5 if lang == "nokyma" else 4
        row["maintainability"] = 4
        row["error_handling"] = 5 if lang == "nokyma" else 3
        if lang == "python":
            row["residual_defects_count"] = 1
            row["max_defect_severity"] = "major"
        else:
            row["residual_defects_count"] = 0
            row["max_defect_severity"] = "none"

    completed = out_dir / "completed.json"
    completed.write_text(json.dumps(template), encoding="utf-8")
    scored = score_blind_reviews(completed, out_dir / "blind_key.secret.json")
    by_lang = {r["language"]: r for r in scored["by_language_and_family"]}
    assert by_lang["nokyma"]["defect_escape_rate_pct"] == 0.0
    assert by_lang["python"]["defect_escape_rate_pct"] == 100.0


def test_parse_multi_file_response() -> None:
    raw = (
        "Here is the solution:\n"
        "```nokyma\n// FILE: money.nk\nfn add_cents(a: Int, b: Int) -> Int { return a + b }\n```\n"
        "```nokyma\n// FILE: invoice.nk\nimport \"money.nk\"\n```\n"
    )
    parsed = parse_multi_file_response(raw, "fallback.nk")
    assert set(parsed.keys()) == {"money.nk", "invoice.nk"}
    assert "add_cents" in parsed["money.nk"]


def test_phase26_delta_context_and_fixits() -> None:
    from harness.runner import compute_phase26_delta

    report = compute_phase26_delta()
    assert report["passed"] is True
    assert report["context_overhead"]["reduction_pct"] >= 50.0
    assert report["fixit_repair_loop"]["repair_success_at_1_pct"] == 100.0
    assert report["fixit_repair_loop"]["llm_repair_tokens_required_for_covered"] == 0
