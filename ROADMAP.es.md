<p align="right"><a href="ROADMAP.md">English</a> | <strong>Español</strong></p>

# Nokyma (`nokymac`) — Hoja de Ruta de Ingeniería

> **Fuente única de verdad estratégica y técnica del proyecto**, sincronizada con los [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) e [**Issues**](https://github.com/nokyma-lang/nokyma/issues) oficiales en GitHub para trazabilidad permanente entre humanos y agentes IA.

---

## Visión Global (Fases 1–6 Completadas ✅ · Fase 7 Planificada 🚧)

```mermaid
flowchart TD
    P1["Fase 1 ✅ COMPLETADA<br/>Compilador Core nokymac<br/>(Perceus, Linealidad, Contratos,<br/>ADTs/match, Share-Nothing, Bytecode VM)"] --> P2["Fase 2 ✅ COMPLETADA<br/>Runtime AI-Native, CQRS y MCP<br/>(interface/impl Liskov, Caps, HMAC-SHA256,<br/>Matrix f64, PG v3 + Outbox + Mongo CQRS, Docker, MCP)"]
    P2 --> P3["Fase 3 ✅ COMPLETADA (Milestone #1)<br/>Ergonomía, Config CI/CD, JsonDoc O(1) y Corpus LLM<br/>(#1 http_json + OpenAPI Schemas, #2 ConfigCap Stages,<br/>#3 Doc-Comments ///, #4 Catálogo + JSONL, #8 JsonDoc)"]
    P3 --> P4["Fase 4 ✅ COMPLETADA (Milestone #2)<br/>Workspace Multi-Crate, Nativo AOT/SIMD y Paquetes Firmados<br/>(#5 Crates nokyma-* + Pools + TensorNd,<br/>#6 Backend Nativo AOT -O3 SIMD, #7 Ed25519 + policy)"]
    P4 --> P5["Fase 5 ✅ COMPLETADA (Milestone #3)<br/>Nokyma Web Playground Interactivo<br/>(#9 CLI --lang/run --json/version --json,<br/>#10 nokyma-playground Sandbox + Proxy,<br/>#11 UI 8 idiomas + /admin/stats + Docker)"]
    P5 --> P6["Fase 6 ✅ COMPLETADA (Milestone #4)<br/>i18n Global, Dinero Exacto y Corpus English-First<br/>(#12 Diagnósticos NKxxxx 8 idiomas + explain + MCP,<br/>#13 nokyma-i18n + Money + ClockCap + 27 stdlib,<br/>#14 PetShop Accept-Language + /quote + i18n Studio,<br/>#15 Docs English-First y Corpus de 169 Primitivas)"]
    P6 --> P7["Fase 7 🚧 PRÓXIMO HORIZONTE<br/>Experiencia de Desarrollo, Tooling y Ecosistema Distribuido<br/>(7.1 nokymac fmt, 7.2 nokymac lsp,<br/>7.3 nokymac test, 7.4 Registro Ed25519 y Backend GPU)"]
```

---

## Hitos Completados (Fases 1–6 ✅)

| Fase / Hito | Entregables Verificados | Suites de Tests |
| :--- | :--- | :--- |
| **Fase 1 (`v0.1`)** | Lexer/Parser LL(1), `while`/`break`/`continue`, `mut`, `List[T]`, ADTs + `match` exhaustivo, tipos refinados `where`, linealidad `unique`/`borrow`, Perceus (`Dup`/`Drop`/`Move`), concurrencia `task`/`Channel[T]`/`spawn`/`sync`, `import` multi-archivo, diagnósticos `--json` y `BytecodeVm`. | `tests/integration.rs`, `tests/hito4_*.rs` .. `tests/hito8_*.rs` |
| **Fase 2 (`2.1`–`2.10`)** | `interface`/`impl` Liskov, capacidades Zero-Trust (`FsCap`, `NetCap`, `EnvCap`), `SHA-256`/`HMAC-SHA256`, `Matrix` 2D, PostgreSQL v3.0 (`unique PgTx`) + Transactional Outbox + MongoDB 7 CQRS, HTTP/Queue/SFTP/Email, Docker, `nokymac doc` y servidor MCP. | [`tests/p2_01_interfaces_and_stdlib.rs`](tests/p2_01_interfaces_and_stdlib.rs) .. [`tests/p2_08_apidocs_generator.rs`](tests/p2_08_apidocs_generator.rs) |
| **Fase 3 (`#1`–`#4`, `#8`)** | `http_json` + OpenAPI 3.1 schemas, `ConfigCap` multi-stage CI/CD (`nokymac check-config`), doc-comments `///` + doctests compilados, catálogo 100% stdlib + JSONL y motor `JsonDoc` de pasada única + `pg_query_doc`. | [`tests/p3_01_ergonomics_and_openapi_schemas.rs`](tests/p3_01_ergonomics_and_openapi_schemas.rs) .. [`tests/p3_05_zero_reparse_jsondoc.rs`](tests/p3_05_zero_reparse_jsondoc.rs) |
| **Fase 4 (`#5`–`#7`)** | Cargo Workspace modular ([`crates/README.md`](crates/README.md)) con pools PG/Mongo y `TensorNd`, backend **Nativo AOT (`nokymac build --native` / `--emit-c`)** con [benchmarks C/Rust/Go/Python](docs/human_ready/benchmarks.md), y paquetes firmados **Ed25519 (RFC 8032)** + `nokyma.policy.json`. | [`tests/p4_01_workspace_crates.rs`](tests/p4_01_workspace_crates.rs) .. [`tests/p4_03_signed_packages_and_caps_policy.rs`](tests/p4_03_signed_packages_and_caps_policy.rs) |
| **Fase 5 (`#9`–`#11`)** | Interfaz máquina CLI (`--lang`, `run --json`, `version --json`), Playground Web zero-dependency (`nokyma-playground`) con UI en 8 idiomas (`PetShop Live`, `Scenario Runner`, `Language Lab`, `i18n Studio`), sandbox con denegación `403 capability_denied`, comparativa Native AOT vs VM y stack Docker. | [`tests/p5_01_cli_and_i18n_diagnostics.rs`](tests/p5_01_cli_and_i18n_diagnostics.rs), [`tests/p5_02_playground_e2e.rs`](tests/p5_02_playground_e2e.rs) |
| **Fase 6 (`#12`–`#15`)** | **39 códigos estables `NK0001`–`NK2900` en 8 idiomas** (`en` por defecto, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`), `nokymac explain`, soporte `lang` + `nokyma_explain` en MCP, crate zero-dependency `nokyma-i18n` (13 locales CLDR, `Money` exacto ISO 4217, 22 zonas IANA con DST, plurales CLDR, mensajes ICU, `Accept-Language` RFC 4647), `ClockCap`, **27 primitivas nuevas (169 totales)**, PetShop i18n + `/quote` y documentación bilingüe English-first. | `cargo test -p nokyma-i18n`, [`tests/p6_02_i18n_stdlib.rs`](tests/p6_02_i18n_stdlib.rs), [`tests/p3_04_stdlib_catalog_rustdoc_and_jsonl.rs`](tests/p3_04_stdlib_catalog_rustdoc_and_jsonl.rs) |

---

## Fase 7 — Experiencia de Desarrollo, Tooling y Ecosistema Distribuido (Planificada 🚧)

| Hito | Alcance y Entregables Clave | Criterios de Éxito |
| :--- | :--- | :--- |
| **7.1 Formateador Canónico (`nokymac fmt`)** | Impresora determinista de AST a `.nk` (`nokymac fmt [--check] <ruta>`), cero opciones de configuración, salida idempotente (`fmt(fmt(x)) == fmt(x)`), eliminando diffs cosméticos entre humanos y agentes IA. | Formateo sin diffs en todos los `.nk` + puerta `--check` en CI. |
| **7.2 Servidor LSP Nativo (`nokymac lsp`)** | Servidor LSP zero-dependency sobre stdio (`textDocument/publishDiagnostics` con `NKxxxx` localizados, *hover* con contratos `requires`/`ensures` y capacidades, *go-to-definition* y *code actions* guiadas por `NKxxxx`) para VS Code, Cursor y Neovim. | Suite de integración JSON-RPC LSP E2E + plantilla mínima de extensión VS Code. |
| **7.3 Ejecutor de Tests Nativo (`nokymac test`)** | Bloques `test "nombre" { ... }` integrados en `.nk`, ejecución paralela Share-Nothing, inyección determinista de `clock_fixed`, aislamiento de capacidades por test y salida `--json` / JUnit XML para CI. | Suites de tests `.nk` nativas ejecutándose en CI sin código Rust auxiliar. |
| **7.4 Registro Ed25519 Distribuido y Backend GPU** | Publicación de `crates/nokyma-*` en `crates.io`; índice HTTP de paquetes indexado por `pubkey` Ed25519 + `ast_sha256` canónico (`nokymac pkg fetch/publish`); y backend de cómputo `SPIR-V` / `WebGPU` para `TensorNd` en `nokyma-tensor`. | Resolución remota verificada de paquetes firmados + benchmarks GPU de tensores. |
