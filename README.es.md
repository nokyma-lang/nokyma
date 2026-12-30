<p align="right"><a href="README.md">English</a> | <strong>Español</strong></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The LLM-Native Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v2.4.0 — Technical Preview / Pre-Auditoría)</h1>

<p align="center">
  <strong>Propiedad Lineal Perceus · Capacidades Explícitas · AOT C11 Nativo (<code>-O3</code>, pthreads) · <code>Result</code>/<code>?</code> Explícitos · Genéricos y Closures · Migraciones SQL · Profiler y Stack Traces · MCP Nativo</strong>
</p>

> [!WARNING]
> **Estado: Technical Preview (Sin Auditoría Externa Aún).** Nokyma `v2.4.0` ha completado las Fases 1–52 (excluyendo el barrido empírico de Fase 39 y la Fase 29 diferida, ver [`ROADMAP.es.md`](ROADMAP.es.md)) y registra sus controles internos de ingeniería en [`docs/human_ready/security_checklist_v1_1.es.md`](docs/human_ready/security_checklist_v1_1.es.md). **No** ha pasado todavía una auditoría externa independiente de criptografía ni seguridad de memoria; consulta [`docs/manifest.json`](docs/manifest.json) como fuente única de verdad generada por el compilador para versiones y conteos de primitivas.

```bash
# Instalación en 1 línea (Linux x86_64 con verificación SHA-256)
curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh
```

---

## Matriz de Verificación: Garantías en Compilación vs Runtime

Nokyma separa las garantías **estáticas (en compilación)** de las comprobaciones **dinámicas (en runtime)**. Esta tabla refleja el estado exacto de `nokymac v2.4.0`:

| Propiedad | Momento de Verificación | Implementación Actual y Fronteras Honestas |
| :--- | :--- | :--- |
| **Consumo lineal de recursos (`unique`)** | **Compilación** (`TypeChecker`) + **Runtime** (`PERCEUS_DROP`) | Detección estática de *use-after-move* sobre `PgTx`, `KvTx`, `HttpReply`, `QueueMsg`. Los recursos no consumidos disparan `ROLLBACK` / HTTP `500` / reencolado al salir del ámbito. |
| **Tipado de capacidades (`FsCap`, `NetCap`, `EnvCap`, …)** | **Compilación** (firmas y `inspect`) | Ninguna función puede invocar primitivas de I/O sin recibir la capacidad correspondiente; `nokymac inspect --json` extrae estáticamente las capacidades requeridas y acuñadas. |
| **Confinamiento de rutas `import`** | **Compilación** (`frontend::loader`, `NK0203`) | Las rutas `import` están confinadas a la raíz del proyecto, `std/` y directorios declarados explícitamente en `nokyma.policy.json` (bloquea rutas absolutas, `..` y archivos no `.nk`). |
| **Contratos (`requires`, `ensures`, `where`)** | **Runtime** (aserciones en IR) | Se compilan como comprobaciones `Assert` en tiempo de ejecución al entrar/salir de la función — **no** se demuestran estáticamente con un solver SMT. |
| **`match` exhaustivo, ADTs Genéricos y `?`** | **Compilación** (`TypeChecker`) | Sin `try/catch/throw`; los ADTs genéricos de usuario (`type Res[T] = Ok(T) \| Err(String)`) y resultados builtin (`PgCommitResult`, `JsonParseResult`, `HttpResult`) se comprueban exhaustivamente en compilación. |
| **Firmas de paquetes (`Ed25519`) y `allow_caps`** | **Compilación** (`pkg verify` / `nokyma.policy.json`) | Usa `ed25519-dalek` + `zeroize` auditados por defecto. *(El módulo `--features zero-dep-crypto` es `EXPERIMENTAL / UNAUDITED` solo opt-in y no se activa en producción.)* |
| **TLS / HTTPS, PostgreSQL y MongoDB Auth** | **Runtime** (`nokymac run`) | `rustls 0.23` (`ring`) + `webpki-roots` auditados en proceso para HTTPS, PostgreSQL `SSLRequest` + `SCRAM-SHA-256`, y MongoDB TLS + `SCRAM-SHA-256`. *(El módulo `--features zero-dep-tls` es `EXPERIMENTAL / UNAUDITED` solo opt-in.)* |
| **AOT C11 (`--native`) vs Bytecode VM (`run`) vs WASM** | **Frontera Explícita de Runtime** | **AOT (`--native`)** compila cómputo, `Map`, JSON zero-copy, `Matrix` SIMD y concurrencia `pthreads` a ELFs `-O3` de ~50 KB (74 builtins C11). **Bytecode VM (`run`)** ejecuta las 349 primitivas enterprise y closures (~1.5× más rápida que Python en bucles de cómputo). **WASM (`--target wasm`)** emite WebAssembly determinista con combustible (`Float`, `String`, `List`, `struct`, ADTs/`match`, `--wasm-host`). Para código nativo full-stack, usa `--emit-rust`. |

---

## Pilares de Diseño

1. **Propiedad Lineal sin Anotaciones de *Lifetimes***: la propiedad Perceus (`unique` + `PERCEUS_DROP` determinista) ejecuta `ROLLBACK` automático en `PgTx`/`KvTx`, HTTP `500` en `HttpReply` y reencolado/DLQ en `QueueMsg` sin GC de trazado ni anotaciones `'a`.
2. **Errores Explícitos (`Result` + `?` + `match` Exhaustivo)**: Nokyma omite `try/catch/throw`. Todo fallo recuperable — incluido `pg_commit(tx) -> PgCommitResult` — es un tipo suma verificado en compilación.
3. **Extracción Estructurada de Interfaces LLM-a-LLM**: `nokymac inspect --json`, `nokymac ast --json --full`, `nokymac patch`, `nokymac verify` y `nokymac mcp` permiten a agentes IA inspeccionar interfaces, aplicar parches estructurales atómicos y verificar contratos en un solo turno.
4. **Documentación y Corpus LLM Derivados del AST**: `nokymac doc` genera el Portal API, OpenAPI 3.1 y `llms.txt` directamente desde el AST y el catálogo stdlib.
5. **Política Declarativa de Paquetes (`nokyma.policy.json`)**: firmas Ed25519 sobre hashes AST canónicos verifican procedencia, mientras `allow_caps` restringe qué capacidades puede usar un paquete importado.
6. **Workspace Completo y `std/*.nk` *Self-Hosted***: **349 primitivas stdlib** en 13 miembros del workspace (incluido el compilador raíz) + **14 módulos `std/*.nk` *self-hosted***.
7. **CLI Unificada de Desarrollo y Operación**: 56 códigos estables (`NK0001`–`NK2900`) en **8 idiomas**, `nokymac explain --json`, `nokymac fmt`, `nokymac lsp`, `nokymac test`, `nokymac verify`, `nokymac pkg install`, `nokymac migrate` y `nokymac mcp-serve --http`.

---

## Repositorios de la Organización `nokyma-lang`

| Repositorio | Responsabilidad |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(este repo)* | Compilador core (`nokymac`), 13 miembros del workspace, 14 módulos `std/*.nk` *self-hosted*, `fmt`/`lsp`/`test`/`verify`/`patch`/`pkg`, plugins IDE, servidor HTTP/SSE MCP+A2A, Portal API versionado y GitHub Releases. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Playground Web interactivo en 8 idiomas con runner WASM en navegador, inspector vivo de AST `v2` & Patch y `nokyma-doc`. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Aplicaciones escaparate en `.nk` (PetShop CQRS + Cloud Run 0 €/mes, SDKs cliente Python/TS A2A+MCP, kernels WASM productivos y paquetes Ed25519). |

---

## Hoja de Ruta ([`ROADMAP.es.md`](ROADMAP.es.md))

```mermaid
flowchart LR
    V24["Fases 1–52 ✅ (v2.4.0)<br/>Compilador, VM, AOT, WASM,<br/>AST v2/Patch, MCP/A2A SSE,<br/>Playground WASM en Navegador"] --> P53["Fases 53–54 (v2.5)<br/>Soundness N1–N4 y<br/>Validación Unificada"]
    P53 --> P55["Fases 55–57 (v2.6–v2.8)<br/>Ergonomía P1, AST v3,<br/>Nokyma Gym y Barrido #39"]
    P55 --> P58["Fases 58–59 (v2.9–v3.0)<br/>Runtime Código Ajeno,<br/>E/S Rápida y Spec Formal"]
```

---

## Documentación, Portal API Versionado y Corpus LLM

- [**Portal Interactivo API Versionado (6 Dominios + 10 Guías + `Ctrl+K` + EN/ES + Selector de Versión)**](https://nokyma-lang.github.io/nokyma/) — Explora las **349 primitivas stdlib**, 10 Guías del Lenguaje y Arquitectura, y 14 módulos *self-hosted* `std/*.nk` entre versiones.
- [**Internos del Compilador (Rustdoc)**](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) — Documentación Rust completa de `nokymac` y los 13 miembros del workspace.
- [**Corpus LLM RAG / SFT (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](https://nokyma-lang.github.io/nokyma/llms.txt) — Dataset verificado por el compilador.
- **Guías Humanas**: [`docs/README.es.md`](docs/README.es.md) ([Filosofía](docs/human_ready/philosophy.es.md) · [Tutorial](docs/human_ready/tutorial.es.md) · [LRM](docs/human_ready/language_reference.es.md) · [Arquitectura](docs/human_ready/architecture.es.md) · [Benchmarks](docs/human_ready/benchmarks.es.md) · [Evidencia de Seguridad](docs/human_ready/security_checklist_v1_1.es.md) · [Evals LLM Neutrales v2](evals/v2/RESULTS.md)).
- **Especificaciones AI-Ready**: [`docs/ai_ready/`](docs/ai_ready/) ([Prompt Compacto <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [Prompt Completo](docs/ai_ready/system_prompt.md) · [Gramática EBNF](docs/ai_ready/grammar.ebnf) · [Reglas Perceus](docs/ai_ready/memory_rules.md) · [CLI y MCP](docs/ai_ready/diagnostics_and_cli.md)).

---

## Inicio Rápido

```bash
# 1. Ejecutar todas las pruebas del workspace (requiere PostgreSQL 16 + MongoDB 7 para tests DB en vivo)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 2. Formatear, ejecutar tests nativos .nk (JSON / JUnit) en std/ o iniciar el servidor LSP
cargo run -- fmt --check std
cargo run -- test --json std
cargo run -- lsp

# 3. Comprobar y explicar diagnósticos en 8 idiomas (en, es, fr, de, pt, it, ja, zh)
cargo run -- --lang es check --json std/auth.nk
cargo run -- --lang ja explain NK1201

# 4. Inicializar manifiesto y verificar paquetes Ed25519
cargo run -- pkg init --name mi-servicio --dir /tmp/mi-servicio
cargo run -- pkg verify tests/fixtures/signed_packages/vendor/pure_pricing/lib.nk --allow-caps PURE_COMPUTATION

# 5. Compilar a binario nativo ELF (-O3) o regenerar el Portal API
cargo run --release -- build --native -o /tmp/fib_aot tests/fixtures/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
cargo run -- doc --out docs/api std
```

> ¿Buscas aplicaciones escaparate completas (PetShop CQRS, pool multihilo, paquetes firmados, benchmarks AOT) o un entorno interactivo? Visita [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) y [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground).

## Licencia

Licencia dual **MIT OR Apache-2.0**.
