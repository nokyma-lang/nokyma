# Nokyma Wiki (`v0.9.0-rc.1` — Gate 1 Release Candidate · Pre-1.0)

> **Target Niche:** The language in which an AI agent writes code that orchestrates MCP tools, with **verifiable permissions before execution**.

> [!CAUTION]
> **Experimental Status (`v0.9.0-rc.1` — Pre-1.0 · NOT Production-Ready):**
> **Zero open P0 defects remain and all Phase 61–63 engineering deliverables are closed:** **P0-1** ([#253](https://github.com/nokyma-lang/nokyma/issues/253)), **P0-2** ([#254](https://github.com/nokyma-lang/nokyma/issues/254)), **P0-3** ([#257](https://github.com/nokyma-lang/nokyma/issues/257)), **P0-4** ([#258](https://github.com/nokyma-lang/nokyma/issues/258)), **P1-5** ([#259](https://github.com/nokyma-lang/nokyma/issues/259)), **P1-6** ([#260](https://github.com/nokyma-lang/nokyma/issues/260)), executable docs CI ([#261](https://github.com/nokyma-lang/nokyma/issues/261)), non-core surface freeze ([#262](https://github.com/nokyma-lang/nokyma/issues/262)), and `evals/v2` v2.1 sanitization ([#263](https://github.com/nokyma-lang/nokyma/issues/263)), plus `nokymac perms` ([#255](https://github.com/nokyma-lang/nokyma/issues/255)) and `tests/redteam_soundness.rs` ([#256](https://github.com/nokyma-lang/nokyma/issues/256)). Remaining requirements before final `v0.9.0` (Gate 1 exit) and production:
> - **Live multi-model LLM benchmark sweep** (`evals/v2` v2.1, 26 tasks × 4 languages, 3 model families × 5 reps, [#196](https://github.com/nokyma-lang/nokyma/issues/196) — requires funded external API keys).
> - **Independent external security audit** planned for Gate 2 ([#268](https://github.com/nokyma-lang/nokyma/issues/268)).
>
> See [Security & Honest Boundaries](Security-and-Honest-Boundaries) and [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) for the measurable Gate 1–3 plan.

---

## What Works Well Today (`v0.9.0-rc.1`)

1. **Root-Only Capabilities & Static Permission Manifest** — Ambient capability constructors are banned at compile time; root capabilities enter only via `fn main(...)` host flags (`--allow-fs`, `--allow-net`, `--allow-env`, `--allow-clock`, `--allow-rand`, `--allow-stdio`), inspectable via `nokymac perms <file.nk> --json [--fail-on-escalation baseline.json]`.
2. **Unified MCP `2026-07-28` & A2A `1.0` with Closed HTTP** — Single shared MCP `2026-07-28` engine (`server/discover`, stateless mode, complete struct `$defs`, optional defaulted params); A2A `1.0` (`/.well-known/agent-card.json`, `SendMessage`/`GetTask`/`CancelTask`); `--http :PORT` binds `127.0.0.1` by default with strict `Origin` allowlist and no wildcard CORS.
3. **Low-Context Sound Surface & LLM Ergonomics** — Canonical syntax with compound assignment (`+=`, `-=`, `*=`, `/=`), generic `Map[K, V]` keys, definite-return analysis across all branches, refined token-level error spans, clean EN/ES diagnostics, refinement types (`where`), and explicit `Result`/`Option`/`?` (no `null`, no exceptions).
4. **Fast Agent Verification & Executable Docs CI** — `nokymac check --json`, stable `NKxxxx` diagnostics, `fmt`, `test --json`, `inspect`, `perms`, `ast`, `patch`, plus `scripts/test_doc_snippets.py` compiling doc snippets in CI.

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
