<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The LLM-Native Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v1.0.0 GA) — The LLM-Native Systems Language</h1>

<p align="center">
  <strong>Perceus Linear Memory · Zero-Trust Capabilities · Native AOT <code>-O3</code> pthreads &amp; SIMD · JWT/RBAC · Generics &amp; Closures · SQL Migrations · Profiler &amp; Stack Traces · Native MCP</strong>
</p>

```bash
# One-line install (Linux x86_64 with SHA-256 verification)
curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh
```

---

## Why LLMs (and Engineering Teams) Choose Nokyma

Nokyma (`.nk`) is engineered from first principles for **LLM-to-LLM collaboration** and **human-auditable production systems**:

1. **Memory & Transaction Safety Without Lifetime Wrestling**: Perceus linear ownership (`unique` + deterministic `PERCEUS_DROP`) automatically issues `ROLLBACK` on `PgTx`/`KvTx`, HTTP `500` on `HttpReply`, and requeue/DLQ on `QueueMsg` — zero garbage collector and zero `'a` / `Arc<Mutex<T>>` friction.
2. **Explicit Errors (`Result` + `?` + Exhaustive `match`) — Zero Hidden Exceptions**: Nokyma intentionally omits `try/catch/throw`. Every recoverable failure is visible in the function signature, checked exhaustively at compile time, and propagated with `?` without stack-unwinding overhead.
3. **Native LLM-to-LLM Contract Protocol (Anti Prompt-Injection)**: `requires` / `ensures` / `where` + `nokymac inspect --json` + `nokymac mcp` let Agent A hand Agent B **only verified interfaces** — cutting context tokens by ~90% without reading untrusted implementations.
4. **Zero-Drift Code, OpenAPI & LLM Corpus**: `nokymac doc` emits the versioned human API Portal, OpenAPI 3.1 spec, and `llms.txt` directly from the verified AST — making stale documentation structurally impossible.
5. **Zero-Trust Supply Chain & Deterministic Auditing**: Ed25519 (RFC 8032) AST-anchored packages + `nokyma.toml` / `nokyma.lock` + `allow_caps = ["PURE_COMPUTATION"]` + CI-verified multi-stage `ConfigCap` (`check-config`) + canonical JSON ensure deterministic, auditable builds for regulated industries.
6. **Zero Framework Fatigue & Single Source of Truth (`where`)**: One canonical formatter, test runner, error model, capability model, zero-reflection i18n validation (`std/validation.nk`), zero-dep RFC 7519 JWT/RBAC (`std/auth.nk`), and stateless `RequestContext` (`std/context.nk`) — eliminating library hallucination.
7. **Share-Nothing Native AOT Multithreading (`pthreads`)**: `sync { spawn ... }` + `channel_bounded(cap)` + `recv_timeout_or` compile directly to OS-level POSIX `pthreads` with atomic Perceus refcounting — zero `Mutex` deadlocks, zero data races, and zero `async/await` function coloring.
8. **Built-In Enterprise Operations (`migrate`, Stack Traces & `--profile`)**: Transactional SQL schema migrations with SHA-256 drift detection (`nokymac migrate up|status|verify`), VM & Native AOT runtime stack traces, and per-function + Perceus memory reuse profiling (`nokymac run --profile`) — all in one zero-bloat binary.
9. **Batteries-Included Production Runtime (Zero Bloat)**: **212 stdlib primitives** across 12 zero-dependency crates + **9 self-hosted `std/*.nk` modules** (with user-defined generics `[T, E]` & first-class closures `(x) => expr`) + Native AOT `-O3` SIMD (`1.4 MB` stripped ELF).
10. **Deterministic Self-Healing Loop & Complete DX**: 39 stable diagnostic codes (`NK0001`–`NK2900`) in **8 languages**, `nokymac explain --json`, canonical `nokymac fmt`, native `nokymac lsp`, VS Code & IntelliJ plugins, first-class `nokymac test` (`--json`/`--junit`), and a versioned API Portal.

### Architecture: Minimal Host Kernel (Rust) vs Protocols, Stdlib & Apps (Nokyma `.nk`)
- **Host Compiler & Minimal Kernel (Rust)**: The `nokymac` compiler (lexer, parser, type & Perceus checker, VM, C11 AOT `pthreads` backend), CLI tooling (`fmt`, `lsp`, `test`, `doc`, `mcp`, `pkg`, `migrate`), and the zero-dependency OS/crypto kernel (`crates/nokyma-*`).
- **Native Nokyma (`.nk`)**: Business applications, PetShop CQRS microservices, signed vendor libraries, native `test "..."` suites, and 9 self-hosted `std/*.nk` modules (`std/auth.nk`, `std/collections.nk`, `std/concurrency.nk`, `std/context.nk`, `std/http_client.nk`, `std/resp.nk`, `std/result.nk`, `std/session.nk`, `std/validation.nk`).

---

## Nokyma Organization Repositories

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac`), 12 zero-dependency kernel crates, 9 self-hosted `std/*.nk` modules, `fmt`/`lsp`/`test`/`migrate`, Ed25519 registry, IDE plugins (VS Code & IntelliJ), MCP server, Versioned API Portal, and GitHub Releases. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Standalone 8-language interactive Web Playground & sandboxed execution server consuming `nokymac` releases. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Production `.nk` applications (PetShop CQRS with PostgreSQL 16 + Outbox + MongoDB 7 + JWT/RBAC + 8-language i18n, Multi-Threaded Worker Pool, Ed25519 signed packages, AOT benchmarks). |

---

## Roadmap Overview ([`ROADMAP.md`](ROADMAP.md))

```mermaid
flowchart LR
    P1["Phase 1 ✅<br/>Core Compiler"] --> P2["Phase 2 ✅<br/>Runtime & MCP"]
    P2 --> P3["Phase 3 ✅<br/>OpenAPI & Corpus"]
    P3 --> P4["Phase 4 ✅<br/>AOT -O3 & Ed25519"]
    P4 --> P5["Phase 5 ✅<br/>Web Playground"]
    P5 --> P6["Phase 6 ✅<br/>Global i18n & Money"]
    P6 --> P7["Phase 7 ✅<br/>fmt, lsp, test"]
    P7 --> P8["Phase 8 ✅<br/>Map/?, TLS, IDEs"]
    P8 --> P9["Phase 9 ✅<br/>Full-Stack AOT"]
    P9 --> P10["Phase 10 ✅<br/>Native Protocols"]
    P10 --> P11["Phase 11 ✅<br/>JWT, Generics & Closures"]
    P11 --> P12["Phase 12 ✅<br/>AOT pthreads, Migrate<br/>& v1.0.0 GA"]
```

---

## Documentation, Versioned API Portal & LLM Corpus

- [**Interactive Versioned API Portal (6 Domains + 10 Guides + `Ctrl+K` + EN/ES + Version Switcher)**](https://nokyma-lang.github.io/nokyma/) — Browse all **212 stdlib primitives**, 10 Language & Architecture Guides, and 9 self-hosted `std/*.nk` modules across releases (`/v1.0.0/`, `/v1.0.0-rc1/`, `/v0.10.0/`, `/v0.9.0/`, `/v0.8.0/`, `/v0.7.0/`, `/latest/`).
- [**Compiler Internals (Rustdoc)**](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) — Full Rust API documentation for `nokymac` and all 12 workspace crates.
- [**LLM RAG / SFT Corpus (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](https://nokyma-lang.github.io/nokyma/llms.txt) — Compiler-verified training dataset.
- **Human Guides**: [`docs/human_ready/`](docs/human_ready/) ([Philosophy](docs/human_ready/philosophy.md) · [Tutorial](docs/human_ready/tutorial.md) · [LRM](docs/human_ready/language_reference.md) · [Benchmarks](docs/human_ready/benchmarks.md)).
- **AI Agent Specs**: [`docs/ai_ready/`](docs/ai_ready/) ([Compact Prompt <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [Full Prompt](docs/ai_ready/system_prompt.md) · [EBNF Grammar](docs/ai_ready/grammar.ebnf) · [Perceus Rules](docs/ai_ready/memory_rules.md) · [CLI & MCP](docs/ai_ready/diagnostics_and_cli.md)).

---

## Quick Start

```bash
# 1. Run full workspace test suite (28 integration suites + doctests)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 2. Format, run native .nk tests (JSON / JUnit), or start the native LSP server
cargo run -- fmt --check demo/native_tests
cargo run -- test --json demo/native_tests
cargo run -- lsp

# 3. Check, run & explain diagnostics in 8 languages (en, es, fr, de, pt, it, ja, zh)
cargo run -- --lang en check --json demo/pet_shop/server.nk
cargo run -- --lang ja explain NK1201

# 4. Initialize manifest, publish & fetch Ed25519-signed packages
cargo run -- pkg init --name my-service --dir /tmp/my-service
cargo run -- pkg verify demo/signed_packages/vendor/pure_pricing/lib.nk --allow-caps PURE_COMPUTATION

# 5. Compile to native ELF binary (-O3 SIMD) or regenerate the API Portal v2
cargo run --release -- build --native -o /tmp/fib_aot demo/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
cargo run -- doc --out docs/api demo
```

## License

Dual-licensed under **MIT OR Apache-2.0**.