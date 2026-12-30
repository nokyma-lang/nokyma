# Nokyma Governance, RFC Process & LTS Policy

Nokyma is developed in the open under a dual **MIT OR Apache-2.0** license. This document defines how language changes, editions, and Long-Term Support (LTS) releases are governed starting with **Nokyma `v3.0.0` (Edition 2027)**.

---

## 1. Roles

- **Maintainers**: Core engineers with merge rights across `nokyma-lang/nokyma`, `nokyma-lang/nokyma-playground`, and `nokyma-lang/nokyma-examples`. Responsible for spec conformance, security posture, and release signing.
- **Contributors**: Anyone submitting issues, RFCs, pull requests, Gym tasks, or ecosystem packages.

---

## 2. Open RFC Process

Any change affecting the **Edition 2027 Language Specification**, **wire protocols** (MCP, A2A, `nokyma.ast.v3`, `nokyma.wasm_policy.v1`), **diagnostic codes**, or **stdlib public signatures** requires an RFC:

1. **Draft**: Copy [`docs/spec/rfcs/0000-template.md`](docs/spec/rfcs/0000-template.md) into `docs/spec/rfcs/NNNN-short-title.md` and open a PR.
2. **Design Review**: Maintainers evaluate canonical-form impact (must preserve 1 canonical syntax), AI-agent token ergonomics, capability soundness, and conformance tests.
3. **Final Comment Period (FCP)**: 7 calendar days with no unresolved blocking concerns.
4. **Disposition**: **Accepted** (merged with a tracking issue and conformance tests) or **Rejected/Postponed** (rationale archived in the PR).

Bug fixes, documentation improvements, performance optimizations preserving semantics, and internal refactors do **not** require an RFC.

---

## 3. Semantic Versioning & Edition 2027 Stability

- **Patch releases (`3.0.x`)**: Security fixes, compiler soundness fixes, and bug fixes. Zero breaking syntax or stdlib changes.
- **Minor releases (`3.x.0`)**: Backwards-compatible language/stdlib/CLI additions (e.g., new `std/*.nk` helpers, new `nokymac` subcommands, additive JSON fields).
- **Editions**: Breaking surface-syntax evolutions are gated behind explicit editions with automated `nokymac migrate` and `nokymac check --fix` tooling.

---

## 4. Long-Term Support (LTS) Policy

- **`v3.0.x` (Edition 2027 LTS)** receives security, soundness, and critical runtime backports for **24 months** from the `v3.0.0` release date (through **2028-12-30**).
- Release artifacts are published on GitHub Releases (`linux/amd64`, `linux/arm64`, Bookworm `GLIBC <= 2.36`), GHCR (`ghcr.io/nokyma-lang/nokyma`), and npm (`@nokyma/mcp`) with SHA-256 checksums.
