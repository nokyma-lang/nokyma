# 🗺️ Nokyma (`nokymac`) — Master Engineering Roadmap

> **Fuente única de verdad estratégica y técnica del proyecto**, sincronizada con los [**Milestones**](https://github.com/matienzar/nokymac/milestones) e [**Issues**](https://github.com/matienzar/nokymac/issues) oficiales en GitHub para trazabilidad permanente entre humanos y agentes IA.

---

## Visión Global Ejecutada (Fases 1 a 6 Completadas ✅)

```mermaid
flowchart TD
    P1["Fase 1 ✅ COMPLETADA<br/>Compilador Core nokymac v1.0<br/>(Perceus, Linealidad, Contratos,<br/>ADTs/match, Share-Nothing, Bytecode VM)"] --> P2["Fase 2 ✅ COMPLETADA<br/>Runtime AI-Native, Protocolos, CQRS & MCP<br/>(interface/impl Liskov, Caps, HMAC-SHA256,<br/>Matrix f64, PG v3 + Outbox + Mongo CQRS, Docker, MCP)"]
    P2 --> P3["Fase 3 ✅ COMPLETADA (Milestone #1)<br/>Ergonomía, Config CI/CD, JsonDoc O(1) & Corpus LLM<br/>(#1 http_json + OpenAPI Schemas, #2 ConfigCap Stages,<br/>#3 Doc-Comments ///, #4 Catálogo + JSONL, #8 JsonDoc)"]
    P3 --> P4["Fase 4 ✅ COMPLETADA (Milestone #2)<br/>Cargo Workspace Multi-Crate, Nativo AOT/SIMD & Paquetes Firmados<br/>(#5 10 Crates nokyma-* + Pools + TensorNd,<br/>#6 Backend Nativo AOT -O3 SIMD, #7 Ed25519 + policy)"]
    P4 --> P5["Fase 5 ✅ COMPLETADA (Milestone #3)<br/>Nokyma Web Playground Interactivo<br/>(#9 CLI --lang/run --json/version --json,<br/>#10 crates/nokyma-playground Sandbox + Proxy,<br/>#11 UI 8 idiomas + /admin/stats + Docker)"]
    P5 --> P6["Fase 6 ✅ COMPLETADA (Milestone #4)<br/>Nokyma Global i18n & English-First Corpus<br/>(#12 Diagnósticos NKxxxx 8 idiomas + explain + MCP,<br/>#13 crates/nokyma-i18n + Money + ClockCap + 27 stdlib,<br/>#14 PetShop Accept-Language + /quote + i18n Studio,<br/>#15 Docs & Corpus LLM English-First)"]
```

---

## Hitos Completados (Fases 1–6 ✅ — 25 Suites de Integración + 13 Crates Workspace)

| Fase / Hito | Entregables Verificados | Suite de Tests |
| :--- | :--- | :--- |
| **Fase 1 (`v1.0`)** | Lexer/Parser LL(1), `while`/`break`/`continue`, `mut`, `List[T]`, ADTs + `match` exhaustivo, tipos refinados `where`, linealidad `unique`/`borrow`, Perceus (`Dup`/`Drop`/`Move`), concurrencia `task`/`Channel[T]`/`spawn`/`sync`, `import` multi-archivo, diagnósticos `--json` y `BytecodeVm`. | `tests/integration.rs`, `tests/hito4_*.rs` .. `tests/hito8_*.rs` |
| **Fase 2 (`2.1`–`2.10`)** | `interface`/`impl` Liskov, capacidades Zero-Trust (`FsCap`, `NetCap`, `EnvCap`), `SHA-256`/`HMAC-SHA256`, `Matrix` 2D, PostgreSQL v3.0 (`unique PgTx`) + Transactional Outbox + MongoDB 7 CQRS ([`demo/pet_shop/`](demo/pet_shop/README.md)), HTTP/Queue/SFTP/Email, Docker, `nokymac doc` y servidor MCP. | [`tests/p2_01_interfaces_and_stdlib.rs`](tests/p2_01_interfaces_and_stdlib.rs) .. [`tests/p2_08_apidocs_generator.rs`](tests/p2_08_apidocs_generator.rs) |
| **Fase 3 (`#1`–`#4`, `#8`)** | `http_json` + OpenAPI 3.1 schemas, `ConfigCap` multi-stage CI/CD (`nokymac check-config`), doc-comments `///` + doctests compilados, catálogo 100% stdlib + JSONL y motor `JsonDoc` de pasada única + `pg_query_doc`. | [`tests/p3_01_ergonomics_and_openapi_schemas.rs`](tests/p3_01_ergonomics_and_openapi_schemas.rs) .. [`tests/p3_05_zero_reparse_jsondoc.rs`](tests/p3_05_zero_reparse_jsondoc.rs) |
| **Fase 4 (`#5`–`#7`)** | Cargo Workspace modular ([`crates/README.md`](crates/README.md)) con pools PG/Mongo y `TensorNd`, backend **Nativo AOT (`nokymac build --native` / `--emit-c`)** con [benchmarks C/Rust/Go/Python](docs/human_ready/benchmarks.md), y registro criptográfico **Ed25519 (RFC 8032)** + `nokyma.policy.json`. | [`tests/p4_01_workspace_crates.rs`](tests/p4_01_workspace_crates.rs) .. [`tests/p4_03_signed_packages_and_caps_policy.rs`](tests/p4_03_signed_packages_and_caps_policy.rs) |
| **Hito 5.1 (`#9`)** | Interfaz máquina de la CLI: flag global `--lang` (`NOKYMA_LANG`/`LC_*`/`LANG`), `nokymac run --json` (captura limpia de `stdout`, `result`, `elapsed_us`, `vm`) y `nokymac version --json`. | [`tests/p5_01_cli_and_i18n_diagnostics.rs`](tests/p5_01_cli_and_i18n_diagnostics.rs) |
| **Hito 5.2–5.3 (`#10`–`#11`)** | Crate zero-dependency [`crates/nokyma-playground`](crates/nokyma-playground/README.md): servidor HTTP/1.1 con UI embebida en 8 idiomas (`PetShop Live`, `Scenario Runner`, `Language Lab`, `i18n Studio`), sandbox en subproceso con denegación `403 capability_denied`, comparativa Native AOT vs VM, `GET /admin/stats` y servicio `playground` en `docker-compose.yml`. | [`tests/p5_02_playground_e2e.rs`](tests/p5_02_playground_e2e.rs) |
| **Hito 6.1 (`#12`)** | Diagnósticos internacionalizados con **39 códigos estables `NK0001`–`NK2900` en 8 idiomas (`en` por defecto, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`)**, impresora de tipos legible (`type_to_string`), `nokymac explain <NKxxxx>` con ejemplos y soporte `lang` + `nokyma_explain` en MCP. | [`tests/p5_01_cli_and_i18n_diagnostics.rs`](tests/p5_01_cli_and_i18n_diagnostics.rs) |
| **Hito 6.2 (`#13`)** | Crate zero-dependency [`crates/nokyma-i18n`](crates/nokyma-i18n/README.md) (13 locales CLDR, `Money` exacto ISO 4217 en unidades menores, 22 zonas horarias IANA con DST, plurales CLDR, mensajes ICU, `Accept-Language` RFC 4647, Unicode) + `ClockCap` + **27 primitivas stdlib** (`clock_*`, `money_*`, `i18n_*`). | `cargo test -p nokyma-i18n`, [`tests/p6_02_i18n_stdlib.rs`](tests/p6_02_i18n_stdlib.rs) |
| **Hito 6.3 (`#14`)** | `http_accept_req` con cabecera `Accept-Language`, errores localizados en PetShop (`demo/pet_shop/i18n/*.json`), cotización multi-divisa `GET /pets/{id}/quote?currency=...` formateada por Nokyma y pestaña **i18n Studio** en el Playground. | `demo/pet_shop/e2e_verify.nk`, [`tests/p5_02_playground_e2e.rs`](tests/p5_02_playground_e2e.rs) |
| **Hito 6.4 (`#15`)** | Documentación y corpus LLM *English-first* (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`), catálogo stdlib actualizado (**169 primitivas**) y `README.md` bilingüe. | [`tests/p3_04_stdlib_catalog_rustdoc_and_jsonl.rs`](tests/p3_04_stdlib_catalog_rustdoc_and_jsonl.rs) |

---

## Propuesta Evolutiva — Fase 7 (Próximo Horizonte)

1. **`nokymac fmt`**: Formateador canónico determinista (AST -> código `.nk` con estilo único, cero diffs cosméticos entre agentes).
2. **Servidor LSP nativo (`nokymac lsp`)**: Diagnósticos en vivo, *hover* de contratos `requires`/`ensures`, *go-to-definition* y *code actions* guiadas por `NKxxxx` para VS Code / Cursor / Neovim.
3. **Bloques `test` nativos en `.nk` (`nokymac test`)**: Ejecución paralela de tests unitarios integrados en el lenguaje con `clock_fixed` y reportes JUnit/JSON.
4. **Registro público distribuido & Backend GPU (`SPIR-V` / `WebGPU`)**: Publicación de `crates/nokyma-*`, índice HTTP por `pubkey` Ed25519/`ast_sha256` y aceleración GPU sobre `nokyma-tensor`.
