<p align="right"><a href="README.md">English</a> | <strong>Español</strong></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The LLM-Native Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v1.1.0 — Technical Preview / Pre-Auditoría)</h1>

<p align="center">
  <strong>Propiedad Lineal Perceus · Capacidades Explícitas · AOT C11 Nativo (<code>-O3</code>, pthreads) · <code>Result</code>/<code>?</code> Explícitos · Genéricos y Closures · Migraciones SQL · Profiler y Stack Traces · MCP Nativo</strong>
</p>

> [!WARNING]
> **Estado: Technical Preview (Sin Auditoría Externa Aún).** Nokyma `v1.1.0` ha completado las Fases 1–22 ([`ROADMAP.es.md`](ROADMAP.es.md)) y registra sus controles internos de ingeniería en [`docs/human_ready/security_checklist_v1_1.es.md`](docs/human_ready/security_checklist_v1_1.es.md). **No** ha pasado todavía una auditoría externa independiente de criptografía ni seguridad de memoria; consulta [`docs/manifest.json`](docs/manifest.json) como fuente única de verdad generada por el compilador para versiones y conteos de primitivas.

```bash
# Instalación en 1 línea (Linux x86_64 con verificación SHA-256)
curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh
```

---

## Matriz de Verificación: Garantías en Compilación vs Runtime

Nokyma separa las garantías **estáticas (en compilación)** de las comprobaciones **dinámicas (en runtime)**. Esta tabla refleja el estado exacto de `nokymac v1.1.0`:

| Propiedad | Momento de Verificación | Implementación Actual y Fronteras Honestas |
| :--- | :--- | :--- |
| **Consumo lineal de recursos (`unique`)** | **Compilación** (`TypeChecker`) + **Runtime** (`PERCEUS_DROP`) | Detección estática de *use-after-move* sobre `PgTx`, `KvTx`, `HttpReply`, `QueueMsg`. Los recursos no consumidos disparan `ROLLBACK` / HTTP `500` / reencolado al salir del ámbito. |
| **Tipado de capacidades (`FsCap`, `NetCap`, `EnvCap`, …)** | **Compilación** (firmas y `inspect`) | Ninguna función puede invocar primitivas de I/O sin recibir la capacidad correspondiente; `nokymac inspect --json` extrae estáticamente las capacidades requeridas y acuñadas. |
| **Confinamiento de rutas `import`** | **Compilación** (`frontend::loader`, `NK0203`) | Las rutas `import` están confinadas a la raíz del proyecto, `std/` y directorios declarados explícitamente en `nokyma.policy.json` (bloquea rutas absolutas, `..` y archivos no `.nk`). |
| **Contratos (`requires`, `ensures`, `where`)** | **Runtime** (aserciones en IR) | Se compilan como comprobaciones `Assert` en tiempo de ejecución al entrar/salir de la función — **no** se demuestran estáticamente con un solver SMT. |
| **`match` exhaustivo, ADTs Genéricos y `?`** | **Compilación** (`TypeChecker`) | Sin `try/catch/throw`; los ADTs genéricos de usuario (`type Res[T] = Ok(T) \| Err(String)`) y resultados builtin (`PgCommitResult`, `JsonParseResult`, `HttpResult`) se comprueban exhaustivamente en compilación. |
| **Firmas de paquetes (`Ed25519`) y `allow_caps`** | **Compilación** (`pkg verify` / `nokyma.policy.json`) | Usa `ed25519-dalek` + `zeroize` auditados por defecto. *(El módulo `--features zero-dep-crypto` es `EXPERIMENTAL / UNAUDITED` solo opt-in y no se activa en producción.)* |
| **TLS / HTTPS, PostgreSQL y MongoDB Auth** | **Runtime** (`nokymac run`) | `rustls 0.23` (`ring`) + `webpki-roots` auditados en proceso para HTTPS, PostgreSQL `SSLRequest` + `SCRAM-SHA-256`, y MongoDB TLS + `SCRAM-SHA-256`. *(El módulo `--features zero-dep-tls` es `EXPERIMENTAL / UNAUDITED` solo opt-in.)* |
| **AOT C11 (`--native`) vs Bytecode VM (`run`)** | **Frontera Explícita de Runtime** | **AOT (`--native`)** compila cómputo, `Map`, JSON zero-copy, `Matrix` SIMD y concurrencia `pthreads` (con aislamiento `setjmp` por tarea) a ELFs `-O3` de ~50 KB — **no** soporta la E/S enterprise completa (`pg_*`, `mongo_*`, `http_respond`, closures). **Bytecode VM (`run`)** ejecuta las 213 primitivas enterprise y closures (intérprete sin JIT: más lento que Python en bucles puros de CPU, rápido en I/O JSON/HTTP). Para código nativo full-stack, usa `--emit-rust`. |

---

## Pilares de Diseño

1. **Propiedad Lineal sin Anotaciones de *Lifetimes***: la propiedad Perceus (`unique` + `PERCEUS_DROP` determinista) ejecuta `ROLLBACK` automático en `PgTx`/`KvTx`, HTTP `500` en `HttpReply` y reencolado/DLQ en `QueueMsg` sin GC de trazado ni anotaciones `'a`.
2. **Errores Explícitos (`Result` + `?` + `match` Exhaustivo)**: Nokyma omite `try/catch/throw`. Todo fallo recuperable — incluido `pg_commit(tx) -> PgCommitResult` — es un tipo suma verificado en compilación.
3. **Extracción Estructurada de Interfaces LLM-a-LLM**: `nokymac inspect --json` y `nokymac mcp` emiten manifiestos tipados (firmas, contratos y perfil de capacidades) para que un agente inspeccione interfaces consumiendo muchos menos tokens que leyendo la implementación completa. *(Nota: reduce el contexto y evita leer código completo, pero **no** es una defensa formal contra prompt-injection en comentarios o cadenas.)*
4. **Documentación y Corpus LLM Derivados del AST**: `nokymac doc` genera el Portal API, OpenAPI 3.1 y `llms.txt` directamente desde el AST y el catálogo stdlib.
5. **Política Declarativa de Paquetes (`nokyma.policy.json`)**: firmas Ed25519 sobre hashes AST canónicos verifican procedencia, mientras `allow_caps` restringe qué capacidades puede usar un paquete importado.
6. **Workspace Completo y `std/*.nk` *Self-Hosted***: **213 primitivas stdlib** en 12 crates internos (más `logos` y `serde` en `nokymac`) + **10 módulos `std/*.nk` *self-hosted*** (`std/auth.nk`, `std/collections.nk`, `std/concurrency.nk`, `std/context.nk`, `std/http_client.nk`, `std/http_router.nk`, `std/resp.nk`, `std/result.nk`, `std/session.nk`, `std/validation.nk`).
7. **CLI Unificada de Desarrollo y Operación**: 39 códigos estables (`NK0001`–`NK2900`) en **8 idiomas**, `nokymac explain --json`, `nokymac fmt`, `nokymac lsp`, `nokymac test` (`--json`/`--junit`), `nokymac migrate` (migraciones SQL con detección SHA-256) y `nokymac run --profile`.

---

## Repositorios de la Organización `nokyma-lang`

| Repositorio | Responsabilidad |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(este repo)* | Compilador core (`nokymac`), 12 crates del workspace, 10 módulos `std/*.nk` *self-hosted*, `fmt`/`lsp`/`test`/`migrate`, herramientas de paquetes Ed25519, plugins IDE (VS Code e IntelliJ), servidor MCP, Portal API versionado y GitHub Releases. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Playground Web interactivo en 8 idiomas con auditoría fail-closed de capacidades consumiendo releases fijadas de `nokymac`. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Aplicaciones escaparate en `.nk` (PetShop CQRS con PostgreSQL 16 + Outbox + MongoDB 7 + i18n, Pool Multihilo, paquetes firmados Ed25519 y benchmarks AOT). |

---

## Hoja de Ruta ([`ROADMAP.es.md`](ROADMAP.es.md))

```mermaid
flowchart LR
    P1_22["Fases 1–22 ✅<br/>Compilador, VM, AOT, --emit-rust,<br/>Cripto Auditada, Perf, Higiene<br/>y Alineación Gate A"] --> P23["Fase 23 · Gate B<br/>Aislamiento OS Real<br/>y HTTP Hardening"]
    P1_22 --> P24["Fase 24 · Demo UX<br/>PetShop en Navegador<br/>(Roles USER y ADMIN)"]
    P23 --> P25["Fase 25 · Gate C<br/>Benchmark LLM v2 Neutral<br/>(Cost-to-Green)"]
    P25 --> P26["Fase 26 · Ciclo Agente<br/>MCP Ciclo Completo<br/>y Fix-Its"]
    P26 --> P27["Fase 27 · Gate D/E<br/>Matriz de Paridad<br/>y SLOs por Workload"]
```

---

## Documentación, Portal API Versionado y Corpus LLM

- [**Portal Interactivo API Versionado (6 Dominios + 10 Guías + `Ctrl+K` + EN/ES + Selector de Versión)**](https://nokyma-lang.github.io/nokyma/) — Explora las **213 primitivas stdlib**, 10 Guías del Lenguaje y Arquitectura, y 10 módulos *self-hosted* `std/*.nk` entre versiones.
- [**Internos del Compilador (Rustdoc)**](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) — Documentación Rust completa de `nokymac` y los 12 crates del workspace.
- [**Corpus LLM RAG / SFT (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](https://nokyma-lang.github.io/nokyma/llms.txt) — Dataset verificado por el compilador.
- **Guías Humanas**: [`docs/README.es.md`](docs/README.es.md) ([Filosofía](docs/human_ready/philosophy.es.md) · [Tutorial](docs/human_ready/tutorial.es.md) · [LRM](docs/human_ready/language_reference.es.md) · [Arquitectura](docs/human_ready/architecture.es.md) · [Benchmarks](docs/human_ready/benchmarks.es.md) · [Evidencia de Seguridad](docs/human_ready/security_checklist_v1_1.es.md)).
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
