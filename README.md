<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The LLM-Native Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v1.1.0 — Technical Preview / Pre-Audit)</h1>

<p align="center">
  <strong>Perceus Linear Ownership · Explicit Capabilities · Native C11 AOT (<code>-O3</code>, pthreads) · Explicit <code>Result</code>/<code>?</code> · Generics &amp; Closures · SQL Migrations · Profiler &amp; Stack Traces · Native MCP</strong>
</p>

> [!WARNING]
> **Status: Technical Preview (No External Audit Yet).** Nokyma `v1.1.0` has completed Phases 1–22 ([`ROADMAP.md`](ROADMAP.md)) and records self-managed internal engineering gates in [`docs/human_ready/security_checklist_v1_1.md`](docs/human_ready/security_checklist_v1_1.md). It has **not** undergone an independent external cryptographic or memory-safety audit yet; see [`docs/manifest.json`](docs/manifest.json) for the compiler-generated single source of truth for version and primitive counts.

```bash
# One-line install (Linux x86_64 with SHA-256 verification)
curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh
```

---

## Verification Matrix: Compile-Time vs Runtime Guarantees

Nokyma separates **static (compile-time)** guarantees from **dynamic (runtime)** checks. This table reflects the exact state of `nokymac v1.1.0`:

| Property | Enforced At | Current Implementation & Honest Boundaries |
| :--- | :--- | :--- |
| **Linear resource consumption (`unique`)** | **Compile time** (`TypeChecker`) + **Runtime** (`PERCEUS_DROP`) | Static use-after-move detection on `PgTx`, `KvTx`, `HttpReply`, `QueueMsg`. Unconsumed handles trigger automatic `ROLLBACK` / HTTP `500` / requeue on scope exit. |
| **Capability typing (`FsCap`, `NetCap`, `EnvCap`, …)** | **Compile time** (type signatures & `inspect`) | Functions cannot call I/O primitives without receiving the corresponding capability parameter; `nokymac inspect --json` statically extracts required & minted capabilities. |
| **Import path confinement** | **Compile time** (`frontend::loader`, `NK0203`) | `import` paths are confined to the project root, `std/`, and explicitly declared `nokyma.policy.json` dependency directories (blocks absolute paths, `..` traversal, and non-`.nk` files). |
| **Contracts (`requires`, `ensures`, `where`)** | **Runtime** (IR assertions) | Lowered into runtime `Assert` checks on function entry/exit and parameter binding — **not** statically proved by an SMT solver. |
| **Exhaustive `match`, Generic ADTs & `?`** | **Compile time** (`TypeChecker`) | No `try/catch/throw`; user-defined generic ADTs (`type Res[T] = Ok(T) \| Err(String)`) and builtin results (`PgCommitResult`, `JsonParseResult`, `HttpResult`) are checked for exhaustiveness. |
| **Package signatures (`Ed25519`) & `allow_caps`** | **Compile time** (`pkg verify` / `nokyma.policy.json`) | Uses audited `ed25519-dalek` + `zeroize` by default. *(An experimental, unaudited `--features zero-dep-crypto` module exists opt-in only and is not enabled in production builds.)* |
| **TLS / HTTPS, PostgreSQL & MongoDB Auth** | **Runtime** (`nokymac run`) | In-process audited `rustls 0.23` (`ring`) + `webpki-roots` for HTTPS, PostgreSQL `SSLRequest` + `SCRAM-SHA-256`, and MongoDB TLS + `SCRAM-SHA-256`. *(Experimental `--features zero-dep-tls` is opt-in/unaudited only.)* |
| **C11 AOT (`--native`) vs Bytecode VM (`run`)** | **Explicit Runtime Boundary** | **AOT (`--native`)** compiles compute, `Map`, zero-copy JSON, SIMD `Matrix`, and `pthreads` concurrency (with `setjmp` task isolation) to ~50 KB `-O3` ELFs — it does **not** support full enterprise I/O (`pg_*`, `mongo_*`, `http_respond`, closures). **Bytecode VM (`run`)** executes all 213 enterprise I/O primitives and closures (non-JIT interpreter: slower than Python on pure CPU loops, fast on JSON/HTTP I/O). For native full-stack codegen, use `--emit-rust`. |

---

## Core Design Pillars

1. **Linear Ownership Without Lifetime Annotations**: Perceus ownership (`unique` + deterministic `PERCEUS_DROP`) automatically issues `ROLLBACK` on `PgTx`/`KvTx`, HTTP `500` on `HttpReply`, and requeue/DLQ on `QueueMsg` — without a tracing GC or lifetime annotations.
2. **Explicit Errors (`Result` + `?` + Exhaustive `match`)**: Nokyma omits `try/catch/throw`. Recoverable failures — including `pg_commit(tx) -> PgCommitResult` — are explicit sum types checked at compile time.
3. **Structured LLM-to-LLM Interface Extraction**: `nokymac inspect --json` and `nokymac mcp` emit typed module manifests (signatures, contracts, and capability profiles) so an agent can inspect interfaces with far fewer tokens than reading full implementations. *(Note: interface extraction reduces context size and isolates untrusted code from full source ingestion, but is **not** a formal defense against prompt injection in comments or strings.)*
4. **AST-Derived Documentation & LLM Corpus**: `nokymac doc` generates the API Portal, OpenAPI 3.1 spec, and `llms.txt` directly from parsed ASTs and the stdlib catalog.
5. **Declarative Package Policy (`nokyma.policy.json`)**: Ed25519 signatures over canonical AST hashes verify provenance, while `allow_caps` restricts which capabilities an imported package may require or mint.
6. **Batteries-Included Workspace & Self-Hosted `std/*.nk`**: **213 stdlib primitives** across 12 internal crates (plus `logos` and `serde` in `nokymac`) + **10 self-hosted `std/*.nk` modules** (`std/auth.nk`, `std/collections.nk`, `std/concurrency.nk`, `std/context.nk`, `std/http_client.nk`, `std/http_router.nk`, `std/resp.nk`, `std/result.nk`, `std/session.nk`, `std/validation.nk`).
7. **Unified Developer & Operations CLI**: 39 stable diagnostic codes (`NK0001`–`NK2900`) in **8 languages**, `nokymac explain --json`, `nokymac fmt`, `nokymac lsp`, `nokymac test` (`--json`/`--junit`), `nokymac migrate` (SQL migrations with SHA-256 drift detection), and `nokymac run --profile`.

---

## Nokyma Organization Repositories

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac`), 12 workspace crates, 10 self-hosted `std/*.nk` modules, `fmt`/`lsp`/`test`/`migrate`, Ed25519 package tooling, IDE plugins (VS Code & IntelliJ), MCP server, Versioned API Portal, and GitHub Releases. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Standalone 8-language interactive Web Playground & capability-audited execution server consuming pinned `nokymac` releases. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Showcase `.nk` applications (PetShop CQRS with PostgreSQL 16 + Outbox + MongoDB 7 + i18n, Multi-Threaded Worker Pool, Ed25519 signed packages, AOT benchmarks). |

---

## Roadmap Overview ([`ROADMAP.md`](ROADMAP.md))

```mermaid
flowchart LR
    P1_22["Phases 1–22 ✅<br/>Compiler, VM, AOT, --emit-rust,<br/>Audited Crypto, Perf, Hygiene<br/>& Gate A Alignment"] --> P23["Phase 23 · Gate B<br/>OS Sandbox Isolation<br/>& HTTP Hardening"]
    P1_22 --> P24["Phase 24 · Demo UX<br/>Browser PetShop<br/>(USER & ADMIN RBAC)"]
    P23 --> P25["Phase 25 · Gate C<br/>Neutral LLM Benchmark v2<br/>(Cost-to-Green)"]
    P25 --> P26["Phase 26 · Agent UX<br/>Full-Cycle MCP<br/>& Fix-Its"]
    P26 --> P27["Phase 27 · Gate D/E<br/>Backend Parity Matrix<br/>& Workload SLOs"]
```

---

## Documentation, Versioned API Portal & LLM Corpus

- [**Interactive Versioned API Portal (6 Domains + 10 Guides + `Ctrl+K` + EN/ES + Version Switcher)**](https://nokyma-lang.github.io/nokyma/) — Browse all **213 stdlib primitives**, 10 Language & Architecture Guides, and 10 self-hosted `std/*.nk` modules across releases.
- [**Compiler Internals (Rustdoc)**](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) — Full Rust API documentation for `nokymac` and all 12 workspace crates.
- [**LLM RAG / SFT Corpus (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](https://nokyma-lang.github.io/nokyma/llms.txt) — Compiler-verified training dataset.
- **Human Guides**: [`docs/human_ready/`](docs/human_ready/) ([Philosophy](docs/human_ready/philosophy.md) · [Tutorial](docs/human_ready/tutorial.md) · [LRM](docs/human_ready/language_reference.md) · [Benchmarks](docs/human_ready/benchmarks.md) · [Security Evidence](docs/human_ready/security_checklist_v1_1.md) · [60-Task LLM Evals](evals/RESULTS.md)).
- **AI Agent Specs**: [`docs/ai_ready/`](docs/ai_ready/) ([Compact Prompt <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [Full Prompt](docs/ai_ready/system_prompt.md) · [EBNF Grammar](docs/ai_ready/grammar.ebnf) · [Perceus Rules](docs/ai_ready/memory_rules.md) · [CLI & MCP](docs/ai_ready/diagnostics_and_cli.md)).

---

## Quick Start

```bash
# 1. Run full workspace test suite (requires PostgreSQL 16 + MongoDB 7 for live DB tests)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 2. Format, run native .nk tests (JSON / JUnit) on std/, or start the native LSP server
cargo run -- fmt --check std
cargo run -- test --json std
cargo run -- lsp

# 3. Check & explain diagnostics in 8 languages (en, es, fr, de, pt, it, ja, zh)
cargo run -- --lang en check --json std/auth.nk
cargo run -- --lang ja explain NK1201

# 4. Initialize manifest & verify Ed25519 packages
cargo run -- pkg init --name my-service --dir /tmp/my-service
cargo run -- pkg verify tests/fixtures/signed_packages/vendor/pure_pricing/lib.nk --allow-caps PURE_COMPUTATION

# 5. Compile to native ELF binary (-O3) or regenerate the API Portal
cargo run --release -- build --native -o /tmp/fib_aot tests/fixtures/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
cargo run -- doc --out docs/api std
```

> Looking for full showcase applications (PetShop CQRS, multi-threaded worker pools, signed packages, AOT benchmarks) or an interactive sandbox? See [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) and [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground).

## License

Dual-licensed under **MIT OR Apache-2.0**.