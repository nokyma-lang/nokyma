<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The LLM-Native Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v0.7.0) — The LLM-Native Systems Language</h1>

<p align="center">
  <strong>Perceus Linear Memory · Zero-Trust Capabilities · Native AOT <code>-O3</code> SIMD · Global i18n &amp; Exact Money · Canonical <code>fmt</code> / <code>lsp</code> / <code>test</code> · Ed25519 Registry · Native MCP</strong>
</p>

---

## Why LLMs (and Engineering Teams) Choose Nokyma

Nokyma (`.nk`) is engineered from first principles for **LLM-to-LLM collaboration** and **human-auditable production systems**:

1. **Memory & Transaction Safety Without Lifetime Wrestling**: Perceus linear ownership (`unique` + deterministic `PERCEUS_DROP`) automatically issues `ROLLBACK` on `PgTx`/`KvTx`, HTTP `500` on `HttpReply`, and requeue/DLQ on `QueueMsg` — zero garbage collector and zero `'a` / `Arc<Mutex<T>>` friction.
2. **Native LLM-to-LLM Contract Protocol (Anti Prompt-Injection)**: `requires` / `ensures` / `where` + `nokymac inspect --json` + `nokymac mcp` let Agent A hand Agent B **only verified interfaces** — cutting context tokens by ~90% without reading untrusted implementations.
3. **Zero-Trust Supply Chain Against Untrusted Agent Code**: Ed25519 (RFC 8032) AST-anchored packages + `nokyma.toml` / `nokyma.lock` + `allow_caps = ["PURE_COMPUTATION"]` mathematically guarantee a third-party package cannot read secrets or open sockets.
4. **Batteries-Included Production Runtime (Zero Bloat)**: 170 stdlib primitives across 11 zero-dependency crates (`JsonDoc` `O(1)`, PostgreSQL + Outbox + MongoDB, HTTP, Queue, SFTP, Email, exact ISO 4217 `Money`, 13 CLDR locales, 22 IANA TZs with DST) + Native AOT `-O3` SIMD matching Rust (`98.8 ms` vs `98.9 ms`, `1.8x` faster than Go, `52x`–`641x` faster than Python).
5. **Deterministic Self-Healing Loop & Complete DX**: 39 stable diagnostic codes (`NK0001`–`NK2900`) in **8 languages**, `nokymac explain --json`, canonical `nokymac fmt`, native `nokymac lsp`, first-class `nokymac test` (`--json`/`--junit`), and a navigable Javadoc/Rustdoc-style API Portal.

---

## Nokyma Organization Repositories

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac`), 11 zero-dependency stdlib crates, `fmt`/`lsp`/`test`, Ed25519 registry, MCP server, API Portal v2, and GitHub Releases. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Standalone 8-language interactive Web Playground & sandboxed execution server consuming `nokymac` releases. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Production `.nk` applications (PetShop CQRS with PostgreSQL 16 + Outbox + MongoDB 7 + 8-language i18n, Ed25519 signed packages, AOT benchmarks). |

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
    P7 --> P8["Phase 8 🚧<br/>Map/Result/?, TLS 1.3,<br/>VS Code & IntelliJ"]
```

---

## Documentation, Navigable API Portal & LLM Corpus

- [**Interactive API Portal v2 (Sidebar + `Ctrl+K` Search)**](https://nokyma-lang.github.io/nokyma/) — Browse all **170 stdlib primitives**, `.nk` module contracts, and OpenAPI 3.1 endpoints.
- [**Compiler Internals (Rustdoc)**](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) — Full Rust API documentation for `nokymac` and all 11 crates.
- [**LLM RAG / SFT Corpus (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](https://nokyma-lang.github.io/nokyma/llms.txt) — Compiler-verified training dataset.
- **Human Guides**: [`docs/human_ready/`](docs/human_ready/) ([Philosophy](docs/human_ready/philosophy.md) · [Tutorial](docs/human_ready/tutorial.md) · [LRM](docs/human_ready/language_reference.md) · [Benchmarks](docs/human_ready/benchmarks.md)).
- **AI Agent Specs**: [`docs/ai_ready/`](docs/ai_ready/) ([System Prompt](docs/ai_ready/system_prompt.md) · [EBNF Grammar](docs/ai_ready/grammar.ebnf) · [Perceus Rules](docs/ai_ready/memory_rules.md) · [CLI & MCP](docs/ai_ready/diagnostics_and_cli.md)).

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