<p align="right"><a href="ROADMAP.md">English</a> | <strong>Español</strong></p>

# Nokyma (`nokymac`) — Hoja de Ruta de Ingeniería

> **Fuente única de verdad estratégica y técnica del proyecto**, sincronizada con los [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) e [**Issues**](https://github.com/nokyma-lang/nokyma/issues) oficiales en GitHub.

---

## Visión Global (Fases 1–10 Completadas ✅)

```mermaid
flowchart TD
    P1["Fase 1 ✅ COMPLETADA<br/>Compilador Core nokymac<br/>(Perceus, Linealidad, ADTs, Bytecode VM)"] --> P2["Fase 2 ✅ COMPLETADA<br/>Runtime, CQRS (PG+Mongo) y MCP"]
    P2 --> P3["Fase 3 ✅ COMPLETADA (Milestone #1)<br/>http_json + OpenAPI, ConfigCap, JsonDoc O(1)"]
    P3 --> P4["Fase 4 ✅ COMPLETADA (Milestone #2)<br/>Workspace Multi-Crate, AOT -O3 SIMD y Ed25519"]
    P4 --> P5["Fase 5 ✅ COMPLETADA (Milestone #3)<br/>Web Playground Interactivo y CLI Máquina"]
    P5 --> P6["Fase 6 ✅ COMPLETADA (Milestone #4)<br/>i18n Global, Dinero Exacto y NKxxxx 8 Idiomas"]
    P6 --> P7["Fase 7 ✅ COMPLETADA (Milestone #5)<br/>Identidad Visual, Portal v2.1 (WCAG AA + Guía Básica),<br/>nokymac fmt, nokymac lsp, nokymac test y Registro Ed25519"]
    P7 --> P8["Fase 8 ✅ COMPLETADA (Milestone #6)<br/>Production Readiness y Plugins de IDE<br/>(8.1 Map y Operador ?, 8.2 TLS 1.3 + HTTP Concurrente + AOT,<br/>8.3 Plugins VS Code e IntelliJ, 8.4 Evals Multi-LLM)"]
    P8 --> P9["Fase 9 ✅ COMPLETADA (Milestone #7)<br/>AOT Empresarial, Observabilidad y std/*.nk Self-Hosted<br/>(Docs Versionadas, libnokyma_rt_cabi.a, Logs JSON/Prometheus,<br/>PgPool, GracefulShutdown, err_context y ELF Distroless 1.4MB)"]
    P9 --> P10["Fase 10 ✅ COMPLETADA (Milestone #8)<br/>Portal Core Desacoplado (6 Dominios), Kernel TCP NetCap,<br/>Protocolos Nativos en .nk (HTTP/1.1 + Redis RESP2),<br/>Validación i18n 8 Idiomas y Servidor HTTP AOT Vivo"]
```

---

## Hitos Completados (Fases 1–10 ✅)

| Fase / Hito | Entregables Verificados | Suites de Tests |
| :--- | :--- | :--- |
| **Fases 1–4** | Memoria lineal Perceus, `interface`/`impl` Liskov, capacidades Zero-Trust, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, schemas OpenAPI 3.1, `ConfigCap`, `JsonDoc`, 11 crates desacoplados, Nativo AOT `-O3` SIMD y paquetes firmados Ed25519. | `tests/integration.rs` .. `tests/p4_03_*.rs` |
| **Fase 5 (`#9`–`#11`)** | Interfaz máquina CLI (`--lang`, `run --json`, `version --json`) y [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground) independiente en 8 idiomas. | [`tests/p5_01_cli_and_i18n_diagnostics.rs`](tests/p5_01_cli_and_i18n_diagnostics.rs) |
| **Fase 6 (`#12`–`#15`)** | 39 códigos estables `NK0001`–`NK2900` en 8 idiomas, `nokymac explain`, `nokyma-i18n` zero-dependency (13 locales CLDR, `Money` exacto ISO 4217, 22 zonas IANA con DST, plurales, mensajes ICU, `Accept-Language`), `ClockCap` y docs bilingües EN/ES. | `cargo test -p nokyma-i18n`, [`tests/p6_02_i18n_stdlib.rs`](tests/p6_02_i18n_stdlib.rs) |
| **Fase 7 (`#16`–`#20`)** | Identidad visual oficial (`assets/logo.jpeg`), **Portal `nokymac doc` v2.1** navegable (WCAG AA+, Guía Básica, selector EN/ES, menú lateral, `Ctrl+K`), **`nokymac fmt`**, **`nokymac lsp`**, **`test "..."` + `assert` + `nokymac test`** y **`nokyma.toml` / `nokyma.lock` + Registro HTTP Ed25519**. | [`tests/p7_01_formatter.rs`](tests/p7_01_formatter.rs) .. [`tests/p7_04_manifest_and_registry.rs`](tests/p7_04_manifest_and_registry.rs) |
| **Fase 8 (`#21`–`#24`)** | **`Map[String, V]`** nativo ordenado (7 primitivas + `m[k]` + `m.length` + JSON canónico), **operador `?`** de propagación temprana con seguridad Perceus, **TLS 1.3 `https://`** confinado por `NetCap` + **`ConcurrentHttpAcceptor`** + AOT `assert`, plugins oficiales **VS Code / Cursor** (`editors/vscode/`) e **IntelliJ IDEA LSP4IJ** (`editors/intellij/`) y **Suite de Evals Multi-LLM** (`evals/tasks.json` + prompt compacto `<1.5k` tokens). | [`tests/p8_01_ergonomics_map_result_try.rs`](tests/p8_01_ergonomics_map_result_try.rs) .. [`tests/p8_04_llm_eval_harness.rs`](tests/p8_04_llm_eval_harness.rs) |
| **Fase 9 (`#25`–`#29`)** | **Documentación Versionada en GitHub Pages** (`/v0.7.0/`, `/v0.8.0/`, `/v0.9.0/`, `/latest/` + `versions.json` + selector en topbar) y Guía de Manejo de Errores, **Runtime Nativo AOT Completo** (`crates/nokyma-rt-cabi` + `Map` C11 Perceus, binario ELF de 1.4 MB, 8 ms / 1.000 cotizaciones), **Observabilidad Empresarial** (`log_json`, `metric_inc`, `metric_observe`, `metrics_prometheus`), **`GracefulShutdown` RAII**, **`PgPoolConfig`/`pg_pool_stats`**, **`err_context`** con `?`, primeros módulos ***self-hosted* `std/result.nk` y `std/collections.nk`** y **`Dockerfile.aot` Distroless**. | [`tests/p9_01_fullstack_aot_native.rs`](tests/p9_01_fullstack_aot_native.rs) .. [`tests/p9_03_concurrency_and_selfhosted_std.rs`](tests/p9_03_concurrency_and_selfhosted_std.rs) |
| **Fase 10 (`#30`–`#33`)** | **Portal Core Desacoplado de la Demo** (`std/` únicamente, **6 Dominios Funcionales**, Cookbook "Don't Panic" Java/TS/Python), **Kernel TCP Mínimo `NetCap`** (`tcp_connect/write/read/close` + `str_contains/index_of/trim/split`) + **`import "std/..."`** + **Protocolos 100% Nativos en Nokyma** (`std/http_client.nk`, `std/resp.nk`), **Validación Declarativa Zero-Reflection** (`where` en campos de `struct` → OpenAPI 3.1 + `val_errors_json_i18n` en 8 idiomas + `std/validation.nk`) y **Servidor HTTP Nativo Vivo AOT** (`http_aot_bind/addr/serve_once/close`). | [`tests/p10_02_native_protocols_and_std_imports.rs`](tests/p10_02_native_protocols_and_std_imports.rs) .. [`tests/p10_04_aot_live_http_server.rs`](tests/p10_04_aot_live_http_server.rs) |
