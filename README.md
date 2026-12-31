<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — Experimental Verifiable Language for AI Agents" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v0.9.0-alpha.1 — Experimental · Pre-1.0)</h1>

<p align="center">
  <strong>Low-Ambiguity Canonical Syntax · Explicit Capabilities (Hardening in Progress) · Perceus Ownership · MCP &amp; A2A · C11 AOT &amp; WASM</strong>
</p>

<p align="center">
  <a href="https://github.com/nokyma-lang/nokyma/wiki"><strong>📖 GitHub Wiki (How-Tos &amp; Gate 1–3 Roadmap)</strong></a> ·
  <a href="https://nokyma-lang.github.io/nokyma/">API Portal</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-examples">Examples</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-playground">Playground</a>
</p>

> [!CAUTION]
> **Security Advisory & Experimental Status (`v0.9.0-alpha.1` — NOT Production-Ready):**
> **Do NOT use Nokyma in production or to execute untrusted agent-generated code yet.** An independent technical review reproduced critical P0 defects currently being closed in **Gate 1 (Phases 61–62)**:
> - **P0-1 ([#253](https://github.com/nokyma-lang/nokyma/issues/253))**: Functions can currently mint ambient capabilities (`fs_sandbox`, `env_sandbox`), breaking the zero-ambient-authority guarantee until root-only capability passing is enforced.
> - **P0-2 ([#254](https://github.com/nokyma-lang/nokyma/issues/254))**: The typechecker currently lacks complete return-path analysis on partial branches (e.g., `if` without `else`).
> - **P0-3 ([#257](https://github.com/nokyma-lang/nokyma/issues/257)) & P0-4 ([#258](https://github.com/nokyma-lang/nokyma/issues/258))**: MCP struct `$defs` / default parameter schemas and upgrades to MCP `2026-07-28` + A2A `1.0` are in progress.
> - **No external security audit** has been completed, and **live multi-model LLM comparative benchmarks (`evals/v2`, [#196](https://github.com/nokyma-lang/nokyma/issues/196))** are pending.
>
> **Versioning Note:** Nokyma reset its versioning from legacy prototype tags (`v1.x`–`v3.0.0`) to honest pre-1.0 SemVer (`0.9.0-alpha.1`) and retired premature LTS claims. True `1.0.0` is reserved for Gate 3 (after independent audits and real external production deployments). See [`GOVERNANCE.md`](GOVERNANCE.md) and [`docs/manifest.json`](docs/manifest.json).

---

## What Nokyma Is Aiming For (and What Works Today)

**Target Niche:** The language in which an AI agent writes code that orchestrates MCP tools, with **verifiable permissions before execution**.

### Works Well Today (Prototypes & Local Stdio MCP Tools)
- **Compact context surface**: Low-ambiguity syntax, static types, refinement types (`type Age = Int where value >= 13`), and explicit `Result`/`Option`/`?` (no `null`, no exceptions).
- **Fast single-binary verification loop**: `nokymac check --json`, stable `NKxxxx` diagnostics, `fmt`, `test --json`, and `inspect --json`.
- **Boundary validation**: Refinement types validate MCP arguments at the boundary with field-level error reporting.
- **Hybrid execution**: `BytecodeVm` (349 stdlib primitives, 14 `std/*.nk` modules), C11 AOT (`-O3`), and WebAssembly target.

### Explicitly NOT Guaranteed Yet (Gate 1 Blockers)
- **Zero ambient authority** — blocked by [#253](https://github.com/nokyma-lang/nokyma/issues/253) (P0-1).
- **Sound return-path checking** — blocked by [#254](https://github.com/nokyma-lang/nokyma/issues/254) (P0-2).
- **Full MCP `2026-07-28` / A2A `1.0` interoperability** — blocked by [#257](https://github.com/nokyma-lang/nokyma/issues/257) & [#258](https://github.com/nokyma-lang/nokyma/issues/258) (P0-3/P0-4).
- **Default-closed HTTP listener** — blocked by [#259](https://github.com/nokyma-lang/nokyma/issues/259) (P1-5).
- **Proven LLM cost/defect superiority vs TypeScript/Python** — pending [#196](https://github.com/nokyma-lang/nokyma/issues/196) & [#263](https://github.com/nokyma-lang/nokyma/issues/263) (P1-7).

---

## Quick Start (Build from Source)

```bash
# Build nokymac from source (Rust stable)
cargo build --release --bin nokymac

# Check, auto-fix, format, and run native .nk tests
./target/release/nokymac check --fix std/option.nk
./target/release/nokymac fmt --check std/option.nk
./target/release/nokymac test --json std

# Run a local stdio MCP tool server (reviewed local code only)
./target/release/nokymac mcp-serve tools.nk
```

---

## Nokyma Organization Repositories

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac v0.9.0-alpha.1`), 13 workspace crates, 14 self-hosted `std/*.nk` modules, CLI (`check`/`fmt`/`test`/`inspect`/`ast`/`patch`/`wasm-policy`/`mcp-serve`), and Docs-as-Code [Wiki](https://github.com/nokyma-lang/nokyma/wiki). |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Experimental Web Playground with Linux OS kernel isolation (`seccomp-bpf` + namespaces + Landlock, see `THREAT_MODEL.md`), browser WASM runner, AST/Patch inspector, and [Wiki](https://github.com/nokyma-lang/nokyma-playground/wiki). |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Experimental reference showcases (PetShop CQRS, WASM plugin sandbox, polyglot MCP/A2A, golden paths) and [Wiki](https://github.com/nokyma-lang/nokyma-examples/wiki). |

---

## Roadmap, Spec & Documentation

- **Wiki & Gate 1–3 Strategy**: [GitHub Wiki](https://github.com/nokyma-lang/nokyma/wiki) · [`ROADMAP.md`](ROADMAP.md) · [`GOVERNANCE.md`](GOVERNANCE.md) · [External Security Audit Scope](docs/spec/external-security-audit-scope.md) · [`ADR-001` Fast I/O](docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md)
- **Interactive API Portal & Rustdoc**: [API Portal (349 primitives + 14 `std/*.nk`)](https://nokyma-lang.github.io/nokyma/) · [Compiler Rustdoc](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) · [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt)
- **Human Guides**: [`docs/human_ready/`](docs/human_ready/) ([Philosophy](docs/human_ready/philosophy.md) · [Tutorial](docs/human_ready/tutorial.md) · [LRM](docs/human_ready/language_reference.md) · [Benchmarks](docs/human_ready/benchmarks.md) · [Security Evidence](docs/human_ready/security_checklist_v1_1.md))
- **AI Agent Specs**: [`docs/ai_ready/`](docs/ai_ready/) ([Compact Prompt <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [GBNF Grammar & Adapters](docs/ai_ready/gbnf_adapters/README.md) · [Nokyma Gym](evals/gym/README.md) · [Perceus Rules](docs/ai_ready/memory_rules.md) · [CLI & MCP](docs/ai_ready/diagnostics_and_cli.md))

## License

Dual-licensed under **MIT OR Apache-2.0**.