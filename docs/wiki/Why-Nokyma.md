# Why Nokyma? (`v0.9.0-alpha.2` — Honest Positioning)

> **Target Niche:** The language in which an AI agent writes code that orchestrates MCP tools, with **verifiable permissions before execution**.

---

## Why This Niche Matters

MCP and A2A are language-independent protocols. Today, when an AI agent needs to orchestrate tools, platforms default to asking the agent to write **TypeScript** or **Python** because of ecosystem size and training data.

The catch: TypeScript and Python have **ambient authority** by default. Once a platform executes agent-generated code touching real systems, knowing *before execution* what resources that code can access is hard. Nokyma's bet is simple:

> **"When an agent needs to execute code that touches real systems, the platform asks for Nokyma because it can verify statically what the code is allowed to touch before running it."**

---

## When to Use Nokyma Today — and When NOT To

### Reasonable Fit Today (`v0.9.0-alpha.2`)
- **Prototypes and small local `stdio` MCP tools** with root-only capability enforcement (`--allow-*`) and static pre-execution permission manifests (`nokymac perms <file.nk> --json --fail-on-escalation baseline.json`).
- **Experimenting with boundary refinement validation** (`type Age = Int where value >= 13`), sound return-path checking, and fast single-binary agent feedback (`check --json`, `fmt`, `test --json`, `inspect --json`).

### Do NOT Use Nokyma Today For
- **Production workloads** — remaining Gate 1 protocol/HTTP hardening (**P0-3** [#257](https://github.com/nokyma-lang/nokyma/issues/257), **P0-4** [#258](https://github.com/nokyma-lang/nokyma/issues/258), **P1-5** [#259](https://github.com/nokyma-lang/nokyma/issues/259)) is in progress for Phase 62.
- **Standard A2A 1.0 / MCP 2026-07-28 interoperability** — currently being upgraded in **P0-3 ([#257](https://github.com/nokyma-lang/nokyma/issues/257))** and **P0-4 ([#258](https://github.com/nokyma-lang/nokyma/issues/258))**.
- **Regulated deployments requiring an independent external security audit** — planned for **Gate 2 ([#268](https://github.com/nokyma-lang/nokyma/issues/268))**.

---

## Next Steps
- [Security & Honest Boundaries](Security-and-Honest-Boundaries)
- [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028)
- [Quickstart & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup)
