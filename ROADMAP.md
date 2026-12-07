<p align="right"><strong>English</strong> | <a href="ROADMAP.es.md">Español</a></p>

# Nokyma (`nokymac`) — Master Engineering Roadmap

> **Single strategic and technical source of truth**, synchronized with official GitHub [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) and [**Issues**](https://github.com/nokyma-lang/nokyma/issues) for permanent traceability between humans and AI agents.

---

## Executive Overview (Phases 1–6 Completed ✅ · Phase 7 Planned 🚧)

```mermaid
flowchart TD
    P1["Phase 1 ✅ COMPLETED<br/>Core Compiler nokymac<br/>(Perceus, Linearity, Contracts,<br/>ADTs/match, Share-Nothing, Bytecode VM)"] --> P2["Phase 2 ✅ COMPLETED<br/>AI-Native Runtime, CQRS & MCP<br/>(interface/impl Liskov, Caps, HMAC-SHA256,<br/>Matrix f64, PG v3 + Outbox + Mongo CQRS, Docker, MCP)"]
    P2 --> P3["Phase 3 ✅ COMPLETED (Milestone #1)<br/>Ergonomics, CI/CD Config, JsonDoc O(1) & LLM Corpus<br/>(#1 http_json + OpenAPI Schemas, #2 ConfigCap Stages,<br/>#3 Doc-Comments ///, #4 Catalog + JSONL, #8 JsonDoc)"]
    P3 --> P4["Phase 4 ✅ COMPLETED (Milestone #2)<br/>Multi-Crate Workspace, Native AOT/SIMD & Signed Packages<br/>(#5 Crates nokyma-* + Pools + TensorNd,<br/>#6 Native AOT Backend -O3 SIMD, #7 Ed25519 + policy)"]
    P4 --> P5["Phase 5 ✅ COMPLETED (Milestone #3)<br/>Interactive Nokyma Web Playground<br/>(#9 CLI --lang/run --json/version --json,<br/>#10 nokyma-playground Sandbox + Proxy,<br/>#11 8-Lang UI + /admin/stats + Docker)"]
    P5 --> P6["Phase 6 ✅ COMPLETED (Milestone #4)<br/>Global i18n, Exact Money & English-First Corpus<br/>(#12 NKxxxx 8-Lang Diagnostics + explain + MCP,<br/>#13 nokyma-i18n + Money + ClockCap + 27 stdlib,<br/>#14 PetShop Accept-Language + /quote + i18n Studio,<br/>#15 English-First Docs & 169-Primitive Corpus)"]
    P6 --> P7["Phase 7 🚧 NEXT HORIZON<br/>Developer Experience, Tooling & Distributed Ecosystem<br/>(7.1 nokymac fmt, 7.2 nokymac lsp,<br/>7.3 nokymac test, 7.4 Ed25519 Registry & GPU Backend)"]
```

---

## Completed Milestones (Phases 1–6 ✅)

| Phase / Milestone | Verified Deliverables | Test Suites |
| :--- | :--- | :--- |
| **Phase 1 (`v0.1`)** | LL(1) Lexer/Parser, `while`/`break`/`continue`, `mut`, `List[T]`, ADTs + exhaustive `match`, `where` refined types, `unique`/`borrow` linearity, Perceus (`Dup`/`Drop`/`Move`), `task`/`Channel[T]`/`spawn`/`sync` concurrency, multi-file `import`, `--json` diagnostics, `BytecodeVm`. | `tests/integration.rs`, `tests/hito4_*.rs` .. `tests/hito8_*.rs` |
| **Phase 2 (`2.1`–`2.10`)** | Liskov `interface`/`impl`, Zero-Trust capabilities (`FsCap`, `NetCap`, `EnvCap`), `SHA-256`/`HMAC-SHA256`, 2D `Matrix`, PostgreSQL v3.0 (`unique PgTx`) + Transactional Outbox + MongoDB 7 CQRS, HTTP/Queue/SFTP/Email, Docker, `nokymac doc`, MCP server. | [`tests/p2_01_interfaces_and_stdlib.rs`](tests/p2_01_interfaces_and_stdlib.rs) .. [`tests/p2_08_apidocs_generator.rs`](tests/p2_08_apidocs_generator.rs) |
| **Phase 3 (`#1`–`#4`, `#8`)** | `http_json` + OpenAPI 3.1 schemas, multi-stage `ConfigCap` (`nokymac check-config`), `///` doc-comments + compiled doctests, 100% stdlib catalog + JSONL corpus, single-pass `JsonDoc` + `pg_query_doc`. | [`tests/p3_01_ergonomics_and_openapi_schemas.rs`](tests/p3_01_ergonomics_and_openapi_schemas.rs) .. [`tests/p3_05_zero_reparse_jsondoc.rs`](tests/p3_05_zero_reparse_jsondoc.rs) |
| **Phase 4 (`#5`–`#7`)** | Modular Cargo workspace ([`crates/README.md`](crates/README.md)) with PG/Mongo connection pools and `TensorNd`, **Native AOT backend (`nokymac build --native` / `--emit-c`)** with [C/Rust/Go/Python benchmarks](docs/human_ready/benchmarks.md), and **Ed25519 (RFC 8032)** signed packages + `nokyma.policy.json`. | [`tests/p4_01_workspace_crates.rs`](tests/p4_01_workspace_crates.rs) .. [`tests/p4_03_signed_packages_and_caps_policy.rs`](tests/p4_03_signed_packages_and_caps_policy.rs) |
| **Phase 5 (`#9`–`#11`)** | Machine CLI (`--lang`, `run --json`, `version --json`), zero-dependency Web Playground (`nokyma-playground`) with 8-language UI (`PetShop Live`, `Scenario Runner`, `Language Lab`, `i18n Studio`), sandboxed capability enforcement (`403 capability_denied`), Native AOT vs VM comparison, and Docker stack. | [`tests/p5_01_cli_and_i18n_diagnostics.rs`](tests/p5_01_cli_and_i18n_diagnostics.rs), [`tests/p5_02_playground_e2e.rs`](tests/p5_02_playground_e2e.rs) |
| **Phase 6 (`#12`–`#15`)** | **39 stable diagnostic codes `NK0001`–`NK2900` in 8 languages** (`en` default, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`), `nokymac explain`, MCP `lang` + `nokyma_explain`, zero-dependency `nokyma-i18n` (13 CLDR locales, exact ISO 4217 `Money`, 22 IANA TZs with DST, CLDR plurals, ICU messages, RFC 4647 `Accept-Language`), `ClockCap`, **27 new stdlib primitives (169 total)**, PetShop i18n + `/quote`, and English-first bilingual docs. | `cargo test -p nokyma-i18n`, [`tests/p6_02_i18n_stdlib.rs`](tests/p6_02_i18n_stdlib.rs), [`tests/p3_04_stdlib_catalog_rustdoc_and_jsonl.rs`](tests/p3_04_stdlib_catalog_rustdoc_and_jsonl.rs) |

---

## Phase 7 — Developer Experience, Tooling & Distributed Ecosystem (Planned 🚧)

| Milestone | Scope & Key Deliverables | Success Criteria |
| :--- | :--- | :--- |
| **7.1 Canonical Formatter (`nokymac fmt`)** | Deterministic AST-to-source pretty printer (`nokymac fmt [--check] <path>`), zero configuration options, idempotent output (`fmt(fmt(x)) == fmt(x)`), eliminating cosmetic diffs across human and AI contributors. | Zero-diff formatting across all `.nk` programs & CI `--check` gate. |
| **7.2 Native Language Server (`nokymac lsp`)** | Zero-dependency LSP server over stdio (`textDocument/publishDiagnostics` with localized `NKxxxx`, hover with `requires`/`ensures` contracts & capability signatures, go-to-definition, and `NKxxxx`-driven quick-fix code actions) for VS Code, Cursor, and Neovim. | End-to-end JSON-RPC LSP integration suite + minimal VS Code extension scaffold. |
| **7.3 First-Class Test Runner (`nokymac test`)** | Built-in `test "name" { ... }` blocks in `.nk`, parallel Share-Nothing execution, deterministic `clock_fixed` injection, capability sandboxing per test, and `--json` / JUnit XML output for CI. | Native `.nk` test suites running in CI without Rust boilerplate. |
| **7.4 Distributed Ed25519 Registry & GPU Backend** | Publish `crates/nokyma-*` to `crates.io`; HTTP package index keyed by Ed25519 `pubkey` + canonical `ast_sha256` (`nokymac pkg fetch/publish`); and `SPIR-V` / `WebGPU` compute kernel backend for `nokyma-tensor` `TensorNd`. | Verified remote signed package resolution + GPU tensor benchmark parity. |
