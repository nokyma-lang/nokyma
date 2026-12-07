# Nokyma (`nokymac` — Phases 1–6 Completed ✅) — AI-First Systems Language, Native AOT Compiler & Global i18n Runtime

> **English Summary:** Nokyma (`.nk`) is an **AI-First systems programming language** and zero-bloat Rust workspace (**13 crates**) built for deterministic LLM code generation and human auditability: Perceus linear memory (zero GC, zero manual lifetimes), Liskov interface contracts (`requires`/`ensures`/`where`), Zero-Trust object capabilities (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `ClockCap`, `PgCap`, `MongoCap`), Native AOT `-O3` SIMD compilation, Ed25519 signed package policy, **8-language compiler diagnostics (`NKxxxx` + `nokymac explain`)**, exact ISO 4217 `Money` & CLDR i18n (`nokyma-i18n`), **interactive Web Playground (`nokyma-playground`)**, and a native **MCP server**.
>
> ```bash
> # Run the full PetShop CQRS + Web Playground stack (API :8080, Playground :8090)
> docker compose up --build -d
> # Check & run any .nk program in 8 languages (en, es, fr, de, pt, it, ja, zh)
> cargo run -- --lang en check --json demo/pet_shop/server.nk
> cargo run -- --lang ja explain NK1201
> ```

> **Resumen en Español:** Un lenguaje pensado para millones de agentes LLM, compilado a código máquina nativo (`-O3` SIMD), con internacionalización nativa en 8 idiomas, dinero exacto ISO 4217, Playground web interactivo y auditoría criptográfica Ed25519.

---

## 🛡️ ¿Qué hace único a Nokyma en Producción y Enjambres Multi-Agente?

| Reto Real en Producción | Lenguajes Tradicionales (C++/Java/Python/JS) | **Nokyma (`nokymac` Fases 1–6 ✅)** |
| :--- | :--- | :--- |
| **Velocidad CPU / Álgebra SIMD** | Python es 50x–600x más lento; C++ sacrifica seguridad de memoria | **`nokymac build --native` (`-O3` SIMD + Perceus Zero-Copy)**: **paridad con Rust (`98.8 ms` vs `98.9 ms`), `1.8x` más rápido que Go y `52x`–`641x` más rápido que Python 3.12** ([ver benchmarks](docs/human_ready/benchmarks.md)) |
| **Internacionalización y Dinero Exacto** | `Float` rompe céntimos; zonas horarias/plurales requieren librerías externas | **`crates/nokyma-i18n` (0 deps)**: 13 locales CLDR, `Money` exacto ISO 4217 (`i64` minor units + `i128` HALF-EVEN + reparto sin pérdida), 22 zonas IANA con DST, `ClockCap`, plurales CLDR, mensajes ICU y `Accept-Language` RFC 4647 |
| **Diagnósticos Multi-Idioma para LLMs** | Mensajes ad-hoc en un solo idioma sin códigos estables | **Códigos estables `NK0001`–`NK2900` en 8 idiomas (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`)**, impresora de tipos legible, `nokymac explain <NKxxxx>` y `nokymac run --json` |
| **Playground Interactivo y Demostración Live** | Difícil probar un lenguaje nuevo sin montar entorno local | **`crates/nokyma-playground` (`:8090`)**: UI embebida en 8 idiomas con **PetShop Live**, **Scenario Runner E2E**, **Language Lab** (sandbox con denegación de capacidades + AOT vs VM) e **i18n Studio** |
| **Ataques *Supply-Chain* entre Agentes** | Un `npm`/`pip` paquete malicioso roba secretos en tiempo de importación | **Paquetes firmados `Ed25519` (RFC 8032) anclados al hash canónico AST + `nokyma.policy.json`** (`allow_caps = ["PURE_COMPUTATION"]` bloquea intrusos antes de compilar) |
| **Autoridad Ambiental** | Cualquier librería lee `/etc` o abre sockets sin declararlo | **Object-Capability Security (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `ClockCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`)** desacoplados en [`crates/nokyma-*`](crates/README.md) |
| **Rendimiento JSON / SQL y Ergonomía HTTP** | Re-parseos ocultos o cadenas JSON escapadas a mano | **`JsonDoc` de pasada única (`O(log K)` / `O(1)`)** + **`pg_query_doc` sobre pool de conexiones PostgreSQL** + **`reply \|> http_json(status, Struct)`** con schemas OpenAPI 3.1 automáticos |
| **Fugas de transacciones / sockets / colas** | `try/catch/finally` olvidados dejan locks colgados o pierden mensajes | **Perceus RAII determinista**: un `return` temprano dispara `PERCEUS_DROP`, ejecutando **`ROLLBACK` en `PgTx`/`KvTx`**, **HTTP 500 en `HttpReply`** y **reencolado/DLQ en `QueueMsg`** |
| **Protocolo con Agentes LLM y Entrenamiento** | Leer miles de líneas (riesgo de *prompt-injection*) y docs sin ejemplos | **`nokymac mcp` (con `lang` y `nokyma_explain`) + `nokymac inspect`**, **doctests `///` compilados** y corpus autogenerado **`llms-full.txt` + `llm_training_examples.jsonl`** |

---

## 🗺️ Estado Estratégico Ejecutado ([`ROADMAP.md`](ROADMAP.md))

```mermaid
flowchart LR
    F1["Fase 1 ✅<br/>Core nokymac v1.0<br/>(Perceus, Linealidad,<br/>ADTs, Bytecode VM)"] --> F2["Fase 2 ✅<br/>Runtime AI-Native, CQRS & MCP<br/>(Interfaces, PG Outbox + Mongo,<br/>HTTP/Queue/SFTP/Email, MCP)"]
    F2 --> F3["Fase 3 ✅<br/>Ergonomía, Config CI/CD & JSONL<br/>(http_json + OpenAPI, ConfigCap,<br/>JsonDoc O(1), Corpus LLM)"]
    F3 --> F4["Fase 4 ✅<br/>Workspace, Nativo AOT & Ed25519<br/>(10 Crates nokyma-*, build --native,<br/>Benchmarks, nokyma.policy.json)"]
```

Consulta la trazabilidad completa vinculada a Issues y Milestones cerrados de GitHub en [**`ROADMAP.md`**](ROADMAP.md) y el desglose de crates autónomos en [**`crates/README.md`**](crates/README.md).

---

## 📚 Documentación Dual, Benchmarks, Portal de API y Corpus LLM

### 📖 Referencia de API, OpenAPI 3.1 y Corpus LLM ([`docs/api/`](docs/api/)) — *Autogenerado por `nokymac doc` + GitHub Pages*
- [**Portal Interactivo HTML (`docs/api/index.html`)**](docs/api/index.html) — Buscador instantáneo de las **141 primitivas nativas** (con parámetros nombrados y ejemplos compilados), contratos `.nk` y rutas REST (`https://matienzar.github.io/nokymac/`).
- [**Especificación OpenAPI 3.1 (`docs/api/openapi.json`)**](docs/api/openapi.json) — Con `components.schemas` reales extraídos estáticamente de los `struct` usados en `http_json`.
- [**Corpus RAG / Fine-Tuning para LLMs (`llms.txt`, `llms-full.txt`, `llm_training_examples.jsonl`)**](docs/api/llms.txt) — Especificación consolidada y dataset JSONL 100% verificado por el compilador.
- [**Referencia Completa Stdlib (`docs/api/stdlib_reference.md`)**](docs/api/stdlib_reference.md) y [**Manifiestos de Módulos (`docs/api/modules_reference.md`)**](docs/api/modules_reference.md).

### 👤 Para Humanos ([`docs/human_ready/`](docs/human_ready/))
- [**Filosofía AI-First**](docs/human_ready/philosophy.md) · [**Tutorial Rápido**](docs/human_ready/tutorial.md) · [**Manual de Referencia del Lenguaje (LRM)**](docs/human_ready/language_reference.md) · [**Arquitectura del Workspace y AOT**](docs/human_ready/architecture.md) · [**Benchmarks vs C/Rust/Go/Python**](docs/human_ready/benchmarks.md) · [**Plan Estratégico y Contribución**](docs/human_ready/roadmap_and_contributing.md).

### 🤖 Para Agentes de IA y LLMs ([`docs/ai_ready/`](docs/ai_ready/))
- [**Índice AI-Ready (`docs/ai_ready/README.md`)**](docs/ai_ready/README.md) · [**System Prompt y 141 Primitivas**](docs/ai_ready/system_prompt.md) · [**Gramática EBNF**](docs/ai_ready/grammar.ebnf) · [**Reglas de Memoria Perceus**](docs/ai_ready/memory_rules.md) · [**Contrato CLI, `build`, `pkg` y MCP**](docs/ai_ready/diagnostics_and_cli.md).

---

## 🚀 Uso Rápido: AOT Nativo, Paquetes Firmados, Docker CQRS y MCP

**Único requisito:** Rust (`cargo`) y compilador C estándar (`gcc`/`cc` para `--native`) — **0 dependencias externas en los 10 crates de [`crates/`](crates/README.md)** y solo `logos` + `serde` en el compilador raíz.

```bash
# 1. Ejecutar las 22 suites modulares de integración + doctests en todo el Cargo Workspace
REQUIRE_DB_TESTS=1 cargo test --workspace

# 2. Compilar a binario nativo ELF (-O3 SIMD) y ejecutar benchmarks frente a C, Rust, Go y Python
cargo run --release -- build --native -o /tmp/fib_aot demo/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
bash benches/run_benchmarks.sh

# 3. Verificar paquetes firmados Ed25519 y ejecutar app protegida por nokyma.policy.json
cargo run -- pkg verify demo/signed_packages/vendor/pure_pricing/lib.nk --allow-caps PURE_COMPUTATION
cargo run -- run demo/signed_packages/app/main.nk

# 4. Levantar stack empresarial Docker (PostgreSQL 16 + Outbox + MongoDB 7 CQRS, NOKYMA_STAGE=prod)
cargo run -- check-config demo/pet_shop/config prod
docker compose up -d --build

# 5. Regenerar Portal API Docs + Corpus JSONL e iniciar Servidor MCP JSON-RPC 2.0
cargo run -- doc --out docs/api demo
cargo run -- mcp
```