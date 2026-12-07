<p align="right"><a href="README.md">English</a> | <strong>Español</strong></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The LLM-Native Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v0.10.0) — El Lenguaje de Sistemas LLM-Native</h1>

<p align="center">
  <strong>Memoria Lineal Perceus · Capacidades Zero-Trust · Nativo AOT <code>-O3</code> SIMD · i18n Global y Dinero Exacto · <code>fmt</code> / <code>lsp</code> / <code>test</code> · Registro Ed25519 · MCP Nativo</strong>
</p>

---

## Por qué los LLMs (y Equipos de Ingeniería) Eligen Nokyma

Nokyma (`.nk`) está diseñado desde cero para la **colaboración LLM-a-LLM** y sistemas de **producción auditables por humanos**:

1. **Seguridad de Memoria y Transacciones sin Pelear con *Lifetimes***: la propiedad lineal Perceus (`unique` + `PERCEUS_DROP` determinista) ejecuta `ROLLBACK` automático en `PgTx`/`KvTx`, HTTP `500` en `HttpReply` y reencolado/DLQ en `QueueMsg` — sin recolector de basura ni la fricción de `'a` / `Arc<Mutex<T>>`.
2. **Errores Explícitos (`Result` + `?` + `match` Exhaustivo) — Cero Excepciones Ocultas**: Nokyma omite deliberadamente `try/catch/throw`. Todo fallo recuperable es visible en la firma de la función, verificado en compilación y propagado con `?` sin *stack unwinding*.
3. **Protocolo Nativo LLM-a-LLM (Anti *Prompt-Injection*)**: `requires` / `ensures` / `where` + `nokymac inspect --json` + `nokymac mcp` permiten que un Agente A pase a un Agente B **solo interfaces verificadas**, ahorrando ~90% de tokens sin leer código no confiable.
4. **Cero Desincronización entre Código, OpenAPI y Corpus LLM**: `nokymac doc` genera el Portal API versionado, OpenAPI 3.1 y `llms.txt` directamente desde el AST compilado, haciendo imposible la documentación obsoleta.
5. ***Supply Chain* Zero-Trust y Auditoría Determinista**: paquetes firmados Ed25519 (RFC 8032) sobre el hash AST + `nokyma.toml` / `nokyma.lock` + `allow_caps = ["PURE_COMPUTATION"]` + `ConfigCap` validado en CI (`check-config`) + JSON canónico para entornos regulados.
6. **Cero *Framework Fatigue* y Fuente Única de Verdad (`where`)**: un único formateador, ejecutor de tests, modelo de errores, modelo de capacidades y validación sin reflexión (las cláusulas `where` validan en runtime, generan OpenAPI 3.1 y documentan contratos LLM a la vez, eliminando alucinaciones de librerías).
7. **Runtime de Producción Completo (Cero Bloat)**: **183 primitivas stdlib** agrupadas por dominio funcional en crates zero-dependency + `std/*.nk` *self-hosted* + Nativo AOT `-O3` SIMD (`1.4 MB` ELF, `8 ms` / 1.000 cotizaciones empresariales).
8. **Bucle de Auto-Corrección Determinista y DX Completa**: 39 códigos estables (`NK0001`–`NK2900`) en **8 idiomas**, `nokymac explain --json`, formateador canónico `nokymac fmt`, servidor nativo `nokymac lsp`, plugins de VS Code e IntelliJ, `nokymac test` (`--json`/`--junit`) y Portal API versionado.

### Arquitectura: Kernel Host Mínimo (Rust) vs Protocolos, Stdlib y Apps (Nokyma `.nk`)
- **Compilador y Kernel Mínimo (Rust)**: el compilador `nokymac` (lexer, parser, verificador de tipos y Perceus, VM, backend AOT C11), las herramientas CLI (`fmt`, `lsp`, `test`, `doc`, `mcp`, `pkg`) y el kernel mínimo OS/criptografía sin dependencias (`crates/nokyma-*`) — igual que CPython está en C o V8 en C++.
- **Nokyma Nativo (`.nk`)**: aplicaciones de negocio, microservicio PetShop CQRS, librerías firmadas, suites `test "..."` y módulos *self-hosted* `std/*.nk` + protocolos nativos (`std/result.nk`, `std/collections.nk`, `std/http_client.nk`, `std/resp.nk`, `std/validation.nk`).

---

## Repositorios de la Organización `nokyma-lang`

| Repositorio | Responsabilidad |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(este repo)* | Compilador core (`nokymac`), crates kernel zero-dependency, `std/*.nk` *self-hosted*, `fmt`/`lsp`/`test`, registro Ed25519, plugins IDE (VS Code e IntelliJ), servidor MCP, Portal API versionado y GitHub Releases. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Playground Web interactivo independiente en 8 idiomas con sandbox de capacidades consumiendo releases de `nokymac`. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Aplicaciones escaparate en `.nk` (PetShop CQRS con PostgreSQL 16 + Outbox + MongoDB 7 + i18n en 8 idiomas + su propia doc OpenAPI 3.1, paquetes firmados Ed25519 y benchmarks AOT). |

---

## Hoja de Ruta ([`ROADMAP.es.md`](ROADMAP.es.md))

```mermaid
flowchart LR
    P1["Fase 1 ✅<br/>Compilador Core<br/>(Perceus, ADTs, VM)"] --> P2["Fase 2 ✅<br/>Runtime, CQRS y MCP"]
    P2 --> P3["Fase 3 ✅<br/>OpenAPI, ConfigCap,<br/>JsonDoc y Corpus"]
    P3 --> P4["Fase 4 ✅<br/>Workspace, AOT -O3<br/>y Política Ed25519"]
    P4 --> P5["Fase 5 ✅<br/>Web Playground<br/>y CLI Máquina"]
    P5 --> P6["Fase 6 ✅<br/>i18n Global, Money<br/>y NKxxxx 8 Idiomas"]
    P6 --> P7["Fase 7 ✅<br/>Portal v2, fmt, lsp,<br/>test y Registro"]
    P7 --> P8["Fase 8 ✅<br/>Map/Result/?, TLS 1.3,<br/>VS Code e IntelliJ"]
    P8 --> P9["Fase 9 ✅<br/>AOT Completo, PgPool,<br/>Observabilidad y std.nk"]
    P9 --> P10["Fase 10 ✅<br/>Protocolos Nativos, Validación<br/>i18n y HTTP AOT Vivo"]
```

---

## Documentación, Portal API Versionado y Corpus LLM

- [**Portal Interactivo API Versionado (6 Dominios + `Ctrl+K` + EN/ES + Selector de Versión)**](https://nokyma-lang.github.io/nokyma/) — Explora las **202 primitivas stdlib**, Guía del Lenguaje, Cookbook de Errores sin Pánico y módulos *self-hosted* `std/*.nk` entre versiones (`/v0.10.0/`, `/v0.9.0/`, `/v0.8.0/`, `/v0.7.0/`, `/latest/`).
- [**Internos del Compilador (Rustdoc)**](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) — Documentación Rust completa de `nokymac` y los 11 crates.
- [**Corpus LLM RAG / SFT (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](https://nokyma-lang.github.io/nokyma/llms.txt) — Dataset verificado por el compilador.
- **Guías Humanas**: [`docs/human_ready/`](docs/human_ready/) ([Filosofía](docs/human_ready/philosophy.md) · [Tutorial](docs/human_ready/tutorial.md) · [LRM](docs/human_ready/language_reference.md) · [Benchmarks](docs/human_ready/benchmarks.md)).
- **Especificaciones AI-Ready**: [`docs/ai_ready/`](docs/ai_ready/) ([Prompt Compacto <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [Prompt Completo](docs/ai_ready/system_prompt.md) · [Gramática EBNF](docs/ai_ready/grammar.ebnf) · [Reglas Perceus](docs/ai_ready/memory_rules.md) · [CLI y MCP](docs/ai_ready/diagnostics_and_cli.md)).

---

## Inicio Rápido

```bash
# 1. Ejecutar todas las pruebas del workspace (28 suites de integración + doctests)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 2. Formatear, ejecutar tests nativos .nk (JSON / JUnit) o iniciar el servidor LSP
cargo run -- fmt --check demo/native_tests
cargo run -- test --json demo/native_tests
cargo run -- lsp

# 3. Comprobar, ejecutar y explicar diagnósticos en 8 idiomas (en, es, fr, de, pt, it, ja, zh)
cargo run -- --lang es check --json demo/pet_shop/server.nk
cargo run -- --lang ja explain NK1201

# 4. Inicializar manifiesto, publicar y descargar paquetes firmados Ed25519
cargo run -- pkg init --name mi-servicio --dir /tmp/mi-servicio
cargo run -- pkg verify demo/signed_packages/vendor/pure_pricing/lib.nk --allow-caps PURE_COMPUTATION

# 5. Compilar a binario nativo ELF (-O3 SIMD) o regenerar el Portal API v2
cargo run --release -- build --native -o /tmp/fib_aot demo/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
cargo run -- doc --out docs/api demo
```

## Licencia

Licencia dual **MIT OR Apache-2.0**.
