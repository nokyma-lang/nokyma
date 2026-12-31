# Why Nokyma? (`v0.10.0-alpha.3` — Honest Positioning)

> **Target Niche:** The language in which an AI agent writes code that orchestrates MCP tools, with **verifiable permissions before execution**.

---

## Why This Niche Matters

MCP and A2A are language-independent protocols. Today, when an AI agent needs to orchestrate tools, platforms default to asking the agent to write **TypeScript** or **Python** because of ecosystem size and training data.

The catch: TypeScript and Python have **ambient authority** by default. Once a platform executes agent-generated code touching real systems, knowing *before execution* what resources that code can access is hard. Nokyma's bet is simple:

> **"When an agent needs to execute code that touches real systems, the platform asks for Nokyma because it can verify statically what the code is allowed to touch before running it."**

---

## When to Use Nokyma Today — and When NOT To

### Reasonable Fit Today (`v0.10.0-alpha.3`)
- **Prototypes and local MCP `2026-07-28` / A2A `1.0` tool servers** (`stdio` or loopback-default HTTP with strict `Origin` checks), root-only capability enforcement (`--allow-*`), and static pre-execution permission manifests (`nokymac perms <file.nk> --json --fail-on-escalation baseline.json`).
- **Experimenting with boundary refinement validation** (`type Age = Int where value >= 13`, full JSON Schema `$defs`), sound return-path checking, and fast single-binary agent feedback (`check --json`, `fmt`, `test --json`, `inspect --json`).

### Do NOT Use Nokyma Today For
- **Production workloads or regulated deployments** — independent external security audits are scheduled for **Gate 2 ([#268](https://github.com/nokyma-lang/nokyma/issues/268))** and true `1.0.0` is reserved for **Gate 3**.
- **Claims of proven LLM cost/defect superiority** — live multi-model comparative benchmarks (`evals/v2`, [#196](https://github.com/nokyma-lang/nokyma/issues/196)) are scheduled for **Phase 63 (Gate 1 Exit)**.

---

## Next Steps
- [Security & Honest Boundaries](Security-and-Honest-Boundaries)
- [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028)
- [Quickstart & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup)
