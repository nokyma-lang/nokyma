<p align="right"><a href="README.md">English</a> | <strong>Español</strong></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — El Lenguaje AI-First" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v3.0.0 — Edition 2027 LTS · Pre-Auditoría)</h1>

<p align="center">
  <strong>Sintaxis Canónica de Baja Ambigüedad · Capacidades Explícitas · Propiedad Lineal Perceus · MCP y A2A Nativos · C11 AOT (<code>-O3</code>) y WASM Sandbox</strong>
</p>

<p align="center">
  <a href="https://github.com/nokyma-lang/nokyma/wiki/Inicio-ES"><strong>📖 Wiki de GitHub (How-Tos y Estrategia 2027–2028)</strong></a> ·
  <a href="https://nokyma-lang.github.io/nokyma/">Portal API</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-examples">Ejemplos</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-playground">Playground</a>
</p>

> [!WARNING]
> **Estado: Edition 2027 (`v3.0.0`) — Pre-Auditoría Externa.** Nokyma `v3.0.0` completa el roadmap Edition 2027 (Fases 1–59, excluyendo el barrido empírico en vivo Milestone `#35` y la Fase 29 diferida, ver [`ROADMAP.es.md`](ROADMAP.es.md)). Incluye [especificación formal Edition 2027](docs/spec/nokyma-edition-2027-spec.md), batería de conformancia independiente ([`tests/conformance_edition_2027.rs`](tests/conformance_edition_2027.rs)), [`GOVERNANCE.md`](GOVERNANCE.md) (RFC abierto + LTS 24 meses) y [alcance de auditoría externa](docs/spec/external-security-audit-scope.md). Aún **no** ha pasado una auditoría externa independiente de criptografía o seguridad de memoria; consulta [`docs/manifest.json`](docs/manifest.json) como fuente única de verdad generada por el compilador.

```bash
# Instalación en una línea (Linux x86_64/arm64 con verificación SHA-256)
curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh
```

---

## ¿Por qué elegir Nokyma `v3.0.0`?

Nokyma está diseñado desde cero para que **agentes de IA y equipos humanos construyan software más seguro, rápido y sin ambigüedades**:

| Caso de Uso | Qué ofrece Nokyma de serie |
| :--- | :--- |
| **A2A (Agent-to-Agent)** | Descubrimiento con `AgentCard` firmado (`/.well-known/agent.json`), **Macaroons atenuados HMAC-SHA256** (`Caveat::Host`/`Method`/`PathPrefix`/`Capability`/`ExpiresAt`), protección anti-replay (`KvStore`/`PgCap`), streaming HTTP/SSE y scaffolding en 1 comando (`nokymac new --template a2a-agent`). |
| **MCP (Model Context Protocol)** | Expón cualquier función `/// @mcp` como herramienta MCP con **JSON Schema automático desde tipos refinados** (`type Age = Int where value >= 13 and value <= 120`), validación unificada `json_decode[T]`, `nokymac mcp-serve --http --require-macaroon`, **AST Profundo `v3` + `nokymac patch` atómico a nivel de sentencia**, y **GBNF validado en CI** (`llama.cpp`, `Ollama`, `vLLM`). |
| **Desarrollo de Aplicaciones** | **0.79× Go p50** (`819 req/s`) en HTTP/1.1 + `json_decode` + transacciones ACID (`BytecodeVm` + drivers Rust auditados, ver [`ADR-001`](docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md)), **1.01× Go** en cómputo C11 AOT `-O3` (`0.19× Go` en JSON zero-copy), **propiedad lineal Perceus** (`ROLLBACK` / HTTP `500` automáticos sin pausas GC), `Result`/`?` explícitos y **cero autoridad ambiental**. |
| **Ejecución de Código Ajeno** | Plugins WebAssembly deterministas (`nokymac build --target wasm --wasm-policy policy.json`) con **aprobación declarativa *fail-closed*** (`nokyma.wasm_policy.v1`), **logs de auditoría JSONL** y **presupuestos unificados `max_steps` + `max_memory_bytes`** compartidos con `BytecodeVm`. |

---

## Matriz de Verificación: Garantías en Compilación vs Ejecución

Nokyma separa claramente las garantías **estáticas (compilación)** de las **dinámicas (ejecución)** en `nokymac v3.0.0`:

| Propiedad | Aplicada en | Implementación y Límites Honestos |
| :--- | :--- | :--- |
| **Consumo lineal de recursos (`unique`)** | **Compilación** (`TypeChecker`) + **Ejecución** (`PERCEUS_DROP`) | Detección estática de *use-after-move* en `PgTx`, `KvTx`, `HttpReply`, `QueueMsg`. Los recursos sin consumir disparan `ROLLBACK` / HTTP `500` / reencolado automático al salir del ámbito. |
| **Tipado de capacidades (`FsCap`, `NetCap`, `EnvCap`, …)** | **Compilación** (firmas de tipos e `inspect`) | Ninguna función puede invocar primitivos de E/S sin recibir su capacidad; `nokymac inspect --json` extrae estáticamente el grafo de capacidades. |
| **Confinamiento de `import`** | **Compilación** (`frontend::loader`, `NK0203`) | Los `import` se confinan a la raíz del proyecto, `std/` y dependencias declaradas en `nokyma.policy.json` (bloquea `/abs`, `..` y ficheros no `.nk`). |
| **Refinamientos y contratos (`where`, `requires`, `ensures`)** | **Ejecución** (aserciones IR + `json_decode[T]` + MCP/A2A) + **Estático** OpenAPI/JSON Schema | Se validan en entrada/salida de funciones, structs y payloads MCP/A2A — **no** demostrados estáticamente por un solver SMT. `nokymac contract diff` evalúa compatibilidad direccional. |
| **`match` exhaustivo, Tuplas, ADTs genéricos y `?`** | **Compilación** (`TypeChecker`) | Sin `try/catch/throw` ni `null`; unificación de ramas `if`/`match`, desestructuración de tuplas, asignación por índice (`m[k] = v`, `xs[i] = v`) e interpolación de expresiones (`"{i + 1}"`) verificadas estáticamente. |
| **Firmas `Ed25519` y política WASM** | **Compilación** (`pkg verify`) + **Ejecución** (`wasm-policy run`) | `ed25519-dalek` + `zeroize` por defecto y política `nokyma.wasm_policy.v1` *fail-closed* con auditoría JSONL. *(La feature opcional `--features zero-dep-crypto` no está auditada.)* |
| **TLS / HTTPS, PostgreSQL y MongoDB** | **Ejecución** (`nokymac run`) | `rustls 0.23` (`ring`) + `webpki-roots`, PostgreSQL `SSLRequest` + `SCRAM-SHA-256`, MongoDB TLS + `SCRAM-SHA-256`. *(La feature opcional `--features zero-dep-tls` no está auditada.)* |
| **Arquitectura Híbrida (`ADR-001`)** | **Frontera Explícita de Runtime** | **Bytecode VM (`run`)**: 349 primitivos de E/S (`0.79× Go` en HTTP+TX). **C11 AOT (`--native`)**: binarios `-O3` para cómputo, `Map`, JSON zero-copy, `Matrix` SIMD y `pthreads` (`1.01× Go`). **WASM (`--target wasm`)**: plugins zero-trust con cuotas unificadas de fuel y memoria. |

---

## Inicio Rápido (Edition 2027)

```bash
# 1. Crear un agente A2A, servidor MCP o servicio API
nokymac new --template a2a-agent mi-agente

# 2. Verificar, auto-corregir, formatear y ejecutar tests nativos .nk (JSON / JUnit)
nokymac check --fix src/main.nk && nokymac fmt --check src/main.nk
nokymac test --json std

# 3. Ejecutar Nokyma Gym (104 tareas + 20 oráculos adversarios de seguridad)
nokymac eval evals/gym/tasks.jsonl

# 4. Compilar y ejecutar un plugin WASM gobernado por política con auditoría JSONL
nokymac build --target wasm --wasm-policy policy.json -o plugin.wasm plugin.nk
nokymac wasm-policy run plugin.wasm --policy policy.json --audit-log audit.jsonl --json

# 5. Servir MCP + A2A sobre HTTP/SSE con verificación obligatoria de Macaroons
nokymac mcp-serve --http :8088 --auth-key "$SECRET" --require-macaroon service.nk

# 6. Inspeccionar AST v3 profundo y aplicar parches estructurales atómicos
nokymac ast --json --full src/main.nk
nokymac patch src/main.nk patch.json --check

# 7. Compilar kernels de cómputo a binario nativo ELF (-O3)
nokymac build --native -o /tmp/fib_aot tests/fixtures/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
```

---

## Repositorios de la Organización Nokyma

| Repositorio | Rol |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(este repo)* | Compilador núcleo (`nokymac v3.0.0`), 13 crates de workspace, 14 módulos `std/*.nk`, `fmt`/`lsp`/`test`/`eval`/`patch`/`wasm-policy`/`pkg`/`mcp-serve`, Especificación Edition 2027, Suite de Conformancia y Portal API Versionado. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | Web Playground interactivo en 8 idiomas (`v3.0.0`) con ejecutor WASM en navegador, sandbox WASM Host interactivo, inspector AST `v3` & Patch y `nokyma-doc`. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Aplicaciones de referencia (`v3.0.0`): PetShop CQRS + Cloud Run 0 €/mes, `agent_wasm_plugin/` con `nokyma.wasm_policy.v1`, SDKs políglotas Python/TS A2A+MCP y paquetes firmados. |

---

## Roadmap, Especificación y Documentación

- **Especificación y Gobernanza**: [Especificación Edition 2027](docs/spec/nokyma-edition-2027-spec.md) · [Suite de Conformancia](tests/conformance_edition_2027.rs) · [Alcance Auditoría Externa](docs/spec/external-security-audit-scope.md) · [`ADR-001` E/S Rápida](docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md) · [`GOVERNANCE.md`](GOVERNANCE.md) · [`ROADMAP.es.md`](ROADMAP.es.md)
- **Portal API y Rustdoc**: [Portal API Versionado (349 primitivos + 14 `std/*.nk`)](https://nokyma-lang.github.io/nokyma/) · [Rustdoc del Compilador](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) · [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt)
- **Guías Humanas**: [`docs/human_ready/`](docs/human_ready/) ([Filosofía](docs/human_ready/philosophy.es.md) · [Tutorial](docs/human_ready/tutorial.es.md) · [LRM](docs/human_ready/language_reference.es.md) · [Benchmarks](docs/human_ready/benchmarks.es.md) · [Evidencia de Seguridad](docs/human_ready/security_checklist_v1_1.es.md))
- **Especificaciones para Agentes IA**: [`docs/ai_ready/`](docs/ai_ready/) ([Prompt Compacto <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [Gramática GBNF y Adaptadores](docs/ai_ready/gbnf_adapters/README.md) · [Nokyma Gym](evals/gym/README.md) · [Reglas Perceus](docs/ai_ready/memory_rules.md) · [CLI y MCP](docs/ai_ready/diagnostics_and_cli.md))

## Licencia

Doble licencia bajo **MIT OR Apache-2.0**.
