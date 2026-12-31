# Nokyma Wiki (`v0.9.0-alpha.1` — Experimental · Pre-1.0)

> **Target Niche:** The language in which an AI agent writes code that orchestrates MCP tools, with **verifiable permissions before execution**.

> [!CAUTION]
> **Security Advisory (`v0.9.0-alpha.1` — NOT Production-Ready):**
> **Do NOT use Nokyma in production or to run untrusted agent-generated code yet.** An independent technical review reproduced critical P0 defects currently being fixed in **Gate 1 (Phases 61–62)**:
> - **P0-1 ([#253](https://github.com/nokyma-lang/nokyma/issues/253))**: Ambient capability constructors (`fs_sandbox`, `env_sandbox`) currently allow any function to mint its own permissions.
> - **P0-2 ([#254](https://github.com/nokyma-lang/nokyma/issues/254))**: Typechecker lacks definite-return analysis on partial branches (e.g., `if` without `else`).
> - **P0-3 ([#257](https://github.com/nokyma-lang/nokyma/issues/257)) & P0-4 ([#258](https://github.com/nokyma-lang/nokyma/issues/258))**: MCP struct `$defs`/default params and upgrades to MCP `2026-07-28` + A2A `1.0` are in progress.
>
> See [Security & Honest Boundaries](Security-and-Honest-Boundaries) and [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) for the measurable Gate 1–3 plan.

---

## What Works Well Today (Prototypes & Local Stdio MCP Tools)

1. **Low-Context Verifiable Surface** — Canonical syntax, static types, refinement types (`where`) for boundary validation, and explicit `Result`/`Option`/`?` (no `null`, no exceptions).
2. **Fast Agent Verification Loop** — `nokymac check --json`, stable `NKxxxx` diagnostics, `fmt`, `test --json`, `inspect`, `ast`, and `patch` in a single binary.
3. **Radical Honesty & Gated Engineering** — Versioning reset to `0.9.0-alpha.1` (no premature LTS), open P0 tracking, and automated Docs-as-Code Wikis across all 3 repositories.

---

## What Do You Want to Explore?

| Goal | Page |
| :--- | :--- |
| **Honest evaluation: when to use Nokyma today (and when not to)** | [Why Nokyma?](Why-Nokyma) |
| **Build from source & connect Claude / Cursor / Codex / Gemini** | [Quickstart & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup) |
| **Build a local stdio MCP tool server** | [Build an MCP Server](How-To-Build-an-MCP-Server) |
| **Explore A2A agent scaffolding (upgrade to A2A 1.0 in progress)** | [Build an A2A Agent](How-To-Build-an-A2A-Agent) |
| **Explore WASM plugin policies (hardening in Gate 1–2)** | [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM) |
| **Semantic agent workflow (`inspect` → `ast` → `patch` → `test`)** | [Agent Workflow: AST & Patch](How-To-Agent-Workflow-AST-and-Patch) |
| **Open P0 advisory, security boundaries & audit scope** | [Security & Honest Boundaries](Security-and-Honest-Boundaries) |
| **Runtime benchmarks & `evals/v2` comparative status** | [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals) |
| **Gate 1–3 Roadmap (`0.9.0` → `0.10.0` → `1.0.0`)** | [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) |

---

## Organization Wikis & Authoritative References

- **All 3 Organization Wikis (Docs-as-Code Auto-Synced)**:
  - **`nokyma` Wiki** *(here)* · [**`nokyma-examples` Wiki**](https://github.com/nokyma-lang/nokyma-examples/wiki) · [**`nokyma-playground` Wiki**](https://github.com/nokyma-lang/nokyma-playground/wiki)
- **Interactive API Portal (349 primitives + 14 `std/*.nk` modules)**: [nokyma-lang.github.io/nokyma](https://nokyma-lang.github.io/nokyma/)
- **LLM Entry Points**: [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt) · [Compact System Prompt (<1.5k tok)](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/system_prompt_compact.md)
- **🇪🇸 Documentación en Español**: [Inicio en Español](Inicio-ES)
