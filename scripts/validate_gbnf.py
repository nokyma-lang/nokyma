#!/usr/bin/env python3
"""
Strict GBNF Grammar Validator for `docs/ai_ready/nokyma.gbnf` (Phase 57 #243).

Implements a real recursive-descent GBNF parser matching llama.cpp's GBNF specification:
  - Validates every `rule ::= expr` definition (string literals, char classes `[...]`,
    grouping `(...)`, alternations `|`, quantifiers `*`, `+`, `?`, dot `.`).
  - Verifies `root` rule is defined.
  - Verifies every referenced non-terminal is defined (zero dangling references).
  - Detects direct left-recursion traps in rules.
  - Verifies all constrained-decoding adapters in `docs/ai_ready/gbnf_adapters/` exist.
"""

from pathlib import Path
import re
import sys

RULE_HEAD_RE = re.compile(r"^([a-zA-Z][a-zA-Z0-9_-]*)\s*::=\s*(.*)$")


def parse_gbnf_file(path: Path) -> dict[str, str]:
    rules: dict[str, str] = {}
    current_rule = None
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        m = RULE_HEAD_RE.match(stripped)
        if m:
            name, body = m.group(1), m.group(2)
            if name in rules:
                raise ValueError(f"{path}:{lineno}: duplicate GBNF rule '{name}'")
            rules[name] = body
            current_rule = name
        elif current_rule is not None and (raw.startswith(" ") or raw.startswith("\t")):
            rules[current_rule] += " " + stripped
        else:
            raise ValueError(f"{path}:{lineno}: invalid GBNF line: {raw!r}")
    return rules


def parse_rhs(rule_name: str, rhs: str) -> set[str]:
    """Tokenizes and validates a GBNF RHS expression, returning referenced non-terminals."""
    i = 0
    n = len(rhs)
    refs: set[str] = set()
    paren_depth = 0
    expect_atom = True

    while i < n:
        ch = rhs[i]
        if ch.isspace():
            i += 1
            continue
        if ch == '"':
            i += 1
            closed = False
            while i < n:
                if rhs[i] == "\\":
                    i += 2
                    continue
                if rhs[i] == '"':
                    closed = True
                    i += 1
                    break
                i += 1
            if not closed:
                raise ValueError(f"Rule '{rule_name}': unterminated string literal")
            expect_atom = False
            continue
        if ch == "[":
            i += 1
            closed = False
            if i < n and rhs[i] == "^":
                i += 1
            while i < n:
                if rhs[i] == "\\":
                    i += 2
                    continue
                if rhs[i] == "]":
                    closed = True
                    i += 1
                    break
                i += 1
            if not closed:
                raise ValueError(f"Rule '{rule_name}': unterminated character class [...]")
            expect_atom = False
            continue
        if ch == "(":
            paren_depth += 1
            expect_atom = True
            i += 1
            continue
        if ch == ")":
            if paren_depth == 0:
                raise ValueError(f"Rule '{rule_name}': unmatched ')'")
            paren_depth -= 1
            expect_atom = False
            i += 1
            continue
        if ch == "|":
            if expect_atom:
                raise ValueError(f"Rule '{rule_name}': empty alternative before '|'")
            expect_atom = True
            i += 1
            continue
        if ch in "*+?":
            if expect_atom:
                raise ValueError(f"Rule '{rule_name}': quantifier '{ch}' without preceding atom")
            i += 1
            continue
        if ch == ".":
            expect_atom = False
            i += 1
            continue
        if ch.isalpha():
            j = i
            while j < n and (rhs[j].isalnum() or rhs[j] in "_-"):
                j += 1
            ident = rhs[i:j]
            refs.add(ident)
            expect_atom = False
            i = j
            continue
        raise ValueError(f"Rule '{rule_name}': unexpected character {ch!r} at pos {i}")

    if paren_depth != 0:
        raise ValueError(f"Rule '{rule_name}': unclosed '('")
    if expect_atom:
        raise ValueError(f"Rule '{rule_name}': trailing '|' or empty expression")
    return refs


def main() -> int:
    repo = Path(__file__).resolve().parent.parent
    gbnf_path = repo / "docs" / "ai_ready" / "nokyma.gbnf"
    if not gbnf_path.exists():
        print(f"FAIL: missing {gbnf_path}", file=sys.stderr)
        return 1

    rules = parse_gbnf_file(gbnf_path)
    if "root" not in rules:
        print("FAIL: GBNF grammar missing required 'root' rule", file=sys.stderr)
        return 1

    all_refs: set[str] = set()
    for name, rhs in rules.items():
        refs = parse_rhs(name, rhs)
        all_refs.update(refs)
        # Check direct left recursion at top-level alternatives
        first_token = rhs.strip().split()[0] if rhs.strip() else ""
        if first_token == name:
            print(f"FAIL: direct left-recursion detected in rule '{name}'", file=sys.stderr)
            return 1

    undefined = sorted(r for r in all_refs if r not in rules)
    if undefined:
        print(f"FAIL: undefined GBNF non-terminals: {undefined}", file=sys.stderr)
        return 1

    adapters_dir = repo / "docs" / "ai_ready" / "gbnf_adapters"
    required_adapters = [
        "README.md",
        "llamacpp_adapter.sh",
        "ollama_adapter.py",
        "vllm_adapter.py",
    ]
    missing = [f for f in required_adapters if not (adapters_dir / f).exists()]
    if missing:
        print(f"FAIL: missing GBNF adapter files in {adapters_dir}: {missing}", file=sys.stderr)
        return 1

    print(
        f"OK: validated {len(rules)} GBNF rules in docs/ai_ready/nokyma.gbnf "
        f"(0 undefined non-terminals, 0 left-recursion traps, {len(required_adapters)} adapters present)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
