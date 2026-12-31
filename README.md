<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — Experimental Verifiable Language for AI Agents" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v0.9.0-rc.1 — Experimental · Pre-1.0)</h1>

<p align="center">
  <strong>Low-Ambiguity Canonical Syntax · Root-Only Capabilities · Definite-Return Soundness · Unified MCP 2026-07-28 &amp; A2A 1.0 · C11 AOT &amp; WASM</strong>
</p>

<p align="center">
  <a href="https://github.com/nokyma-lang/nokyma/wiki"><strong>📖 GitHub Wiki (How-Tos &amp; Gate 1–3 Roadmap)</strong></a> ·
  <a href="https://nokyma-lang.github.io/nokyma/">API Portal</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-examples">Examples</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-playground">Playground</a>
</p>

> [!CAUTION]
> **Experimental Status (`v0.9.0-rc.1` — Gate 1 Release Candidate · Pre-1.0 · NOT Production-Ready):**
> **Zero open P0 defects remain and all Phase 61–63 engineering deliverables are closed:** **P0-1** ([#253](https://github.com/nokyma-lang/nokyma/issues/253) ambient caps), **P0-2** ([#254](https://github.com/nokyma-lang/nokyma/issues/254) return-path soundness), **P0-3** ([#257](https://github.com/nokyma-lang/nokyma/issues/257) MCP `$defs` & default params), **P0-4** ([#258](https://github.com/nokyma-lang/nokyma/issues/258) unified MCP `2026-07-28` + A2A `1.0`), **P1-5** ([#259](https://github.com/nokyma-lang/nokyma/issues/259) loopback-only HTTP + `Origin` guard), **P1-6** ([#260](https://github.com/nokyma-lang/nokyma/issues/260) refined spans + `+=` + `Map[K, V]` + clean EN/ES diagnostics), executable docs CI ([#261](https://github.com/nokyma-lang/nokyma/issues/261)), non-core surface freeze ([#262](https://github.com/nokyma-lang/nokyma/issues/262)), and `evals/v2` v2.1 sanitization ([#263](https://github.com/nokyma-lang/nokyma/issues/263)). Remaining requirements before final `v0.9.0` (Gate 1 exit) and production:
> - **Live multi-model comparative benchmark sweep** (`evals/v2` v2.1, 26 tasks × 4 languages, 3 model families × 5 reps, [#196](https://github.com/nokyma-lang/nokyma/issues/196) — requires funded external API keys).
> - **No independent external security audit** has been completed yet (scheduled for Gate 2, [#268](https://github.com/nokyma-lang/nokyma/issues/268)).
>
> **Versioning Note:** Nokyma uses honest pre-1.0 SemVer (`0.9.0-rc.x`) with no premature LTS claims. True `1.0.0` is reserved for Gate 3 (after independent audits and real external production deployments). See [`GOVERNANCE.md`](GOVERNANCE.md) and [`docs/manifest.json`](docs/manifest.json).

---

## What Nokyma Is Aiming For (and What Works Today)

**Target Niche:** The language in which an AI agent writes code that orchestrates MCP tools, with **verifiable permissions before execution**.

### Works Well Today (`v0.9.0-rc.1` — Prototypes, MCP `2026-07-28` / A2A `1.0` Servers & Static Permission Audits)
- **Root-only capabilities & static permission manifest**: Ambient capability constructors are banned at compile time; root capabilities enter only via `fn main(...)` host flags (`--allow-fs`, `--allow-net`, `--allow-env`, `--allow-clock`, `--allow-rand`, `--allow-stdio`), inspectable via `nokymac perms <file.nk> --json [--fail-on-escalation baseline.json]`.
- **Unified MCP `2026-07-28` & A2A `1.0` with closed-by-default HTTP**: Both `nokymac mcp` and `nokymac mcp-serve` share one MCP `2026-07-28` engine (`server/discover`, stateless mode, complete struct `$defs`, optional defaulted params); A2A `1.0` serves `/.well-known/agent-card.json` + `SendMessage`/`GetTask`/`CancelTask`; `--http :PORT` binds `127.0.0.1` by default with strict `Origin` validation and no wildcard CORS.
- **Sound return-path checking & compact context surface**: Low-ambiguity syntax, static types, definite-return analysis across all branches, refinement types (`type Age = Int where value >= 13`), and explicit `Result`/`Option`/`?` (no `null`, no exceptions).
- **Fast single-binary verification loop**: `nokymac check --json`, stable `NKxxxx` diagnostics, `fmt`, `test --json`, `inspect --json`, and `perms --json`.
- **Hybrid execution**: `BytecodeVm` (344 stdlib primitives, 14 `std/*.nk` modules), C11 AOT (`-O3`), and WebAssembly target.

### Explicitly NOT Guaranteed Yet (Remaining Gate 1 Exit & Gate 2 Blockers)
- **Proven LLM cost/defect superiority vs TypeScript/Python** — pending [#196](https://github.com/nokyma-lang/nokyma/issues/196) & [#263](https://github.com/nokyma-lang/nokyma/issues/263) (Phase 63 / Gate 1 Exit).
- **Independent external security audit** — planned in Gate 2 ([#268](https://github.com/nokyma-lang/nokyma/issues/268)).

---

## Quick Start (Build from Source)

```bash
# Build nokymac from source (Rust stable)
cargo build --release --bin nokymac

# Check, auto-fix, format, audit permissions, and run native .nk tests
./target/release/nokymac check --fix std/option.nk
./target/release/nokymac fmt --check std/option.nk
./target/release/nokymac perms std/option.nk --json
./target/release/nokymac test --json std

# Run a local MCP 2026-07-28 + A2A 1.0 server (stdio or loopback-only HTTP)
./target/release/nokymac mcp-serve tools.nk
./target/release/nokymac mcp-serve tools.nk --http :8088
```

---

## Nokyma Organization Repositories

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac v0.9.0-rc.1`), 13 workspace crates, 14 self-hosted `std/*.nk` modules, CLI (`check`/`fmt`/`test`/`inspect`/`perms`/`ast`/`patch`/`wasm-policy`/`mcp-serve`), and Docs-as-Code [Wiki](https://github.com/nokyma-lang/nokyma/wiki). |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Experimental Web Playground with Linux OS kernel isolation (`seccomp-bpf` + namespaces + Landlock, see `THREAT_MODEL.md`), browser WASM runner, AST/Patch inspector, and [Wiki](https://github.com/nokyma-lang/nokyma-playground/wiki). |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Experimental reference showcases (PetShop CQRS, WASM plugin sandbox, polyglot MCP/A2A, golden paths) and [Wiki](https://github.com/nokyma-lang/nokyma-examples/wiki). |

---

## Roadmap, Spec & Documentation

- **Wiki & Gate 1–3 Strategy**: [GitHub Wiki](https://github.com/nokyma-lang/nokyma/wiki) · [`ROADMAP.md`](ROADMAP.md) · [`GOVERNANCE.md`](GOVERNANCE.md) · [External Security Audit Scope](docs/spec/external-security-audit-scope.md) · [`ADR-001` Fast I/O](docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md)
- **Interactive API Portal & Rustdoc**: [API Portal (344 primitives + 14 `std/*.nk`)](https://nokyma-lang.github.io/nokyma/) · [Compiler Rustdoc](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) · [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt)
- **Human Guides**: [`docs/human_ready/`](docs/human_ready/) ([Philosophy](docs/human_ready/philosophy.md) · [Tutorial](docs/human_ready/tutorial.md) · [LRM](docs/human_ready/language_reference.md) · [Benchmarks](docs/human_ready/benchmarks.md) · [Security Evidence](docs/human_ready/security_checklist_v1_1.md))
- **AI Agent Specs**: [`docs/ai_ready/`](docs/ai_ready/) ([Compact Prompt <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [GBNF Grammar & Adapters](docs/ai_ready/gbnf_adapters/README.md) · [Nokyma Gym](evals/gym/README.md) · [Perceus Rules](docs/ai_ready/memory_rules.md) · [CLI & MCP](docs/ai_ready/diagnostics_and_cli.md))

## License

Dual-licensed under **MIT OR Apache-2.0**.