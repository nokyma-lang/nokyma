# Nokyma Governance, RFC Process & Pre-1.0 Versioning Policy

Nokyma is developed in the open under a dual **MIT OR Apache-2.0** license.

> [!NOTE]
> **Pre-1.0 Status (`v0.9.0-alpha.1`):** Nokyma is currently an **experimental pre-1.0 project** with no Long-Term Support (LTS) guarantees. Premature `v3.0.0 LTS` / 24-month support claims from early prototype iterations have been retired. True `1.0.0` stability and LTS commitments will only be introduced after **Gate 3** (independent external security audits, multiple maintainers, and verified third-party production deployments).

---

## 1. Roles

- **Maintainers**: Engineers with merge rights across `nokyma-lang/nokyma`, `nokyma-lang/nokyma-playground`, and `nokyma-lang/nokyma-examples`. *(Goal for Gate 2: onboard at least one independent external maintainer so governance does not depend on a single person.)*
- **Contributors**: Anyone submitting issues, adversarial tests, RFCs, pull requests, eval tasks, or documentation improvements.

---

## 2. Inviolable Engineering Principles

1. **Always Current Protocols & Libraries**: Wire protocols (MCP, A2A, JSON Schema, OpenAPI, TLS) and dependencies must track current official specifications through a single unified implementation (no duplicated protocol stacks).
2. **Automate Everything That Prevents Regressions**: Security invariants (`tests/redteam_soundness.rs`), executable doc snippets, manifest/version drift (`scripts/check_docs_drift.py`), and Docs-as-Code Wiki syncing (`docs/wiki/` → GitHub Wiki) must be enforced automatically in CI across all 3 repositories.
3. **Radical Honesty**: Never claim security guarantees, production readiness, or LLM superiority without reproducible adversarial tests and published raw evidence.

---

## 3. Open RFC Process

Changes affecting the **Language Specification**, **capability model**, **wire protocols** (MCP, A2A, `nokyma.ast.v3`, `nokyma.wasm_policy.v1`), **diagnostic codes**, or **stdlib public signatures** use the RFC template:

1. **Draft**: Copy [`docs/spec/rfcs/0000-template.md`](docs/spec/rfcs/0000-template.md) into `docs/spec/rfcs/NNNN-short-title.md` and open a PR.
2. **Design Review**: Evaluate capability soundness, LLM token ergonomics, canonical-form impact, and adversarial test coverage.
3. **Disposition**: **Accepted** (merged with tracking issue and conformance/red-team tests) or **Rejected/Postponed** (rationale archived in the PR).

---

## 4. Coherent Pre-1.0 Semantic Versioning

- **`0.9.0-alpha.x` (Current — Gate 1 in progress)**: Active security & soundness hardening (closing P0-1..P0-4, P1-5..P1-7). Breaking changes are expected.
- **`0.9.0` (Gate 1 cleared)**: Zero open P0s + published raw multi-model comparative benchmark.
- **`0.10.0` (Gate 2 cleared)**: Verified MCP code-execution WASM sandbox, embeddable TS/Python SDKs, and completed independent external security audit.
- **`1.0.0` (Gate 3 cleared)**: Stable compatibility guarantee, >= 2 closed audits, >= 3 external production deployments, and multi-maintainer governance.

*Historical Note: Earlier GitHub tags `v1.0.0`–`v3.0.0` represent rapid pre-audit prototype milestones prior to this honest `0.x` SemVer reset.*
