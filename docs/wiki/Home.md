# Nokyma Wiki (`v0.10.0-beta.4` — Gate 2 Engineering Beta · Pre-1.0)

> **Target Niche:** The language in which an AI agent writes code that orchestrates MCP tools, with **verifiable permissions before execution**.

**Beta guide** · [JSON integer semantics](JSON-Integers) · [P0 tracking](https://github.com/nokyma-lang/nokyma/milestone/70) · [Atomic fixes](Atomic-Fixes) · [Application target reports](Target-Reports) · [VM and AOT timings](Backend-Benchmarks) · [Resource budgets](Resource-Budgets) · [Failure reports](Failure-Reports) · [Minimal context](Minimal-Context) · [Ecosystem checks](Ecosystem-Checks)

> [!CAUTION]
> **Experimental Status (`v0.10.0-beta.4` — Pre-1.0 · NOT Production-Ready):**
> **Phase 61–64e engineering deliverables are shipped:** P0-1..P0-4, P1-5..P1-7, `nokymac perms`, `nokymac mcp import` ([#264](https://github.com/nokyma-lang/nokyma/issues/264)), 2-tool `nokymac mcp-executor` (`search` + `execute` with human-readable permission manifest & JSONL audit log, [#265](https://github.com/nokyma-lang/nokyma/issues/265)), embeddable TypeScript/Python SDKs ([#266](https://github.com/nokyma-lang/nokyma/issues/266)), Swiss-style `NkMap` + inline scalar Perceus RC ([#275](https://github.com/nokyma-lang/nokyma/issues/275)), 3-way VM/AOT/WASM differential fuzzing ([#276](https://github.com/nokyma-lang/nokyma/issues/276)), and the modernized **PetShop Reference App** with File-by-File Wiki guide ([`nokyma-examples`](https://github.com/nokyma-lang/nokyma-examples/wiki/PetShop-Architecture-and-File-by-File-Guide)). Remaining requirements before final `v0.10.0` and production:
> - **Live multi-model LLM benchmark sweep** (`evals/v2` v2.1, 26 tasks × 4 languages, 3 model families × 5 reps — supports OpenAI/Anthropic/Gemini or single-token Hugging Face `HF_TOKEN`, [#196](https://github.com/nokyma-lang/nokyma/issues/196)).
> - **Independent external security audit + 2nd maintainer + 3 external users** ([#268](https://github.com/nokyma-lang/nokyma/issues/268)).
>
> See [Security & Honest Boundaries](Security-and-Honest-Boundaries) and [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) for the measurable Gate 1–3 plan.

---

## What Works Well Today (`v0.10.0-beta.4`)

1. **2-Tool MCP Agent Code Executor & Embeddable SDKs** — `nokymac mcp-executor` (`search` + `execute`) audits `.nk` agent code statically, emits a human-readable pre-execution permission manifest, enforces capability ceilings fail-closed, checks WASM eligibility, executes under step/memory budgets, and writes JSONL audit logs — embeddable via zero-dep TypeScript (`@nokyma/executor`) and Python (`nokyma-executor`) SDKs.
2. **Typed MCP Importer & Root-Only Capabilities** — `nokymac mcp import <server|tools.json>` generates typed `.nk` modules with `$defs` structs, `where` refinements, and explicit `NetCap`/`FsCap` parameters; ambient capability constructors are banned at compile time (`nokymac perms --fail-on-escalation`).
3. **Unified MCP `2026-07-28` & A2A `1.0` with Closed HTTP** — Single shared MCP `2026-07-28` engine (`server/discover`, stateless mode, complete struct `$defs`, optional defaulted params); A2A `1.0` (`/.well-known/agent-card.json`, `SendMessage`/`GetTask`/`CancelTask`); `--http :PORT` binds `127.0.0.1` by default with strict `Origin` allowlist and no wildcard CORS.
4. **Low-Context Sound Surface & Executable Docs CI** — Canonical syntax with functional struct update (`s with { ... }`), 0-turn `nokymac check --fix`, Swiss-style `NkMap`, 3-way VM/AOT/WASM differential fuzzing, 32 red-team compiler exploits, and `scripts/test_doc_snippets.py` compiling doc snippets in CI.

---

## What Do You Want to Explore?

| Goal | Page |
| :--- | :--- |
| **⭐ Study the Full-Stack AI-First Reference App (File-by-File)** | [**PetShop Reference Architecture & File-by-File Guide**](https://github.com/nokyma-lang/nokyma-examples/wiki/PetShop-Architecture-and-File-by-File-Guide) |
| **Honest evaluation: when to use Nokyma today (and when not to)** | [Why Nokyma?](Why-Nokyma) |
| **Build from prebuilt binary (<5 min) & connect Claude / Cursor / Codex / Gemini** | [Quickstart (<5 min) & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup) |
| **Coming from TypeScript, Python, or Rust? 60-second syntax map** | [Cheatsheet: TS / Python / Rust → Nokyma](How-To-Cheatsheet-from-TS-Python-Rust) |
| **Build a typed MCP `2026-07-28` tool server** | [Build an MCP Server (`2026-07-28`)](How-To-Build-an-MCP-Server) |
| **Block PR capability escalation in CI & embed TS/Python Executor SDKs** | [CI Perms Gates & Executor SDKs](How-To-CI-Perms-and-Executor-SDKs) |
| **Build an A2A `1.0` agent service** | [Build an A2A `1.0` Agent](How-To-Build-an-A2A-Agent) |
| **Explore WASM plugin policies (hardening in Gate 1–2)** | [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM) |
| **Semantic agent workflow (`inspect` → `perms` → `ast` → `patch` → `test`)** | [Agent Workflow: AST & Patch](How-To-Agent-Workflow-AST-and-Patch) |
| **Security boundaries, closed/open Gate 1 issues & audit scope** | [Security & Honest Boundaries](Security-and-Honest-Boundaries) |
| **Runtime benchmarks & `evals/v2` comparative status** | [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals) |
| **Gate 1–3 Roadmap (`0.9.0` → `0.10.0` → `1.0.0`)** | [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) |

---

## Organization Wikis & Authoritative References

- **All 3 Organization Wikis (Docs-as-Code Auto-Synced)**:
  - **`nokyma` Wiki** *(here)* · [**`nokyma-examples` Wiki**](https://github.com/nokyma-lang/nokyma-examples/wiki) · [**`nokyma-playground` Wiki**](https://github.com/nokyma-lang/nokyma-playground/wiki)
- **Interactive API Portal (344 primitives + 15 `std/*.nk` modules)**: [nokyma-lang.github.io/nokyma](https://nokyma-lang.github.io/nokyma/)
- **LLM Entry Points**: [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt) · [Compact System Prompt (<1.5k tok)](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/system_prompt_compact.md)
- **🇪🇸 Documentación en Español**: [Inicio en Español](Inicio-ES)
