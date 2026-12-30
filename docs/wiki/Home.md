# Nokyma Wiki (`v3.0.0` — Edition 2027 LTS)

> **Nokyma enables AI agents and human engineers to build and maintain safer applications through a verifiable language, explicit capabilities, and semantic tooling designed to reduce generation errors.**

> [!WARNING]
> **Status: Edition 2027 (`v3.0.0`) — Pre-External Audit.**
> Nokyma `v3.0.0` ships with a formal Edition 2027 specification, conformance suite, 24-month LTS governance, and internal verification suites. It has **not** yet undergone an independent external security audit, and live multi-model LLM comparative benchmarks (`evals/v2`) are still pending. See [Security & Honest Boundaries](Security-and-Honest-Boundaries) and [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals) for full transparency.

---

## The Three Pillars of Nokyma

Most programming languages were designed for human ergonomics first and adapted to AI coding assistants later. Nokyma combines three capabilities that are normally separated:

1. **Low-Ambiguity Verifiable Language** — Canonical syntax (one way to write things), static types with generics, refinement types (`where`), `requires`/`ensures` contracts, explicit `Result`/`Option`/`?` (no `null`, no exceptions), and stable `NKxxxx` structured diagnostics.
2. **Semantic Tooling for Agents** — Beyond plain-text edits: `nokymac inspect`, `impact`, `ast`, `patch`, `check --fix`, and `test --json` let coding agents inspect structure, apply atomic AST-level changes, and verify contracts deterministically.
3. **Security Built into the Execution Model** — Explicit object-capabilities (`FsCap`, `NetCap`, `PgCap`, `MongoCap`, `EnvCap`), Perceus linear resource ownership (automatic `ROLLBACK` / HTTP `500` on scope exit), Ed25519 package provenance, and capability-gated WebAssembly sandboxes.

---

## What Do You Want to Build Today?

| Goal | Start Here | Time |
| :--- | :--- | :---: |
| **Evaluate whether Nokyma fits your stack** | [Why Nokyma?](Why-Nokyma) | 3 min |
| **Install `nokymac` & connect Claude / Cursor / Codex / Gemini** | [Quickstart & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup) | 3 min |
| **Expose typed tools to LLMs via Model Context Protocol** | [Build an MCP Server](How-To-Build-an-MCP-Server) | 5 min |
| **Build an authenticated Agent-to-Agent service** | [Build an A2A Agent](How-To-Build-an-A2A-Agent) | 5 min |
| **Execute untrusted agent-generated code safely** | [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM) | 5 min |
| **Let agents refactor code via AST instead of raw text diffs** | [Agent Workflow: AST & Patch](How-To-Agent-Workflow-AST-and-Patch) | 5 min |
| **Audit security guarantees & pre-audit boundaries** | [Security & Honest Boundaries](Security-and-Honest-Boundaries) | 5 min |
| **Inspect reproducible benchmarks & `evals/v2` status** | [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals) | 5 min |
| **See where Nokyma is heading in 2027–2028** | [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) | 5 min |

---

## Authoritative Reference & Ecosystem

This Wiki is the guided onboarding and cookbook hub (maintained as Docs-as-Code in [`docs/wiki/`](https://github.com/nokyma-lang/nokyma/tree/main/docs/wiki)). For deep technical references:

- **Interactive API Portal (349 primitives + 14 `std/*.nk` modules)**: [nokyma-lang.github.io/nokyma](https://nokyma-lang.github.io/nokyma/)
- **LLM Entry Points**: [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt) · [Compact System Prompt (<1.5k tok)](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/system_prompt_compact.md) · [Compiler Architecture Map](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/compiler_architecture_map.md)
- **Formal Specification & Governance**: [Edition 2027 Spec](https://github.com/nokyma-lang/nokyma/blob/main/docs/spec/nokyma-edition-2027-spec.md) · [`GOVERNANCE.md`](https://github.com/nokyma-lang/nokyma/blob/main/GOVERNANCE.md) · [`docs/manifest.json`](https://github.com/nokyma-lang/nokyma/blob/main/docs/manifest.json)
- **Production Examples & Playground**: [`nokyma-examples`](https://github.com/nokyma-lang/nokyma-examples) (PetShop CQRS, WASM Plugins, Polyglot MCP/A2A) · [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground)
- **🇪🇸 Documentación en Español**: [Inicio en Español](Inicio-ES)
