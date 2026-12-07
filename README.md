<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The LLM-Native Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v0.10.0) — The LLM-Native Systems Language</h1>

<p align="center">
  <strong>Perceus Linear Memory · Zero-Trust Capabilities · Native AOT <code>-O3</code> SIMD · Global i18n &amp; Exact Money · Canonical <code>fmt</code> / <code>lsp</code> / <code>test</code> · Ed25519 Registry · Native MCP</strong>
</p>

---

## Why LLMs (and Engineering Teams) Choose Nokyma

Nokyma (`.nk`) is engineered from first principles for **LLM-to-LLM collaboration** and **human-auditable production systems**:

1. **Memory & Transaction Safety Without Lifetime Wrestling**: Perceus linear ownership (`unique` + deterministic `PERCEUS_DROP`) automatically issues `ROLLBACK` on `PgTx`/`KvTx`, HTTP `500` on `HttpReply`, and requeue/DLQ on `QueueMsg` — zero garbage collector and zero `'a` / `Arc<Mutex<T>>` friction.
2. **Explicit Errors (`Result` + `?` + Exhaustive `match`) — Zero Hidden Exceptions**: Nokyma intentionally omits `try/catch/throw`. Every recoverable failure is visible in the function signature, checked exhaustively at compile time, and propagated with `?` without stack-unwinding overhead.
3. **Native LLM-to-LLM Contract Protocol (Anti Prompt-Injection)**: `requires` / `ensures` / `where` + `nokymac inspect --json` + `nokymac mcp` let Agent A hand Agent B **only verified interfaces** — cutting context tokens by ~90% without reading untrusted implementations.
4. **Zero-Drift Code, OpenAPI & LLM Corpus**: `nokymac doc` emits the versioned human API Portal, OpenAPI 3.1 spec, and `llms.txt` directly from the verified AST — making stale documentation structurally impossible.
5. **Zero-Trust Supply Chain & Deterministic Auditing**: Ed25519 (RFC 8032) AST-anchored packages + `nokyma.toml` / `nokyma.lock` + `allow_caps = ["PURE_COMPUTATION"]` + CI-verified multi-stage `ConfigCap` (`check-config`) + canonical JSON ensure deterministic, auditable builds for regulated industries.
6. **Zero Framework Fatigue & Single Source of Truth (`where`)**: One canonical formatter, test runner, error model, capability model, and zero-reflection validation system (`where` constraints drive runtime checks, OpenAPI 3.1 schemas, and LLM contracts simultaneously — eliminating library hallucination).
7. **Batteries-Included Production Runtime (Zero Bloat)**: **183 stdlib primitives** grouped by functional domain across zero-dependency crates + self-hosted `std/*.nk` + Native AOT `-O3` SIMD (`1.4 MB` stripped ELF, `8 ms` / 1,000 enterprise quotes).
8. **Deterministic Self-Healing Loop & Complete DX**: 39 stable diagnostic codes (`NK0001`–`NK2900`) in **8 languages**, `nokymac explain --json`, canonical `nokymac fmt`, native `nokymac lsp`, VS Code & IntelliJ plugins, first-class `nokymac test` (`--json`/`--junit`), and a versioned API Portal.

### Architecture: Minimal Host Kernel (Rust) vs Protocols, Stdlib & Apps (Nokyma `.nk`)
- **Host Compiler & Minimal Kernel (Rust)**: The `nokymac` compiler (lexer, parser, type & Perceus checker, VM, C11 AOT backend), CLI tooling (`fmt`, `lsp`, `test`, `doc`, `mcp`, `pkg`), and the zero-dependency OS/crypto kernel (`crates/nokyma-*`) — just as CPython is written in C and V8 in C++.
- **Native Nokyma (`.nk`)**: Business applications, PetShop CQRS microservices, signed vendor libraries, native `test "..."` suites, and growing self-hosted `std/*.nk` modules & native protocols (`std/result.nk`, `std/collections.nk`, `std/http_client.nk`, `std/resp.nk`, `std/validation.nk`).

---

## Nokyma Organization Repositories

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac`), zero-dependency kernel crates, self-hosted `std/*.nk`, `fmt`/`lsp`/`test`, Ed25519 registry, IDE plugins (VS Code & IntelliJ), MCP server, Versioned API Portal, and GitHub Releases. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Standalone 8-language interactive Web Playground & sandboxed execution server consuming `nokymac` releases. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Production `.nk` applications (PetShop CQRS with PostgreSQL 16 + Outbox + MongoDB 7 + 8-language i18n + its own OpenAPI 3.1 docs, Ed25519 signed packages, AOT benchmarks). |

---

## Roadmap Overview ([`ROADMAP.md`](ROADMAP.md))

```mermaid
flowchart LR
    P1["Phase 1 ✅<br/>Core Compiler<br/>(Perceus, ADTs, VM)"] --> P2["Phase 2 ✅<br/>Runtime, CQRS & MCP"]
    P2 --> P3["Phase 3 ✅<br/>OpenAPI, ConfigCap,<br/>JsonDoc & Corpus"]
    P3 --> P4["Phase 4 ✅<br/>Workspace, AOT -O3<br/>& Ed25519 Policy"]
    P4 --> P5["Phase 5 ✅<br/>Web Playground<br/>& Machine CLI"]
    P5 --> P6["Phase 6 ✅<br/>Global i18n, Money<br/>& 8-Lang NKxxxx"]
    P6 --> P7["Phase 7 ✅<br/>Portal v2, fmt, lsp,<br/>test & Registry"]
    P7 --> P8["Phase 8 ✅<br/>Map/Result/?, TLS 1.3,<br/>VS Code & IntelliJ"]
    P8 --> P9["Phase 9 ✅<br/>Full-Stack AOT, PgPool,<br/>Observability & std.nk"]
    P9 --> P10["Phase 10 ✅<br/>Native Protocols, i18n<br/>Validation & Live AOT HTTP"]
```

---

## Documentation, Versioned API Portal & LLM Corpus

- [**Interactive Versioned API Portal (6 Domains + `Ctrl+K` + EN/ES + Version Switcher)**](https://nokyma-lang.github.io/nokyma/) — Browse all **202 stdlib primitives**, Language Guide, Don't Panic Error Cookbook, and self-hosted `std/*.nk` modules across releases (`/v0.10.0/`, `/v0.9.0/`, `/v0.8.0/`, `/v0.7.0/`, `/latest/`).
- [**Compiler Internals (Rustdoc)**](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) — Full Rust API documentation for `nokymac` and all 11 crates.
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