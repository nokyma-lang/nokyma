<p align="right"><a href="ROADMAP.md">English</a> | <strong>Español</strong></p>

# Nokyma (`nokymac`) — Hoja de Ruta de Ingeniería

> **Fuente única de verdad estratégica y técnica del proyecto**, sincronizada con los [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) e [**Issues**](https://github.com/nokyma-lang/nokyma/issues) oficiales en GitHub.

---

## Visión Global (Fases 1–8 Completadas ✅)

```mermaid
flowchart TD
    P1["Fase 1 ✅ COMPLETADA<br/>Compilador Core nokymac<br/>(Perceus, Linealidad, ADTs, Bytecode VM)"] --> P2["Fase 2 ✅ COMPLETADA<br/>Runtime, CQRS (PG+Mongo) y MCP"]
    P2 --> P3["Fase 3 ✅ COMPLETADA (Milestone #1)<br/>http_json + OpenAPI, ConfigCap, JsonDoc O(1)"]
    P3 --> P4["Fase 4 ✅ COMPLETADA (Milestone #2)<br/>Workspace Multi-Crate, AOT -O3 SIMD y Ed25519"]
    P4 --> P5["Fase 5 ✅ COMPLETADA (Milestone #3)<br/>Web Playground Interactivo y CLI Máquina"]
    P5 --> P6["Fase 6 ✅ COMPLETADA (Milestone #4)<br/>i18n Global, Dinero Exacto y NKxxxx 8 Idiomas"]
    P6 --> P7["Fase 7 ✅ COMPLETADA (Milestone #5)<br/>Identidad Visual, Portal v2.1 (WCAG AA + Guía Básica),<br/>nokymac fmt, nokymac lsp, nokymac test y Registro Ed25519"]
    P7 --> P8["Fase 8 ✅ COMPLETADA (Milestone #6)<br/>Production Readiness y Plugins de IDE<br/>(8.1 Map y Operador ?, 8.2 TLS 1.3 + HTTP Concurrente + AOT,<br/>8.3 Plugins VS Code e IntelliJ, 8.4 Evals Multi-LLM)"]
```

---

## Hitos Completados (Fases 1–8 ✅)

| Fase / Hito | Entregables Verificados | Suites de Tests |
| :--- | :--- | :--- |
| **Fases 1–4** | Memoria lineal Perceus, `interface`/`impl` Liskov, capacidades Zero-Trust, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, schemas OpenAPI 3.1, `ConfigCap`, `JsonDoc`, 11 crates desacoplados, Nativo AOT `-O3` SIMD y paquetes firmados Ed25519. | `tests/integration.rs` .. `tests/p4_03_*.rs` |
| **Fase 5 (`#9`–`#11`)** | Interfaz máquina CLI (`--lang`, `run --json`, `version --json`) y [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground) independiente en 8 idiomas. | [`tests/p5_01_cli_and_i18n_diagnostics.rs`](tests/p5_01_cli_and_i18n_diagnostics.rs) |
| **Fase 6 (`#12`–`#15`)** | 39 códigos estables `NK0001`–`NK2900` en 8 idiomas, `nokymac explain`, `nokyma-i18n` zero-dependency (13 locales CLDR, `Money` exacto ISO 4217, 22 zonas IANA con DST, plurales, mensajes ICU, `Accept-Language`), `ClockCap` y docs bilingües EN/ES. | `cargo test -p nokyma-i18n`, [`tests/p6_02_i18n_stdlib.rs`](tests/p6_02_i18n_stdlib.rs) |
| **Fase 7 (`#16`–`#20`)** | Identidad visual oficial (`assets/logo.jpeg`), **Portal `nokymac doc` v2.1** navegable (WCAG AA+, Guía Básica, selector EN/ES, menú lateral, `Ctrl+K`), **`nokymac fmt`**, **`nokymac lsp`**, **`test "..."` + `assert` + `nokymac test`** y **`nokyma.toml` / `nokyma.lock` + Registro HTTP Ed25519**. | [`tests/p7_01_formatter.rs`](tests/p7_01_formatter.rs) .. [`tests/p7_04_manifest_and_registry.rs`](tests/p7_04_manifest_and_registry.rs) |
| **Fase 8 (`#21`–`#24`)** | **`Map[String, V]`** nativo ordenado (7 primitivas + `m[k]` + `m.length` + JSON canónico), **operador `?`** de propagación temprana con seguridad Perceus, **TLS 1.3 `https://`** confinado por `NetCap` + **`ConcurrentHttpAcceptor`** + AOT `assert`, plugins oficiales **VS Code / Cursor** (`editors/vscode/`) e **IntelliJ IDEA LSP4IJ** (`editors/intellij/`) y **Suite de Evals Multi-LLM** (`evals/tasks.json` + prompt compacto `<1.5k` tokens). | [`tests/p8_01_ergonomics_map_result_try.rs`](tests/p8_01_ergonomics_map_result_try.rs) .. [`tests/p8_04_llm_eval_harness.rs`](tests/p8_04_llm_eval_harness.rs) |

---

## Fase 8 — Production Readiness y Plugins de IDE (Planificada 🚧)

| Hito | Alcance y Entregables Clave | Criterios de Éxito |
| :--- | :--- | :--- |
| **8.1 Ergonomía de Lenguaje v2** | `Map[K, V]` y `Set[T]` nativos, genéricos de usuario (`struct Box[T]`, `fn map[A, B]`), `Result[T, E]` estándar y operador `?` de propagación temprana. | Propagación de errores sin *boilerplate* y colecciones genéricas en ambas VMs. |
| **8.2 TLS 1.3 (`https://`), I/O Concurrente y AOT Completo** | Cliente/servidor HTTPS nativo (`TlsCap`), concurrencia I/O no bloqueante y extensión de `nokymac build --native` para compilar servidores y drivers BD completos en un único binario ELF. | Servidor PetShop CQRS compilado y ejecutándose de forma nativa sobre HTTPS. |
| **8.3 Plugins Oficiales de IDE (VS Code e IntelliJ IDEA)** | **Extensión VS Code / Cursor** (`.vsix`: resaltado TextMate, cliente `nokymac lsp`, botones Run/Test) y **plugin IntelliJ IDEA / JetBrains** (TextMate + integración LSP4IJ + configuraciones de ejecución). | Hover, diagnósticos, ir a definición y formateo al guardar listos en ambos IDEs. |
| **8.4 Suite de Evals Multi-LLM y System Prompt Compacto** | *System prompt* ultra-compacto (<4k tokens) + arnés reproducible de *evals* multi-modelo (Claude, Gemini, GPT) midiendo tasa de acierto *first-shot* vía `nokymac mcp`. | >95% de generación válida al primer intento en modelos LLM de frontera. |
