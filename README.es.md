<p align="right"><a href="README.md">English</a> | <strong>Español</strong></p>

# Nokyma (`nokymac` v0.6.0) — Lenguaje de Sistemas AI-First, Compilador Nativo AOT y Runtime i18n Global

**Nokyma** (`.nk`) es un **lenguaje de programación de sistemas AI-First** y un Cargo Workspace en Rust sin dependencias superfluas, diseñado para generación determinista de código por agentes LLM y auditoría humana inmediata:

- **Memoria Lineal Perceus**: cero recolector de basura (GC), cero anotaciones manuales de *lifetimes*, limpieza determinista RAII vía `PERCEUS_DROP`.
- **Contratos de Interfaz Liskov**: `interface` / `impl` con precondiciones `requires`, postcondiciones `ensures` y tipos refinados `where`.
- **Seguridad por Capacidades Zero-Trust**: sin autoridad ambiental — toda frontera de E/S exige una capacidad explícita (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `ClockCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`).
- **Compilación Nativa AOT (`-O3` SIMD)**: compila `.nk` directamente a binarios ELF nativos con paridad frente a Rust (`98.8 ms` vs `98.9 ms`), `1.8x` más rápido que Go y `52x`–`641x` más rápido que Python 3.12 ([ver benchmarks](docs/human_ready/benchmarks.md)).
- **i18n Global y Dinero Exacto (`nokyma-i18n`)**: **diagnósticos del compilador en 8 idiomas** (`NK0001`–`NK2900` en `en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`), `nokymac explain`, `Money` exacto ISO 4217 en enteros, 13 locales CLDR, 22 zonas horarias IANA con DST, plurales CLDR, mensajes ICU y negociación RFC 4647 `Accept-Language`.
- **Seguridad *Supply-Chain* y Protocolo AI**: paquetes firmados con Ed25519 (RFC 8032) anclados al hash canónico AST + `nokyma.policy.json`, **servidor MCP JSON-RPC 2.0** nativo (`nokymac mcp`) y corpus de entrenamiento LLM autogenerado (`llms-full.txt`, `llm_training_examples.jsonl`).

---

## Repositorios de la Organización `nokyma-lang`

El ecosistema [`nokyma-lang`](https://github.com/nokyma-lang) sigue una topología **Híbrida (Monorepo Core + Repositorios Satélite)**:

| Repositorio | Responsabilidad |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(este repo)* | Compilador core (`nokymac`), 11 crates zero-dependency de stdlib/runtime (`crates/nokyma-*`), servidor MCP, portal `nokymac doc` y GitHub Releases con binarios `nokymac`. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Playground Web interactivo independiente en 8 idiomas, servidor sandbox del compilador e imagen Docker que consume releases de `nokymac`. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Aplicaciones escaparate en `.nk` (PetShop CQRS API con PostgreSQL 16 + Transactional Outbox + MongoDB 7 + i18n en 8 idiomas) consumiendo `nokymac` como un usuario externo. |

---

## ¿Qué hace único a Nokyma en Producción y Enjambres Multi-Agente?

| Reto Real en Producción | Lenguajes Tradicionales (C++/Java/Python/JS) | **Nokyma (`nokymac` v0.6.0)** |
| :--- | :--- | :--- |
| **Velocidad CPU / Álgebra SIMD** | Python es 50x–600x más lento; C++ sacrifica seguridad de memoria | **`nokymac build --native` (`-O3` SIMD + Perceus Zero-Copy)**: paridad con Rust (`98.8 ms` vs `98.9 ms`), `1.8x` más rápido que Go y `52x`–`641x` más rápido que Python ([ver benchmarks](docs/human_ready/benchmarks.md)) |
| **Internacionalización y Dinero Exacto** | `Float` rompe céntimos; zonas horarias y plurales exigen librerías pesadas | **`crates/nokyma-i18n` (0 deps)**: 13 locales CLDR, `Money` exacto ISO 4217 (`i64` minor units + `i128` HALF-EVEN + reparto sin pérdida), 22 zonas IANA con DST, `ClockCap`, plurales CLDR, mensajes ICU y `Accept-Language` |
| **Diagnósticos Multi-Idioma para LLMs** | Mensajes ad-hoc en un solo idioma sin códigos estables | **39 códigos estables `NK0001`–`NK2900` en 8 idiomas** (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`), impresora de tipos legible, `nokymac explain <NKxxxx>` y `nokymac run --json` |
| **Ataques *Supply-Chain* entre Agentes** | Un paquete `npm`/`pip` malicioso roba secretos al importarse | **Paquetes firmados Ed25519 (RFC 8032) anclados al hash canónico AST + `nokyma.policy.json`** (`allow_caps = ["PURE_COMPUTATION"]` bloquea capacidades no autorizadas antes de compilar) |
| **Autoridad Ambiental** | Cualquier librería lee `/etc` o abre sockets sin declararlo | **Object-Capability Security** desacoplada en [`crates/nokyma-*`](crates/README.md) con cero dependencias externas |
| **Rendimiento JSON / SQL y Ergonomía HTTP** | Re-parseos ocultos o cadenas JSON escapadas a mano | **`JsonDoc` de pasada única (`O(log K)` / `O(1)`)** + **`pg_query_doc` sobre pool** + **`reply \|> http_json(status, Struct)`** con schemas OpenAPI 3.1 automáticos |
| **Fugas de Transacciones / Sockets / Colas** | `try/catch/finally` olvidados dejan bloqueos colgados o pierden mensajes | **Perceus RAII determinista**: un `return` temprano dispara `PERCEUS_DROP`, ejecutando **`ROLLBACK` en `PgTx`/`KvTx`**, **HTTP 500 en `HttpReply`** y **reencolado/DLQ en `QueueMsg`** |
| **Protocolo con Agentes LLM y Entrenamiento** | Leer miles de líneas (riesgo de *prompt-injection*) y docs desactualizadas | **`nokymac mcp` (con `lang` y `nokyma_explain`) + `nokymac inspect`**, doctests `///` compilados y corpus autogenerado **`llms-full.txt` + `llm_training_examples.jsonl`** |

---

## Hoja de Ruta ([`ROADMAP.es.md`](ROADMAP.es.md))

```mermaid
flowchart LR
    P1["Fase 1 ✅<br/>Core nokymac<br/>(Perceus, Linealidad,<br/>ADTs, Bytecode VM)"] --> P2["Fase 2 ✅<br/>Runtime, CQRS y MCP<br/>(Liskov, Caps, PG+Mongo,<br/>HTTP/Queue/SFTP/Email)"]
    P2 --> P3["Fase 3 ✅<br/>Ergonomía y Corpus<br/>(http_json + OpenAPI,<br/>ConfigCap, JsonDoc O(1))"]
    P3 --> P4["Fase 4 ✅<br/>Workspace, AOT y Ed25519<br/>(Crates nokyma-*, -O3 SIMD,<br/>nokyma.policy.json)"]
    P4 --> P5["Fase 5 ✅<br/>Web Playground<br/>(UI 8 idiomas, Sandbox,<br/>run --json, Docker)"]
    P5 --> P6["Fase 6 ✅<br/>i18n Global y Money<br/>(NKxxxx 8 idiomas, CLDR,<br/>ISO 4217, 169 stdlib)"]
    P6 --> P7["Fase 7 🚧<br/>DX y Ecosistema<br/>(fmt, lsp, test,<br/>Registro y GPU)"]
```

Consulta la trazabilidad completa en [**`ROADMAP.es.md`**](ROADMAP.es.md) ([English](ROADMAP.md)) y el desglose de crates autónomos en [**`crates/README.md`**](crates/README.md).

---

## Documentación, Portal de API y Corpus LLM

### Referencia de API, OpenAPI 3.1 y Corpus LLM ([`docs/api/`](docs/api/)) — *Autogenerado por `nokymac doc` + GitHub Pages*
- [**Portal Interactivo HTML**](https://nokyma-lang.github.io/nokyma/) ([`docs/api/index.html`](docs/api/index.html)) — Buscador instantáneo de las **169 primitivas stdlib**, contratos `.nk` y rutas REST.
- [**Especificación OpenAPI 3.1 (`docs/api/openapi.json`)**](docs/api/openapi.json) — Con `components.schemas` extraídos estáticamente de los `struct` de `http_json`.
- [**Corpus RAG / Fine-Tuning para LLMs (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](docs/api/llms.txt) — Dataset verificado por el compilador (**192 ejemplos JSONL**).
- [**Referencia Stdlib (`docs/api/stdlib_reference.md`)**](docs/api/stdlib_reference.md) y [**Manifiestos de Módulos (`docs/api/modules_reference.md`)**](docs/api/modules_reference.md).

### Para Humanos ([`docs/human_ready/`](docs/human_ready/))
- [**Filosofía AI-First**](docs/human_ready/philosophy.md) · [**Tutorial Rápido**](docs/human_ready/tutorial.md) · [**Manual de Referencia del Lenguaje**](docs/human_ready/language_reference.md) · [**Arquitectura Workspace y AOT**](docs/human_ready/architecture.md) · [**Benchmarks vs C/Rust/Go/Python**](docs/human_ready/benchmarks.md) · [**Plan Estratégico y Contribución**](docs/human_ready/roadmap_and_contributing.md).

### Para Agentes de IA y LLMs ([`docs/ai_ready/`](docs/ai_ready/))
- [**Índice AI-Ready (`docs/ai_ready/README.md`)**](docs/ai_ready/README.md) · [**System Prompt y Stdlib**](docs/ai_ready/system_prompt.md) · [**Gramática EBNF**](docs/ai_ready/grammar.ebnf) · [**Reglas de Memoria Perceus**](docs/ai_ready/memory_rules.md) · [**Contrato CLI, `build`, `pkg` y MCP**](docs/ai_ready/diagnostics_and_cli.md).

---

## Inicio Rápido

**Requisitos:** Rust (`cargo`) y compilador C11 (`gcc`/`cc` para `--native`) — **0 dependencias externas** en todos los crates de [`crates/`](crates/README.md) y solo `logos` + `serde` en el compilador raíz.

```bash
# 1. Ejecutar todas las pruebas del workspace (25 suites de integración + doctests)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 2. Comprobar, ejecutar y explicar diagnósticos en 8 idiomas (en, es, fr, de, pt, it, ja, zh)
cargo run -- --lang es check --json demo/pet_shop/server.nk
cargo run -- --lang ja explain NK1201
cargo run -- run --json demo/aot_benchmarks/fib_collatz.nk

# 3. Compilar a binario nativo ELF (-O3 SIMD) y ejecutar benchmarks frente a C, Rust, Go y Python
cargo run --release -- build --native -o /tmp/fib_aot demo/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
bash benches/run_benchmarks.sh

# 4. Verificar paquetes firmados Ed25519 y política de capacidades
cargo run -- pkg verify demo/signed_packages/vendor/pure_pricing/lib.nk --allow-caps PURE_COMPUTATION
cargo run -- run demo/signed_packages/app/main.nk

# 5. Levantar stack completo Docker PetShop CQRS + Web Playground (API :8080, Playground :8090)
docker compose up -d --build

# 6. Regenerar Portal API Docs + Corpus JSONL o iniciar el servidor MCP JSON-RPC 2.0
cargo run -- doc --out docs/api demo
cargo run -- mcp
```

## Licencia

Licencia dual **MIT OR Apache-2.0**.
