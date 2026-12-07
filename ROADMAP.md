<p align="right"><strong>English</strong> | <a href="ROADMAP.es.md">Español</a></p>

# Nokyma (`nokymac`) — Master Engineering Roadmap

> **Single strategic and technical source of truth**, synchronized with official GitHub [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) and [**Issues**](https://github.com/nokyma-lang/nokyma/issues).

---

## Executive Overview (Phases 1–10 Completed ✅)

```mermaid
flowchart TD
    P1["Phase 1 ✅ COMPLETED<br/>Core Compiler nokymac<br/>(Perceus, Linearity, ADTs, Bytecode VM)"] --> P2["Phase 2 ✅ COMPLETED<br/>Runtime, CQRS (PG+Mongo) & MCP"]
    P2 --> P3["Phase 3 ✅ COMPLETED (Milestone #1)<br/>http_json + OpenAPI, ConfigCap, JsonDoc O(1)"]
    P3 --> P4["Phase 4 ✅ COMPLETED (Milestone #2)<br/>Multi-Crate Workspace, AOT -O3 SIMD & Ed25519"]
    P4 --> P5["Phase 5 ✅ COMPLETED (Milestone #3)<br/>Interactive Web Playground & Machine CLI"]
    P5 --> P6["Phase 6 ✅ COMPLETED (Milestone #4)<br/>Global i18n, Exact Money & 8-Lang NKxxxx"]
    P6 --> P7["Phase 7 ✅ COMPLETED (Milestone #5)<br/>Brand Identity, Portal v2.1 (WCAG AA + Basics Guide),<br/>nokymac fmt, nokymac lsp, nokymac test & Ed25519 Registry"]
    P7 --> P8["Phase 8 ✅ COMPLETED (Milestone #6)<br/>Production Readiness & IDE Plugins<br/>(8.1 Map & ? Operator, 8.2 TLS 1.3 + Concurrent HTTP + AOT,<br/>8.3 VS Code & IntelliJ Plugins, 8.4 Multi-LLM Evals)"]
    P8 --> P9["Phase 9 ✅ COMPLETED (Milestone #7)<br/>Enterprise AOT, Observability & Self-Hosted std/*.nk<br/>(Versioned Docs, libnokyma_rt_cabi.a, JSON Logs/Prometheus,<br/>PgPool, GracefulShutdown, err_context & Distroless 1.4MB ELF)"]
    P9 --> P10["Phase 10 ✅ COMPLETED (Milestone #8)<br/>Core Docs Decoupling (6 Domains), Minimal NetCap TCP Kernel,<br/>Native Protocols in .nk (HTTP/1.1 + Redis RESP2),<br/>Zero-Reflection 8-Lang i18n Validation & Live AOT HTTP Server"]
```

---

## Completed Milestones (Phases 1–10 ✅)

| Phase / Milestone | Verified Deliverables | Test Suites |
| :--- | :--- | :--- |
| **Phase 1–4** | Perceus linear memory, Liskov `interface`/`impl`, Zero-Trust capabilities, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, OpenAPI 3.1 schemas, `ConfigCap`, `JsonDoc`, 11 decoupled crates, Native AOT `-O3` SIMD, Ed25519 signed packages. | `tests/integration.rs` .. `tests/p4_03_*.rs` |
| **Phase 5 (`#9`–`#11`)** | Machine CLI (`--lang`, `run --json`, `version --json`) and extracted standalone 8-language [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground). | [`tests/p5_01_cli_and_i18n_diagnostics.rs`](tests/p5_01_cli_and_i18n_diagnostics.rs) |
| **Phase 6 (`#12`–`#15`)** | 39 stable diagnostic codes `NK0001`–`NK2900` in 8 languages, `nokymac explain`, zero-dependency `nokyma-i18n` (13 CLDR locales, exact ISO 4217 `Money`, 22 IANA TZs with DST, plurals, ICU messages, `Accept-Language`), `ClockCap`, and bilingual EN/ES docs. | `cargo test -p nokyma-i18n`, [`tests/p6_02_i18n_stdlib.rs`](tests/p6_02_i18n_stdlib.rs) |
| **Phase 7 (`#16`–`#20`)** | Official brand identity (`assets/logo.jpeg`), navigable **`nokymac doc` Portal v2.1** (WCAG AA+, Language Guide Basics, EN/ES selector, sidebar, `Ctrl+K`), **`nokymac fmt`**, native **`nokymac lsp`**, **`test "..."` + `assert` + `nokymac test`**, and **`nokyma.toml` / `nokyma.lock` + HTTP Ed25519 Registry**. | [`tests/p7_01_formatter.rs`](tests/p7_01_formatter.rs) .. [`tests/p7_04_manifest_and_registry.rs`](tests/p7_04_manifest_and_registry.rs) |
| **Phase 8 (`#21`–`#24`)** | Native ordered **`Map[String, V]`** (7 stdlib primitives + `m[k]` + `m.length` + canonical JSON), **`?` early-propagation operator** (`Ok`/`Err`/`JsonOk`/`JsonInvalid` with Perceus Drop safety), **TLS 1.3 `https://`** confined by `NetCap` + **`ConcurrentHttpAcceptor`** + AOT `assert`, official **VS Code / Cursor** (`editors/vscode/`) & **IntelliJ IDEA LSP4IJ** (`editors/intellij/`) plugins, and **Multi-LLM Eval Harness** (`evals/tasks.json` + `<1.5k` token compact prompt). | [`tests/p8_01_ergonomics_map_result_try.rs`](tests/p8_01_ergonomics_map_result_try.rs) .. [`tests/p8_04_llm_eval_harness.rs`](tests/p8_04_llm_eval_harness.rs) |
| **Phase 9 (`#25`–`#29`)** | **Versioned GitHub Pages Docs** (`/v0.7.0/`, `/v0.8.0/`, `/v0.9.0/`, `/latest/` + `versions.json` + topbar switcher) & Error Handling Guide, **Full-Stack Native AOT Runtime** (`crates/nokyma-rt-cabi` + C11 Perceus `Map`, 1.4 MB stripped ELF, 8 ms / 1,000 quotes), **Enterprise Observability** (`log_json`, `metric_inc`, `metric_observe`, `metrics_prometheus`), **`GracefulShutdown` RAII drainer**, **`PgPoolConfig`/`pg_pool_stats`**, **`err_context`** with `?`, first **self-hosted `std/result.nk` & `std/collections.nk`**, and **Distroless `Dockerfile.aot`**. | [`tests/p9_01_fullstack_aot_native.rs`](tests/p9_01_fullstack_aot_native.rs) .. [`tests/p9_03_concurrency_and_selfhosted_std.rs`](tests/p9_03_concurrency_and_selfhosted_std.rs) |
| **Phase 10 (`#30`–`#33`)** | **Core Docs Decoupled from Demo** (`std/` only, **6 Functional Domains**, Don't Panic Java/TS/Python Error Cookbook), **Minimal `NetCap` TCP Kernel** (`tcp_connect/write/read/close` + `str_contains/index_of/trim/split`) + **`import "std/..."`** + **100% Native Protocols in Nokyma** (`std/http_client.nk`, `std/resp.nk`), **Zero-Reflection Declarative Validation** (inline `where` on `struct` fields → OpenAPI 3.1 + 8-language i18n `val_errors_json_i18n` + `std/validation.nk`), and **Live Native AOT HTTP Server** (`http_aot_bind/addr/serve_once/close`). | [`tests/p10_02_native_protocols_and_std_imports.rs`](tests/p10_02_native_protocols_and_std_imports.rs) .. [`tests/p10_04_aot_live_http_server.rs`](tests/p10_04_aot_live_http_server.rs) |
