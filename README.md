<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The LLM-Native Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v1.0.1 — Technical Preview / Pre-Audit)</h1>

<p align="center">
  <strong>Perceus Linear Ownership · Explicit Capabilities · Native C11 AOT (<code>-O3</code>, pthreads) · Explicit <code>Result</code>/<code>?</code> · Generics &amp; Closures · SQL Migrations · Profiler &amp; Stack Traces · Native MCP</strong>
</p>

> [!WARNING]
> **Status: Technical Preview (Pre-Audit).** Nokyma `v1.0.x` is an active language, compiler, and runtime prototype under security & soundness hardening ([Phases 13–17 Roadmap](https://github.com/nokyma-lang/nokyma/issues/62)). It has **not** undergone an external cryptographic or memory-safety audit and is **not** recommended for untrusted internet-facing production workloads until Phase 14–16 hardening completes.

```bash
# One-line install (Linux x86_64 with SHA-256 verification)
curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh
```

---

## Verification Matrix: Compile-Time vs Runtime Guarantees

Nokyma separates **static (compile-time)** guarantees from **dynamic (runtime)** checks. This table reflects the exact state of `nokymac v1.0.1`:

| Property | Enforced At | Current Implementation & Limitations |
| :--- | :--- | :--- |
| **Linear resource consumption (`unique`)** | **Compile time** (`TypeChecker`) + **Runtime** (`PERCEUS_DROP`) | Static use-after-move detection on `PgTx`, `KvTx`, `HttpReply`, `QueueMsg`. Unconsumed handles trigger automatic `ROLLBACK` / HTTP `500` / requeue on scope exit. |
| **Capability typing (`FsCap`, `NetCap`, `EnvCap`, …)** | **Compile time** (type signatures & `inspect`) | Functions cannot call I/O primitives without receiving the corresponding capability parameter; `nokymac inspect --json` statically extracts required & minted capabilities. |
| **Import path confinement** | **Compile time** (`frontend::loader`) | `import` paths are confined to the project root, `std/`, and explicitly declared `nokyma.policy.json` dependency directories (blocks absolute paths, `..` traversal, and non-`.nk` files). |
| **Contracts (`requires`, `ensures`, `where`)** | **Runtime** (IR assertions) | Lowered into runtime `Assert` checks on function entry/exit and parameter binding — **not** statically proved by an SMT solver. |
| **Exhaustive `match` & `?` error propagation** | **Compile time** (`TypeChecker`) | No `try/catch/throw`; `Result`-like ADTs (including `PgCommitResult`, `JsonParseResult`, `HttpResult`) are checked for variant exhaustiveness. |
| **Package signatures (`Ed25519`) & `allow_caps`** | **Compile time** (`pkg verify` / `nokyma.policy.json`) | Ed25519 proves **author provenance & AST integrity**; the compiler independently enforces `allow_caps` (e.g. `PURE_COMPUTATION`). Currently uses custom Ed25519 implementation (migration to audited `ed25519-dalek` planned in Phase 14.1). |
| **TLS / HTTPS (`https://`)** | **Runtime** | Currently delegates TLS connections to the host `openssl` binary (migration to audited in-process `rustls` + `webpki-roots` planned in Phase 14.2). |
| **Multithreading (`sync { spawn }`, channels)** | **Runtime** (OS `pthreads` in C11 AOT / Rust threads in VM) | Message-passing channels (`channel_bounded`, `recv_timeout_or`) with atomic Perceus refcounting; full `Send`/capture soundness enforcement planned in Phase 15.1. |
| **C11 AOT backend (`--native`)** | **Compile time → Native ELF** | Compiles core language, Perceus RC, structs/enums, closures, and `pthreads` to C11 (`-O3`). Full HTTP/PG/Mongo runtime parity in AOT is staged for Phase 16. |

---

## Core Design Pillars

1. **Linear Ownership Without Lifetime Annotations**: Perceus ownership (`unique` + deterministic `PERCEUS_DROP`) automatically issues `ROLLBACK` on `PgTx`/`KvTx`, HTTP `500` on `HttpReply`, and requeue/DLQ on `QueueMsg` — without a tracing GC or lifetime annotations.
2. **Explicit Errors (`Result` + `?` + Exhaustive `match`)**: Nokyma omits `try/catch/throw`. Recoverable failures — including `pg_commit(tx) -> PgCommitResult` — are explicit sum types checked at compile time.
3. **Structured LLM-to-LLM Interface Extraction**: `nokymac inspect --json` and `nokymac mcp` emit typed module manifests (signatures, contracts, and capability profiles) so an agent can inspect interfaces with far fewer tokens than reading full implementations. *(Note: interface extraction reduces context size and isolates untrusted code from full source ingestion, but is **not** a formal defense against prompt injection in comments or strings.)*
4. **AST-Derived Documentation & LLM Corpus**: `nokymac doc` generates the API Portal, OpenAPI 3.1 spec, and `llms.txt` directly from parsed ASTs and the stdlib catalog.
5. **Declarative Package Policy (`nokyma.policy.json`)**: Ed25519 signatures over canonical AST hashes verify provenance, while `allow_caps` restricts which capabilities an imported package may require or mint.
6. **Batteries-Included Workspace & Self-Hosted `std/*.nk`**: **212 stdlib primitives** across 12 internal crates (plus `logos` and `serde` in `nokymac`) + **9 self-hosted `std/*.nk` modules** (`std/auth.nk`, `std/collections.nk`, `std/concurrency.nk`, `std/context.nk`, `std/http_client.nk`, `std/resp.nk`, `std/result.nk`, `std/session.nk`, `std/validation.nk`).
7. **Unified Developer & Operations CLI**: 39 stable diagnostic codes (`NK0001`–`NK2900`) in **8 languages**, `nokymac explain --json`, `nokymac fmt`, `nokymac lsp`, `nokymac test` (`--json`/`--junit`), `nokymac migrate` (SQL migrations with SHA-256 drift detection), and `nokymac run --profile`.

---

## Nokyma Organization Repositories

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac`), 12 workspace crates, 9 self-hosted `std/*.nk` modules, `fmt`/`lsp`/`test`/`migrate`, Ed25519 package tooling, IDE plugins (VS Code & IntelliJ), MCP server, Versioned API Portal, and GitHub Releases. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Standalone 8-language interactive Web Playground & capability-audited execution server consuming pinned `nokymac` releases. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Showcase `.nk` applications (PetShop CQRS with PostgreSQL 16 + Outbox + MongoDB 7 + i18n, Multi-Threaded Worker Pool, Ed25519 signed packages, AOT benchmarks). |

---

## Roadmap Overview ([`ROADMAP.md`](ROADMAP.md) · [Post-Audit Epic `#62`](https://github.com/nokyma-lang/nokyma/issues/62))

```mermaid
flowchart LR
    P1["Phases 1–12 ✅<br/>Core Compiler, VM,<br/>AOT, Stdlib & v1.0 Preview"] --> P13["Phase 13 🚧<br/>P0 Containment,<br/>Sandbox & Honesty"]
    P13 --> P14["Phase 14<br/>Audited Crypto,<br/>rustls & HTTP/SQL"]
    P14 --> P15["Phase 15<br/>Type/Send Soundness<br/>& Linear Drops"]
    P15 --> P16["Phase 16<br/>AOT & Runtime<br/>Hardening"]
    P16 --> P17["Phase 17<br/>Formal Verification<br/>& Zero-Dep Sovereignty"]
```

---

## Documentation, Versioned API Portal & LLM Corpus

- [**Interactive Versioned API Portal (6 Domains + 10 Guides + `Ctrl+K` + EN/ES + Version Switcher)**](https://nokyma-lang.github.io/nokyma/) — Browse all **212 stdlib primitives**, 10 Language & Architecture Guides, and 9 self-hosted `std/*.nk` modules across releases.
- [**Compiler Internals (Rustdoc)**](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) — Full Rust API documentation for `nokymac` and all 12 workspace crates.
- [**LLM RAG / SFT Corpus (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](https://nokyma-lang.github.io/nokyma/llms.txt) — Compiler-verified training dataset.
- **Human Guides**: [`docs/human_ready/`](docs/human_ready/) ([Philosophy](docs/human_ready/philosophy.md) · [Tutorial](docs/human_ready/tutorial.md) · [LRM](docs/human_ready/language_reference.md) · [Benchmarks](docs/human_ready/benchmarks.md) · [60-Task LLM Evals](evals/RESULTS.md)).
- **AI Agent Specs**: [`docs/ai_ready/`](docs/ai_ready/) ([Compact Prompt <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [Full Prompt](docs/ai_ready/system_prompt.md) · [EBNF Grammar](docs/ai_ready/grammar.ebnf) · [Perceus Rules](docs/ai_ready/memory_rules.md) · [CLI & MCP](docs/ai_ready/diagnostics_and_cli.md)).

---

## Quick Start

```bash
# 1. Run full workspace test suite (requires PostgreSQL 16 + MongoDB 7 for live DB tests)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 2. Format, run native .nk tests (JSON / JUnit), or start the native LSP server
cargo run -- fmt --check demo/native_tests
cargo run -- test --json demo/native_tests
cargo run -- lsp

# 3. Check, run & explain diagnostics in 8 languages (en, es, fr, de, pt, it, ja, zh)
cargo run -- --lang en check --json demo/pet_shop/server.nk
cargo run -- --lang ja explain NK1201

# 4. Initialize manifest, sign & verify Ed25519 packages
cargo run -- pkg init --name my-service --dir /tmp/my-service
cargo run -- pkg verify demo/signed_packages/vendor/pure_pricing/lib.nk --allow-caps PURE_COMPUTATION

# 5. Compile to native ELF binary (-O3) or regenerate the API Portal
cargo run --release -- build --native -o /tmp/fib_aot demo/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
cargo run -- doc --out docs/api std
```

## License

Dual-licensed under **MIT OR Apache-2.0**.