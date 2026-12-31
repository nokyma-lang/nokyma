# Nokyma Wiki (`v0.9.0-alpha.2` — Experimental · Pre-1.0)

> **Target Niche:** The language in which an AI agent writes code that orchestrates MCP tools, with **verifiable permissions before execution**.

> [!CAUTION]
> **Security Advisory (`v0.9.0-alpha.2` — NOT Production-Ready):**
> **Do NOT use Nokyma in production yet.** Phase 61 closed **P0-1** ([#253](https://github.com/nokyma-lang/nokyma/issues/253) ambient capability minting) and **P0-2** ([#254](https://github.com/nokyma-lang/nokyma/issues/254) return-path soundness) and shipped `nokymac perms` ([#255](https://github.com/nokyma-lang/nokyma/issues/255)) + `tests/redteam_soundness.rs` ([#256](https://github.com/nokyma-lang/nokyma/issues/256)). Remaining **Gate 1** blockers before `v0.9.0`:
> - **P0-3 ([#257](https://github.com/nokyma-lang/nokyma/issues/257)) & P0-4 ([#258](https://github.com/nokyma-lang/nokyma/issues/258))**: MCP struct `$defs`/default params and upgrades to MCP `2026-07-28` + A2A `1.0` (Phase 62).
> - **P1-5 ([#259](https://github.com/nokyma-lang/nokyma/issues/259))**: Default-closed HTTP listener (`127.0.0.1` + `Origin` validation, Phase 62).
> - **No external security audit** yet and **live multi-model LLM benchmarks (`evals/v2`, [#196](https://github.com/nokyma-lang/nokyma/issues/196))** pending.
>
> See [Security & Honest Boundaries](Security-and-Honest-Boundaries) and [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) for the measurable Gate 1–3 plan.

---

## What Works Well Today (Prototypes, Local Stdio MCP Tools & Static Permission Audits)

1. **Root-Only Capabilities & Static Permission Manifest** — Ambient capability constructors are banned at compile time; root capabilities enter only via `fn main(...)` host flags (`--allow-fs`, `--allow-net`, `--allow-env`, `--allow-clock`, `--allow-rand`, `--allow-stdio`), inspectable via `nokymac perms <file.nk> --json [--fail-on-escalation baseline.json]`.
2. **Low-Context Sound Surface** — Canonical syntax, static types, definite-return analysis across all branches, refinement types (`where`) for boundary validation, and explicit `Result`/`Option`/`?` (no `null`, no exceptions).
3. **Fast Agent Verification Loop** — `nokymac check --json`, stable `NKxxxx` diagnostics, `fmt`, `test --json`, `inspect`, `perms`, `ast`, and `patch` in a single binary.
4. **Radical Honesty & Gated Engineering** — Pre-1.0 SemVer (`0.9.0-alpha.2`, no premature LTS), permanent red-team soundness tests (`tests/redteam_soundness.rs`), and automated Docs-as-Code Wikis across all 3 repositories.

---

## What Do You Want to Explore?

| Goal | Page |
| :--- | :--- |
| **Honest evaluation: when to use Nokyma today (and when not to)** | [Why Nokyma?](Why-Nokyma) |
| **Build from source & connect Claude / Cursor / Codex / Gemini** | [Quickstart & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup) |
| **Build a local stdio MCP tool server** | [Build an MCP Server](How-To-Build-an-MCP-Server) |
| **Explore A2A agent scaffolding (upgrade to A2A 1.0 in progress)** | [Build an A2A Agent](How-To-Build-an-A2A-Agent) |
| **Explore WASM plugin policies (hardening in Gate 1–2)** | [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM) |
| **Semantic agent workflow (`inspect` → `perms` → `ast` → `patch` → `test`)** | [Agent Workflow: AST & Patch](How-To-Agent-Workflow-AST-and-Patch) |
| **Security boundaries, closed/open Gate 1 issues & audit scope** | [Security & Honest Boundaries](Security-and-Honest-Boundaries) |
| **Runtime benchmarks & `evals/v2` comparative status** | [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals) |
| **Gate 1–3 Roadmap (`0.9.0` → `0.10.0` → `1.0.0`)** | [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) |

---

## Organization Wikis & Authoritative References

- **All 3 Organization Wikis (Docs-as-Code Auto-Synced)**:
  - **`nokyma` Wiki** *(here)* · [**`nokyma-examples` Wiki**](https://github.com/nokyma-lang/nokyma-examples/wiki) · [**`nokyma-playground` Wiki**](https://github.com/nokyma-lang/nokyma-playground/wiki)
- **Interactive API Portal (344 primitives + 14 `std/*.nk` modules)**: [nokyma-lang.github.io/nokyma](https://nokyma-lang.github.io/nokyma/)
- **LLM Entry Points**: [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt) · [Compact System Prompt (<1.5k tok)](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/system_prompt_compact.md)
- **🇪🇸 Documentación en Español**: [Inicio en Español](Inicio-ES)
