"""Blind quality review workflow & Defect Escape Rate (DER) calculator (Issue #89).

Anonymizes green-on-oracle submissions by stripping model, provider, arm, and
ordering metadata into opaque `SUB-XXXX` packets so reviewers score:
  1. Readability (1..5)
  2. Maintainability (1..5)
  3. Error Handling (1..5)
  4. Residual Defects (count + max severity: none | minor | major | critical)

Defect Escape Rate (DER) = fraction of oracle-passing solutions that still carry
at least one `major` or `critical` residual defect upon blind human/expert review.
"""

from __future__ import annotations

import json
import random
from collections import defaultdict
from pathlib import Path


def prepare_blind_packets(
    jsonl_paths: list[Path],
    out_dir: Path,
    seed: int = 20261208,
    max_per_bucket: int = 0,
) -> dict:
    """Extract oracle-passing solutions into shuffled anonymized review packets."""
    candidates: list[dict] = []
    for p in jsonl_paths:
        for line in p.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            rec = json.loads(line)
            if rec.get("passed") and rec.get("solution_files"):
                candidates.append(rec)

    rng = random.Random(seed)
    rng.shuffle(candidates)

    if max_per_bucket > 0:
        kept: list[dict] = []
        counts: dict[tuple[str, str], int] = defaultdict(int)
        for rec in candidates:
            bucket = (str(rec["language"]), str(rec["model_family"]))
            if counts[bucket] < max_per_bucket:
                counts[bucket] += 1
                kept.append(rec)
        candidates = kept

    out_dir.mkdir(parents=True, exist_ok=True)
    packets_dir = out_dir / "packets"
    packets_dir.mkdir(parents=True, exist_ok=True)

    blind_key: dict[str, dict] = {}
    review_template: list[dict] = []

    for idx, rec in enumerate(candidates, start=1):
        sub_id = f"SUB-{idx:04d}"
        blind_key[sub_id] = {
            "task_id": rec["task_id"],
            "category": rec["category"],
            "language": rec["language"],
            "arm": rec["arm"],
            "model_family": rec["model_family"],
            "model_requested": rec["model_requested"],
            "model_version": rec["model_version"],
            "repetition": rec["repetition"],
            "attempt": rec["attempt"],
        }
        packet_lines = [
            f"# Blind Review Packet `{sub_id}`",
            "",
            f"- **Task ID**: `{rec['task_id']}`",
            f"- **Language**: `{rec['language']}`",
            "- **Oracle Status**: `PASS` (all hidden external oracle assertions passed)",
            "",
            "## Submitted Source Files",
        ]
        for fname, content in sorted(rec["solution_files"].items()):
            packet_lines.extend(["", f"### `{fname}`", "```", content.rstrip(), "```"])
        (packets_dir / f"{sub_id}.md").write_text("\n".join(packet_lines) + "\n", encoding="utf-8")

        review_template.append({
            "submission_id": sub_id,
            "reviewer_id": "",
            "readability": None,
            "maintainability": None,
            "error_handling": None,
            "residual_defects_count": 0,
            "max_defect_severity": "none",  # none | minor | major | critical
            "notes": "",
        })

    (out_dir / "blind_key.secret.json").write_text(
        json.dumps({"seed": seed, "submissions": blind_key}, indent=2) + "\n",
        encoding="utf-8",
    )
    (out_dir / "review_sheet_template.json").write_text(
        json.dumps(review_template, indent=2) + "\n",
        encoding="utf-8",
    )
    return {
        "packets_created": len(candidates),
        "out_dir": str(out_dir),
    }


def score_blind_reviews(reviews_path: Path, blind_key_path: Path) -> dict:
    """Decode completed blind reviews and compute Defect Escape Rate (DER) & rubric averages."""
    reviews = json.loads(reviews_path.read_text(encoding="utf-8"))
    key_data = json.loads(blind_key_path.read_text(encoding="utf-8"))["submissions"]

    buckets: dict[tuple[str, str], list[dict]] = defaultdict(list)
    for r in reviews:
        sub_id = r["submission_id"]
        if sub_id not in key_data:
            raise ValueError(f"Unknown submission_id in review sheet: {sub_id!r}")
        meta = key_data[sub_id]
        for dim in ("readability", "maintainability", "error_handling"):
            val = r.get(dim)
            if not isinstance(val, (int, float)) or not (1 <= val <= 5):
                raise ValueError(f"{sub_id}: rubric score `{dim}` must be in 1..5, got {val!r}")
        sev = str(r.get("max_defect_severity", "none")).lower()
        if sev not in ("none", "minor", "major", "critical"):
            raise ValueError(f"{sub_id}: invalid max_defect_severity {sev!r}")
        buckets[(meta["language"], meta["model_family"])].append({**r, **meta})

    rows: list[dict] = []
    for (lang, family), items in sorted(buckets.items()):
        n = len(items)
        escaped = sum(
            1
            for it in items
            if str(it.get("max_defect_severity", "none")).lower() in ("major", "critical")
            and int(it.get("residual_defects_count", 0)) > 0
        )
        rows.append({
            "language": lang,
            "model_family": family,
            "reviewed_green_solutions": n,
            "readability_mean": round(sum(float(i["readability"]) for i in items) / n, 2),
            "maintainability_mean": round(sum(float(i["maintainability"]) for i in items) / n, 2),
            "error_handling_mean": round(sum(float(i["error_handling"]) for i in items) / n, 2),
            "total_residual_defects": sum(int(i.get("residual_defects_count", 0)) for i in items),
            "escaped_major_or_critical": escaped,
            "defect_escape_rate_pct": round((escaped / n) * 100.0, 2),
        })

    return {
        "reviewed_total": sum(r["reviewed_green_solutions"] for r in rows),
        "by_language_and_family": rows,
    }
