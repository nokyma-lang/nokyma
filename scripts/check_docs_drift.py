#!/usr/bin/env python3
"""
Nokyma Single-Source-of-Truth Manifest & Documentation Drift Detector (Phase 22 — Gate A).

Verifies that:
1. `docs/manifest.json` matches the live output of `nokymac manifest` byte-for-byte,
   and agrees with `Cargo.toml`, `crates/*/Cargo.toml`, and `std/*.nk` on disk.
2. Version strings, primitive counts, `std/*.nk` module counts, workspace crate counts,
   and diagnostic code counts do not drift across `README.md`, `README.es.md`,
   `ROADMAP.md`, `ROADMAP.es.md`, and `docs/` (excluding generated `docs/api/`).
3. Every relative Markdown link in those files resolves to an existing path on disk.
4. Security checklists (`docs/human_ready/security_checklist_v1_1*.md`) are framed as
   internal engineering evidence (explicitly stating no external audit yet) and contain
   no dead `nsjail.cfg` references.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

DOC_FILES_STATIC = [
    ROOT / "README.md",
    ROOT / "README.es.md",
    ROOT / "ROADMAP.md",
    ROOT / "ROADMAP.es.md",
    ROOT / "docs" / "README.md",
    ROOT / "docs" / "README.es.md",
]


def collect_doc_files() -> list[Path]:
    files = list(DOC_FILES_STATIC)
    for sub in ("human_ready", "ai_ready", "wiki"):
        d = ROOT / "docs" / sub
        if d.is_dir():
            files.extend(sorted(d.glob("*.md")))
    return files


def check_manifest(nokymac_bin: str, errors: list[str]) -> dict:
    manifest_path = ROOT / "docs" / "manifest.json"
    if not manifest_path.is_file():
        errors.append("Missing docs/manifest.json (run `nokymac manifest > docs/manifest.json`).")
        return {}

    raw_disk = manifest_path.read_text(encoding="utf-8")
    try:
        manifest = json.loads(raw_disk)
    except json.JSONDecodeError as exc:
        errors.append(f"docs/manifest.json is invalid JSON: {exc}")
        return {}

    proc = subprocess.run(
        [nokymac_bin, "manifest"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        errors.append(f"`{nokymac_bin} manifest` failed (rc={proc.returncode}): {proc.stderr.strip()}")
        return manifest

    if proc.stdout != raw_disk:
        errors.append(
            "docs/manifest.json is out of sync with `nokymac manifest`. "
            "Regenerate with `cargo run --locked -- manifest > docs/manifest.json`."
        )

    # Cross-check Cargo.toml version
    cargo_toml = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m_ver = re.search(r'(?m)^version\s*=\s*"([^"]+)"', cargo_toml)
    if not m_ver:
        errors.append("Could not parse workspace version from Cargo.toml.")
    elif m_ver.group(1) != manifest.get("version"):
        errors.append(
            f"Cargo.toml version ({m_ver.group(1)}) != docs/manifest.json ({manifest.get('version')})."
        )

    # Cross-check workspace crate count on disk
    crates_on_disk = sorted(p.parent.name for p in (ROOT / "crates").glob("*/Cargo.toml"))
    if len(crates_on_disk) != manifest.get("workspace_crates"):
        errors.append(
            f"Workspace crates on disk ({len(crates_on_disk)}) != manifest ({manifest.get('workspace_crates')})."
        )

    # Cross-check std/*.nk modules on disk
    std_on_disk = sorted(f"std/{p.name}" for p in (ROOT / "std").glob("*.nk"))
    if std_on_disk != manifest.get("std_modules"):
        errors.append(
            f"std/*.nk modules on disk ({std_on_disk}) != manifest ({manifest.get('std_modules')})."
        )

    return manifest


def is_historical_line(rel_path: str, line: str) -> bool:
    """Historical milestone rows in ROADMAP / roadmap_and_contributing legitimately cite past releases."""
    if rel_path in (
        "ROADMAP.md",
        "ROADMAP.es.md",
        "docs/human_ready/roadmap_and_contributing.md",
        "docs/human_ready/roadmap_and_contributing.es.md",
    ):
        if re.search(r"\b(Phases?|Fases?)\s+1[–-]4\b|\b(Phases?|Fases?)\s+1[–-]12\b|\b(Phases?|Fases?)\s+11[–-]12\b|\b(Phases?|Fases?)\s+13[–-]16\b", line):
            return True
    return False


def check_counts_and_versions(files: list[Path], manifest: dict, errors: list[str]) -> None:
    ver = manifest["version"]
    ver_tag = manifest["version_tag"]
    prim_total = manifest["stdlib_primitives_total"]
    std_count = manifest["std_modules_count"]
    crates_count = manifest["workspace_crates"]
    diag_count = manifest["diagnostic_codes_count"]

    # 1. README.md and README.es.md <h1> title must match exact version_tag
    for readme_name in ("README.md", "README.es.md"):
        p = ROOT / readme_name
        text = p.read_text(encoding="utf-8")
        m_h1 = re.search(r"<h1[^>]*>(.*?)</h1>", text, re.DOTALL)
        if not m_h1 or ver_tag not in m_h1.group(1):
            errors.append(
                f"{readme_name}: <h1> header must reference `{ver_tag}` (found: {m_h1.group(1).strip() if m_h1 else 'none'})."
            )
        if re.search(r"Nokyma\s+`v1\.0\.x`", text):
            errors.append(f"{readme_name}: stale `Nokyma v1.0.x` reference found.")

    # 2. Scan all docs for drifted counts and stale top-level version headers
    prim_re = re.compile(
        r"\b(\d{2,3})(?:\s+(?:(?:stdlib|enterprise(?:\s+I/O)?)\s+)?(?:primitives|primitivas)|-primitive\b)",
        re.IGNORECASE,
    )
    std_mod_re = re.compile(
        r"\b(\d{1,2})\s+(?:(?:self-hosted|embedded|embebidos)\s+)?(?:módulos\s+(?:\*self-hosted\*\s+|embebidos\s+)?)?`?std/\*\.nk`?(?:\s+(?:modules|módulos))?",
        re.IGNORECASE,
    )
    crate_re = re.compile(
        r"\b(\d{1,2})\s+(?:workspace\s+crates|internal\s+crates|crates\s+internos|crates\s+del\s+workspace)",
        re.IGNORECASE,
    )
    diag_re = re.compile(
        r"\b(\d{2,3})\s+(?:stable\s+diagnostic\s+codes|códigos\s+estables)",
        re.IGNORECASE,
    )
    title_ver_re = re.compile(r"^#\s+.*`v(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?\+?)`")

    for path in files:
        rel = path.relative_to(ROOT).as_posix()
        lines = path.read_text(encoding="utf-8").splitlines()
        for lineno, line in enumerate(lines, start=1):
            if is_historical_line(rel, line):
                continue

            m_title = title_ver_re.match(line)
            if m_title:
                found_v = m_title.group(1).rstrip("+")
                if found_v != ver:
                    errors.append(
                        f"{rel}:{lineno}: heading version `v{m_title.group(1)}` != `{ver_tag}`."
                    )

            for m in prim_re.finditer(line):
                val = int(m.group(1))
                if val != prim_total:
                    errors.append(
                        f"{rel}:{lineno}: primitive count `{val}` != manifest `{prim_total}` ({m.group(0)!r})."
                    )

            for m in std_mod_re.finditer(line):
                val = int(m.group(1))
                if val != std_count:
                    errors.append(
                        f"{rel}:{lineno}: std/*.nk module count `{val}` != manifest `{std_count}` ({m.group(0)!r})."
                    )

            for m in crate_re.finditer(line):
                val = int(m.group(1))
                if val != crates_count:
                    errors.append(
                        f"{rel}:{lineno}: workspace crate count `{val}` != manifest `{crates_count}` ({m.group(0)!r})."
                    )

            for m in diag_re.finditer(line):
                val = int(m.group(1))
                if val != diag_count:
                    errors.append(
                        f"{rel}:{lineno}: diagnostic code count `{val}` != manifest `{diag_count}` ({m.group(0)!r})."
                    )


def check_links(files: list[Path], errors: list[str]) -> None:
    link_re = re.compile(r"(?<!!)\[[^\]]+\]\(([^)]+)\)")
    for path in files:
        rel = path.relative_to(ROOT).as_posix()
        text = path.read_text(encoding="utf-8")
        # Strip fenced code blocks so code examples aren't misread as links
        cleaned_lines = []
        in_fence = False
        for line in text.splitlines():
            if line.strip().startswith("```"):
                in_fence = not in_fence
                cleaned_lines.append("")
                continue
            cleaned_lines.append("" if in_fence else line)

        for lineno, line in enumerate(cleaned_lines, start=1):
            for m in link_re.finditer(line):
                target = m.group(1).strip().split()[0]
                if (
                    target.startswith("http://")
                    or target.startswith("https://")
                    or target.startswith("mailto:")
                    or target.startswith("#")
                ):
                    continue
                target_no_anchor = target.split("#", 1)[0]
                if not target_no_anchor:
                    continue
                resolved = (path.parent / target_no_anchor).resolve()
                if not resolved.exists() and rel.startswith("docs/wiki/") and "/" not in target_no_anchor:
                    wiki_md = (path.parent / f"{target_no_anchor}.md").resolve()
                    if wiki_md.exists():
                        resolved = wiki_md
                if not resolved.exists():
                    errors.append(
                        f"{rel}:{lineno}: broken relative link `{target}` (resolved to {resolved.relative_to(ROOT) if resolved.is_relative_to(ROOT) else resolved})."
                    )


def check_security_framing(errors: list[str]) -> None:
    checks = [
        (
            ROOT / "docs" / "human_ready" / "security_checklist_v1_1.md",
            "external security checklist",
            "no external",
        ),
        (
            ROOT / "docs" / "human_ready" / "security_checklist_v1_1.es.md",
            "seguridad externa",
            "sin auditoría externa",
        ),
    ]
    for path, forbidden_phrase, required_phrase in checks:
        rel = path.relative_to(ROOT).as_posix()
        text = path.read_text(encoding="utf-8")
        low = text.lower()
        if forbidden_phrase in low:
            errors.append(f"{rel}: must not frame checklist as '{forbidden_phrase}'.")
        if required_phrase not in low:
            errors.append(f"{rel}: must explicitly state '{required_phrase}'.")
        if "nsjail.cfg" in low:
            errors.append(f"{rel}: dead reference to `nsjail.cfg` must be removed.")


def check_ai_docs_coherence(manifest: dict | None, errors: list[str]) -> None:
    """Prevent AI-first entry-point docs from drifting behind core language features."""
    for rel in ("llms.txt", "docs/ai_ready/system_prompt_compact.md"):
        p = ROOT / rel
        if not p.is_file():
            errors.append(f"{rel}: missing AI-first entry-point doc.")
            continue
        text = p.read_text(encoding="utf-8")
        for required in ("Result[T, E]", "Option[T]", "borrow mut"):
            if required not in text:
                errors.append(f"{rel}: must document `{required}`.")
        if "DON'T** write bare `Ok(v)` / `Result::Ok(v)`" in text:
            errors.append(f"{rel}: obsolete instruction discouraging `Result::Ok(v)` found.")

    grammar_path = ROOT / "docs" / "ai_ready" / "grammar.ebnf"
    if not grammar_path.is_file():
        errors.append("docs/ai_ready/grammar.ebnf: missing formal grammar.")
    else:
        gtext = grammar_path.read_text(encoding="utf-8")
        for required in ('"borrow" "mut"', '"?"'):
            if required not in gtext:
                errors.append(f"docs/ai_ready/grammar.ebnf: missing grammar production {required}.")

    arch_map = ROOT / "docs" / "ai_ready" / "compiler_architecture_map.md"
    if not arch_map.is_file():
        errors.append("docs/ai_ready/compiler_architecture_map.md: missing compiler architecture map.")
    else:
        atext = arch_map.read_text(encoding="utf-8")
        for m in re.finditer(r"`((?:src|tests)/[A-Za-z0-9_./-]+\.rs)`", atext):
            ref = m.group(1)
            if not (ROOT / ref).is_file():
                errors.append(f"docs/ai_ready/compiler_architecture_map.md: missing referenced path `{ref}`.")

    sys_prompt = ROOT / "docs" / "ai_ready" / "system_prompt.md"
    if not sys_prompt.is_file():
        errors.append("docs/ai_ready/system_prompt.md: missing system prompt.")
    else:
        stext = sys_prompt.read_text(encoding="utf-8")
        for req_mod in ("std/option.nk", "std/a2a.nk", "std/mcp.nk", "std/observability.nk"):
            if req_mod not in stext:
                errors.append(f"docs/ai_ready/system_prompt.md: must list `{req_mod}`.")
        for stale in ("(10 Modules)", "(11 Modules)", "212 Builtin Primitives", "264 Builtin Primitives", "(`VM`, `IR`, `AOT`, `--emit-rust`)"):
            if stale in stext:
                errors.append(f"docs/ai_ready/system_prompt.md: stale reference `{stale}` found.")
        if manifest:
            exp_mods = f"({manifest['std_modules_count']} Modules)"
            exp_prims = f"{manifest['stdlib_primitives_total']} Builtin Primitives"
            if exp_mods not in stext:
                errors.append(f"docs/ai_ready/system_prompt.md: expected `{exp_mods}` matching manifest.")
            if exp_prims not in stext:
                errors.append(f"docs/ai_ready/system_prompt.md: expected `{exp_prims}` matching manifest.")

    compact_prompt = ROOT / "docs" / "ai_ready" / "system_prompt_compact.md"
    if compact_prompt.is_file():
        ctext = compact_prompt.read_text(encoding="utf-8")
        for required in ("std/a2a.nk", "std/mcp.nk", "nokymac ast", "nokymac patch", "wasm"):
            if required not in ctext:
                errors.append(f"docs/ai_ready/system_prompt_compact.md: must document `{required}`.")
        if manifest:
            exp_mod_str = f"{manifest['std_modules_count']} `std/*.nk` modules"
            exp_prim_str = f"{manifest['stdlib_primitives_total']} primitives"
            if exp_mod_str not in ctext:
                errors.append(f"docs/ai_ready/system_prompt_compact.md: expected `{exp_mod_str}`.")
            if exp_prim_str not in ctext:
                errors.append(f"docs/ai_ready/system_prompt_compact.md: expected `{exp_prim_str}`.")

    # Phase 72 (#283): Verify Agent Skill & active prompts match manifest version & A2A 1.0 / MCP 2026-07-28
    skill_path = ROOT / "integrations" / "agent-skill" / "SKILL.md"
    if not skill_path.is_file():
        errors.append("Missing integrations/agent-skill/SKILL.md.")
    else:
        stext = skill_path.read_text(encoding="utf-8")
        if manifest and manifest["version_tag"] not in stext:
            errors.append(
                f"integrations/agent-skill/SKILL.md: must reference current `{manifest['version_tag']}`."
            )
        for required in ("/.well-known/agent-card.json", "2026-07-28", "nokymac perms"):
            if required not in stext:
                errors.append(f"integrations/agent-skill/SKILL.md: must document `{required}`.")

    stale_protocol_markers = [
        ("/.well-known/agent.json", "stale A2A discovery path (use /.well-known/agent-card.json)"),
        ("/a2a/tasks/send", "stale A2A v0.2 task path (use POST /a2a SendMessage)"),
        ("A2A v0.2", "stale A2A protocol version (use A2A 1.0)"),
        ("Edition 2027 LTS", "unsupported pre-1.0 LTS claim"),
    ]
    for rel in (
        "integrations/agent-skill/SKILL.md",
        "docs/ai_ready/system_prompt.md",
        "docs/ai_ready/system_prompt_compact.md",
    ):
        p = ROOT / rel
        if not p.is_file():
            continue
        for lineno, line in enumerate(p.read_text(encoding="utf-8").splitlines(), start=1):
            for marker, reason in stale_protocol_markers:
                if marker in line:
                    errors.append(f"{rel}:{lineno}: found `{marker}` — {reason}.")


def check_backend_compat_matrix(nokymac_bin: str, errors: list[str]) -> None:
    matrix_path = ROOT / "docs" / "ai_ready" / "backend_compatibility_matrix.md"
    if not matrix_path.is_file():
        errors.append(
            "Missing docs/ai_ready/backend_compatibility_matrix.md "
            "(run `cargo run --locked -- backends --markdown > docs/ai_ready/backend_compatibility_matrix.md`)."
        )
        return
    raw_disk = matrix_path.read_text(encoding="utf-8")
    proc = subprocess.run(
        [nokymac_bin, "backends", "--markdown"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        errors.append(f"`{nokymac_bin} backends --markdown` failed (rc={proc.returncode}): {proc.stderr.strip()}")
        return
    if proc.stdout != raw_disk:
        errors.append(
            "docs/ai_ready/backend_compatibility_matrix.md is out of sync with `nokymac backends --markdown`. "
            "Regenerate with `cargo run --locked -- backends --markdown > docs/ai_ready/backend_compatibility_matrix.md`."
        )


def main() -> int:
    parser = argparse.ArgumentParser(description="Check Nokyma manifest and docs drift.")
    parser.add_argument(
        "--nokymac",
        default=str(ROOT / "target" / "debug" / "nokymac"),
        help="Path to compiled nokymac binary.",
    )
    args = parser.parse_args()

    errors: list[str] = []
    manifest = check_manifest(args.nokymac, errors)
    files = collect_doc_files()
    if manifest:
        check_counts_and_versions(files, manifest, errors)
    check_links(files, errors)
    check_security_framing(errors)
    check_ai_docs_coherence(manifest, errors)
    check_backend_compat_matrix(args.nokymac, errors)

    if errors:
        print(f"FAIL: {len(errors)} documentation/manifest drift issue(s) detected:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"OK: docs/manifest.json ({manifest['version_tag']}, "
        f"{manifest['stdlib_primitives_total']} primitives, "
        f"{manifest['std_modules_count']} std/*.nk modules, "
        f"{manifest['workspace_crates']} crates, "
        f"{manifest['diagnostic_codes_count']} diagnostic codes) "
        f"verified across {len(files)} markdown files with 0 broken links."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
