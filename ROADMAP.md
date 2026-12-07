<p align="right"><strong>English</strong> | <a href="ROADMAP.es.md">Español</a></p>

# Nokyma (`nokymac`) — Master Engineering Roadmap

> **Single strategic and technical source of truth**, synchronized with official GitHub [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) and [**Issues**](https://github.com/nokyma-lang/nokyma/issues).

---

## Executive Overview (Phases 1–8 Completed ✅)

```mermaid
flowchart TD
    P1["Phase 1 ✅ COMPLETED<br/>Core Compiler nokymac<br/>(Perceus, Linearity, ADTs, Bytecode VM)"] --> P2["Phase 2 ✅ COMPLETED<br/>Runtime, CQRS (PG+Mongo) & MCP"]
    P2 --> P3["Phase 3 ✅ COMPLETED (Milestone #1)<br/>http_json + OpenAPI, ConfigCap, JsonDoc O(1)"]
    P3 --> P4["Phase 4 ✅ COMPLETED (Milestone #2)<br/>Multi-Crate Workspace, AOT -O3 SIMD & Ed25519"]
    P4 --> P5["Phase 5 ✅ COMPLETED (Milestone #3)<br/>Interactive Web Playground & Machine CLI"]
    P5 --> P6["Phase 6 ✅ COMPLETED (Milestone #4)<br/>Global i18n, Exact Money & 8-Lang NKxxxx"]
    P6 --> P7["Phase 7 ✅ COMPLETED (Milestone #5)<br/>Brand Identity, Portal v2.1 (WCAG AA + Basics Guide),<br/>nokymac fmt, nokymac lsp, nokymac test & Ed25519 Registry"]
    P7 --> P8["Phase 8 ✅ COMPLETED (Milestone #6)<br/>Production Readiness & IDE Plugins<br/>(8.1 Map & ? Operator, 8.2 TLS 1.3 + Concurrent HTTP + AOT,<br/>8.3 VS Code & IntelliJ Plugins, 8.4 Multi-LLM Evals)"]
```

---

## Completed Milestones (Phases 1–8 ✅)

| Phase / Milestone | Verified Deliverables | Test Suites |
| :--- | :--- | :--- |
| **Phase 1–4** | Perceus linear memory, Liskov `interface`/`impl`, Zero-Trust capabilities, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, OpenAPI 3.1 schemas, `ConfigCap`, `JsonDoc`, 11 decoupled crates, Native AOT `-O3` SIMD, Ed25519 signed packages. | `tests/integration.rs` .. `tests/p4_03_*.rs` |
| **Phase 5 (`#9`–`#11`)** | Machine CLI (`--lang`, `run --json`, `version --json`) and extracted standalone 8-language [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground). | [`tests/p5_01_cli_and_i18n_diagnostics.rs`](tests/p5_01_cli_and_i18n_diagnostics.rs) |
| **Phase 6 (`#12`–`#15`)** | 39 stable diagnostic codes `NK0001`–`NK2900` in 8 languages, `nokymac explain`, zero-dependency `nokyma-i18n` (13 CLDR locales, exact ISO 4217 `Money`, 22 IANA TZs with DST, plurals, ICU messages, `Accept-Language`), `ClockCap`, and bilingual EN/ES docs. | `cargo test -p nokyma-i18n`, [`tests/p6_02_i18n_stdlib.rs`](tests/p6_02_i18n_stdlib.rs) |
| **Phase 7 (`#16`–`#20`)** | Official brand identity (`assets/logo.jpeg`), navigable **`nokymac doc` Portal v2.1** (WCAG AA+, Language Guide Basics, EN/ES selector, sidebar, `Ctrl+K`), **`nokymac fmt`**, native **`nokymac lsp`**, **`test "..."` + `assert` + `nokymac test`**, and **`nokyma.toml` / `nokyma.lock` + HTTP Ed25519 Registry**. | [`tests/p7_01_formatter.rs`](tests/p7_01_formatter.rs) .. [`tests/p7_04_manifest_and_registry.rs`](tests/p7_04_manifest_and_registry.rs) |
| **Phase 8 (`#21`–`#24`)** | Native ordered **`Map[String, V]`** (7 stdlib primitives + `m[k]` + `m.length` + canonical JSON), **`?` early-propagation operator** (`Ok`/`Err`/`JsonOk`/`JsonInvalid` with Perceus Drop safety), **TLS 1.3 `https://`** confined by `NetCap` + **`ConcurrentHttpAcceptor`** + AOT `assert`, official **VS Code / Cursor** (`editors/vscode/`) & **IntelliJ IDEA LSP4IJ** (`editors/intellij/`) plugins, and **Multi-LLM Eval Harness** (`evals/tasks.json` + `<1.5k` token compact prompt). | [`tests/p8_01_ergonomics_map_result_try.rs`](tests/p8_01_ergonomics_map_result_try.rs) .. [`tests/p8_04_llm_eval_harness.rs`](tests/p8_04_llm_eval_harness.rs) |

---

## Phase 8 — Production Readiness & IDE Plugins (Planned 🚧)

| Milestone | Scope & Key Deliverables | Success Criteria |
| :--- | :--- | :--- |
| **8.1 Language Ergonomics v2** | Native `Map[K, V]` & `Set[T]`, user-defined generics (`struct Box[T]`, `fn map[A, B]`), standard `Result[T, E]` + `?` early-propagation operator. | Zero-boilerplate error propagation & generic collections across both VMs. |
| **8.2 TLS 1.3 (`https://`), Concurrent I/O & Full-Runtime AOT** | Native HTTPS client/server (`TlsCap`), scalable non-blocking HTTP/DB concurrency, and expanding `nokymac build --native` to compile full server & database stdlib into a single standalone ELF binary. | Full PetShop CQRS server compiled and running natively via `--native` over HTTPS. |
| **8.3 Official IDE Plugins (VS Code & IntelliJ IDEA)** | **VS Code / Cursor extension** (`.vsix`: TextMate syntax highlighting, `nokymac lsp` client, inline Run/Test lens) and **IntelliJ IDEA / JetBrains plugin** (TextMate + LSP4IJ integration + run/test configurations). | Out-of-the-box hover, diagnostics, go-to-definition, and format-on-save in both IDEs. |
| **8.4 Multi-LLM Eval Suite & Compact System Prompt** | Ultra-compact (<4k token) Nokyma system prompt + reproducible multi-model eval harness (Claude, Gemini, GPT) measuring first-shot compile & test pass rates via `nokymac mcp`. | >95% first-shot valid code generation across frontier LLMs. |
