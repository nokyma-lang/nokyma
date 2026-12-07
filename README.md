<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

# Nokyma (`nokymac` v0.6.0) — AI-First Systems Language, Native AOT Compiler & Global i18n Runtime

**Nokyma** (`.nk`) is an **AI-First systems programming language** and zero-bloat Rust workspace designed for deterministic LLM code generation and effortless human auditability:

- **Perceus Linear Memory**: zero garbage collector, zero manual lifetime annotations, deterministic `PERCEUS_DROP` RAII cleanup.
- **Liskov Interface Contracts**: `interface` / `impl` with statically & dynamically verified `requires`, `ensures`, and refined `where` types.
- **Zero-Trust Object Capabilities**: no ambient authority — every I/O boundary requires an explicit capability (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `ClockCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`).
- **Native AOT (`-O3` SIMD)**: compiles `.nk` directly to native ELF binaries matching Rust speed (`98.8 ms` vs `98.9 ms`), `1.8x` faster than Go, and `52x`–`641x` faster than Python 3.12 ([benchmarks](docs/human_ready/benchmarks.md)).
- **Global i18n & Exact Money (`nokyma-i18n`)**: **8-language compiler diagnostics** (`NK0001`–`NK2900` in `en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`), `nokymac explain`, exact ISO 4217 integer `Money`, 13 CLDR locales, 22 IANA time zones with DST, CLDR plurals, ICU messages, and RFC 4647 `Accept-Language` negotiation.
- **Supply-Chain & AI-Agent Protocol**: Ed25519 (RFC 8032) AST-anchored signed packages with `nokyma.policy.json`, native **MCP JSON-RPC 2.0 server** (`nokymac mcp`), and auto-generated LLM training corpora (`llms-full.txt`, `llm_training_examples.jsonl`).

---

## Nokyma Organization Repositories

The [`nokyma-lang`](https://github.com/nokyma-lang) ecosystem follows a **Hybrid Monorepo + Satellite Consumers** topology:

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac`), 11 zero-dependency stdlib/runtime crates (`crates/nokyma-*`), MCP server, `nokymac doc` portal, and GitHub Releases (`nokymac` binaries). |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Standalone 8-language interactive Web Playground, sandboxed compiler server, and Docker image consuming `nokymac` releases. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Production showcase applications written in `.nk` (PetShop CQRS API with PostgreSQL 16 + Transactional Outbox + MongoDB 7 + 8-language i18n) consuming `nokymac` as an external user. |

---

## Why Nokyma for Production & Multi-Agent Swarms?

| Production Challenge | Traditional Languages (C++/Java/Python/JS) | **Nokyma (`nokymac` v0.6.0)** |
| :--- | :--- | :--- |
| **CPU & SIMD Throughput** | Python is 50x–600x slower; C++ sacrifices memory safety | **`nokymac build --native` (`-O3` SIMD + Perceus Zero-Copy)**: Rust parity (`98.8 ms` vs `98.9 ms`), `1.8x` faster than Go, `52x`–`641x` faster than Python ([benchmarks](docs/human_ready/benchmarks.md)) |
| **Global i18n & Exact Money** | `Float` breaks cents; time zones & plurals require heavy third-party deps | **`crates/nokyma-i18n` (0 deps)**: 13 CLDR locales, exact ISO 4217 `Money` (`i64` minor units + `i128` HALF-EVEN + lossless `allocate`), 22 IANA TZs with DST, `ClockCap`, CLDR plurals, ICU messages, `Accept-Language` |
| **Multi-Language LLM Diagnostics** | Ad-hoc single-language errors without stable machine codes | **39 stable codes `NK0001`–`NK2900` in 8 languages** (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`), human-readable type printer, `nokymac explain <NKxxxx>`, `nokymac run --json` |
| **Supply-Chain Attacks** | Malicious `npm`/`pip` packages steal secrets at import time | **Ed25519 (RFC 8032) signed packages anchored to canonical AST hash + `nokyma.policy.json`** (`allow_caps = ["PURE_COMPUTATION"]` rejects unauthorized capabilities before compiling) |
| **Ambient Authority** | Any library can read `/etc` or open sockets silently | **Object-Capability Security** decoupled into zero-dependency [`crates/nokyma-*`](crates/README.md) |
| **JSON / SQL Performance & HTTP** | Hidden re-parsing or hand-escaped JSON strings | **Single-pass `JsonDoc` (`O(log K)` / `O(1)`)** + **`pg_query_doc` over connection pool** + **`reply \|> http_json(status, Struct)`** with automatic OpenAPI 3.1 schemas |
| **Leaked Transactions / Sockets / Queues** | Forgotten `try/catch/finally` leaves locks hanging or drops jobs | **Deterministic Perceus RAII**: early `return` triggers `PERCEUS_DROP`, automatically issuing **`ROLLBACK` on `PgTx`/`KvTx`**, **HTTP 500 on `HttpReply`**, and **requeue/DLQ on `QueueMsg`** |
| **AI Agent Tooling & Training** | Reading thousands of lines (prompt-injection risk) and stale docs | **`nokymac mcp` (with `lang` & `nokyma_explain`) + `nokymac inspect`**, compiled `///` doctests, and auto-generated **`llms-full.txt` + `llm_training_examples.jsonl`** |

---

## Roadmap Overview ([`ROADMAP.md`](ROADMAP.md))

```mermaid
flowchart LR
    P1["Phase 1 ✅<br/>Core nokymac<br/>(Perceus, Linearity,<br/>ADTs, Bytecode VM)"] --> P2["Phase 2 ✅<br/>Runtime, CQRS & MCP<br/>(Liskov, Caps, PG+Mongo,<br/>HTTP/Queue/SFTP/Email)"]
    P2 --> P3["Phase 3 ✅<br/>Ergonomics & Corpus<br/>(http_json + OpenAPI,<br/>ConfigCap, JsonDoc O(1))"]
    P3 --> P4["Phase 4 ✅<br/>Workspace, AOT & Ed25519<br/>(Crates nokyma-*, -O3 SIMD,<br/>nokyma.policy.json)"]
    P4 --> P5["Phase 5 ✅<br/>Web Playground<br/>(8-lang UI, Sandbox,<br/>run --json, Docker)"]
    P5 --> P6["Phase 6 ✅<br/>Global i18n & Money<br/>(NKxxxx 8 langs, CLDR,<br/>ISO 4217, 169 stdlib)"]
    P6 --> P7["Phase 7 🚧<br/>DX & Ecosystem<br/>(fmt, lsp, test,<br/>Registry & GPU)"]
```

See full milestone traceability in [**`ROADMAP.md`**](ROADMAP.md) ([Español](ROADMAP.es.md)) and the decoupled crate architecture in [**`crates/README.md`**](crates/README.md).

---

## Documentation, API Portal & LLM Corpus

### API Reference, OpenAPI 3.1 & LLM Corpus ([`docs/api/`](docs/api/)) — *Auto-generated by `nokymac doc` + GitHub Pages*
- [**Interactive HTML Portal**](https://nokyma-lang.github.io/nokyma/) ([`docs/api/index.html`](docs/api/index.html)) — Instant search across **169 stdlib primitives**, `.nk` contracts, and REST routes.
- [**OpenAPI 3.1 Specification (`docs/api/openapi.json`)**](docs/api/openapi.json) — Static `components.schemas` extracted from `http_json` structs.
- [**LLM RAG / Fine-Tuning Corpus (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](docs/api/llms.txt) — Compiler-verified training dataset (**192 JSONL examples**).
- [**Stdlib Reference (`docs/api/stdlib_reference.md`)**](docs/api/stdlib_reference.md) and [**Module Manifests (`docs/api/modules_reference.md`)**](docs/api/modules_reference.md).

### For Humans ([`docs/human_ready/`](docs/human_ready/))
- [**AI-First Philosophy**](docs/human_ready/philosophy.md) · [**Quick Tutorial**](docs/human_ready/tutorial.md) · [**Language Reference Manual**](docs/human_ready/language_reference.md) · [**Workspace & AOT Architecture**](docs/human_ready/architecture.md) · [**Benchmarks vs C/Rust/Go/Python**](docs/human_ready/benchmarks.md) · [**Contributing & Strategy**](docs/human_ready/roadmap_and_contributing.md).

### For AI Agents & LLMs ([`docs/ai_ready/`](docs/ai_ready/))
- [**AI-Ready Index (`docs/ai_ready/README.md`)**](docs/ai_ready/README.md) · [**System Prompt & Stdlib**](docs/ai_ready/system_prompt.md) · [**EBNF Grammar**](docs/ai_ready/grammar.ebnf) · [**Perceus Memory Rules**](docs/ai_ready/memory_rules.md) · [**CLI, `build`, `pkg` & MCP Contract**](docs/ai_ready/diagnostics_and_cli.md).

---

## Quick Start

**Requirements:** Rust (`cargo`) and a C11 compiler (`gcc`/`cc` for `--native`) — **0 external dependencies** across all `crates/nokyma-*` crates, and only `logos` + `serde` in root `nokymac`.

```bash
# 1. Run the full Cargo workspace test suite (25 integration suites + doctests)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 2. Check, run & explain diagnostics in 8 languages (en, es, fr, de, pt, it, ja, zh)
cargo run -- --lang en check --json demo/pet_shop/server.nk
cargo run -- --lang ja explain NK1201
cargo run -- run --json demo/aot_benchmarks/fib_collatz.nk

# 3. Compile to native ELF binary (-O3 SIMD) & run benchmarks vs C, Rust, Go, Python
cargo run --release -- build --native -o /tmp/fib_aot demo/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
bash benches/run_benchmarks.sh

# 4. Verify Ed25519 signed packages & capability policy
cargo run -- pkg verify demo/signed_packages/vendor/pure_pricing/lib.nk --allow-caps PURE_COMPUTATION
cargo run -- run demo/signed_packages/app/main.nk

# 5. Launch full PetShop CQRS + Web Playground Docker stack (API :8080, Playground :8090)
docker compose up -d --build

# 6. Regenerate API Docs Portal + LLM JSONL Corpus, or start the MCP JSON-RPC 2.0 server
cargo run -- doc --out docs/api demo
cargo run -- mcp
```

## License

Dual-licensed under **MIT OR Apache-2.0**.