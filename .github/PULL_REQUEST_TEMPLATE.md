## Summary
<!-- Describe what this PR changes and which Gate / Issue it closes (e.g., Closes #253). -->

## Mandatory Checklist
- [ ] **Protocol & dependency currency**: Any touched protocol (MCP/A2A/Schema) or library matches the current official specification through a single unified stack.
- [ ] **Adversarial / Red-Team tests**: Security or soundness changes include negative exploit tests in `tests/redteam_soundness.rs` (or relevant suite).
- [ ] **Docs & anti-drift**: `python3 scripts/check_docs_drift.py` passes with 0 errors and `docs/api/` / `docs/manifest.json` are up to date.
- [ ] **Wiki updated**: Updated `docs/wiki/*.md` (and corresponding `nokyma-examples` / `nokyma-playground` Wikis if user-facing behavior, CLI, security boundaries, or version changed).

## Consumer adoption
<!-- Replace each placeholder with the matching consumer PR URL or "unchanged — " followed by a specific reason (at least five words). See docs/wiki/Ecosystem-Checks.md. -->
Examples impact: ...
Playground impact: ...
