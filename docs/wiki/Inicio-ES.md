# Wiki de Nokyma — Inicio en Español (`v0.10.0-beta.4`)

> **Nicho objetivo:** El lenguaje en el que un agente de IA escribe código que orquesta herramientas MCP, con **permisos verificables antes de ejecutarlo**.

**Guía de la beta** · [Enteros JSON](JSON-Integers) · [Seguimiento P0](https://github.com/nokyma-lang/nokyma/milestone/70) · [Correcciones atómicas](Atomic-Fixes) · [Compatibilidad por aplicación](Target-Reports) · [Tiempos de VM y AOT](Backend-Benchmarks) · [Presupuestos de recursos](Resource-Budgets) · [Reproducción e informes](Failure-Reports) · [Contexto mínimo](Minimal-Context) · [Sincronización](Ecosystem-Checks)

> [!CAUTION]
> **Estado Experimental (`v0.10.0-beta.4` — Ingeniería Puerta 2 Beta · NO apto para producción):**
> **Entregables de ingeniería Fases 61–64e completados:** P0-1..P0-4, P1-5..P1-7, `nokymac perms`, `nokymac mcp import` ([#264](https://github.com/nokyma-lang/nokyma/issues/264)), ejecutor 2-tool `nokymac mcp-executor` ([#265](https://github.com/nokyma-lang/nokyma/issues/265)), SDKs embebibles TypeScript/Python ([#266](https://github.com/nokyma-lang/nokyma/issues/266)), `NkMap` SwissTable + fuzzing 3 vías VM/AOT/WASM ([#275](https://github.com/nokyma-lang/nokyma/issues/275)–[#278](https://github.com/nokyma-lang/nokyma/issues/278)) y la **app de referencia PetShop** con guía fichero a fichero ([`nokyma-examples`](https://github.com/nokyma-lang/nokyma-examples/wiki/PetShop-Architecture-and-File-by-File-Guide)). Pendiente antes de `v0.10.0` final: barrido en vivo multi-modelo ([#196](https://github.com/nokyma-lang/nokyma/issues/196)) y auditoría externa independiente + 2.º mantenedor + 3 usuarios externos ([#268](https://github.com/nokyma-lang/nokyma/issues/268)).

---

## Wikis de los 3 Repositorios (Sincronizadas Automáticamente)

- **Wiki de `nokyma`** *(estás aquí)*
- [**Wiki de `nokyma-examples` (ES)**](https://github.com/nokyma-lang/nokyma-examples/wiki/Inicio-ES) — incluye [**⭐ Guía PetShop Fichero a Fichero**](https://github.com/nokyma-lang/nokyma-examples/wiki/PetShop-Architecture-and-File-by-File-Guide)
- [**Wiki de `nokyma-playground` (ES)**](https://github.com/nokyma-lang/nokyma-playground/wiki/Inicio-ES)

---

## Guías Completas en Español (en el repositorio)

| Recurso | Descripción |
| :--- | :--- |
| [**README en Español**](https://github.com/nokyma-lang/nokyma/blob/main/README.es.md) | Estado real `v0.10.0-beta.4` (cero P0 abiertos) y comandos rápidos (`check`, `perms`, `mcp-serve`, `test`). |
| [**⭐ App de Referencia PetShop (Fichero a Fichero)**](https://github.com/nokyma-lang/nokyma-examples/wiki/PetShop-Architecture-and-File-by-File-Guide) | Arquitectura plana AI-First sin capas hexagonales, mapa de endpoints del frontend, gate CI `nokymac perms` y tests nativos `<70ms`. |
| [**Roadmap Puertas 1–3**](https://github.com/nokyma-lang/nokyma/blob/main/ROADMAP.es.md) | Fases 60–65 con criterios medibles de salida por puerta. |
| [**Filosofía y Diseño**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/philosophy.es.md) | Principios de diseño orientado a agentes. |
| [**Tutorial Rápido (10 min)**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/tutorial.es.md) | Primeros pasos con tipos, refinamientos y pruebas nativas. |
| [**Manual de Referencia (LRM)**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/language_reference.es.md) | Sintaxis, sistema de tipos, contratos y módulos `std/*.nk`. |
| [**Arquitectura del Compilador**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/architecture.es.md) | Pipeline de compilación, Perceus, Bytecode VM, C11 AOT y WASM. |
| [**Benchmarks Reproducibles**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/benchmarks.es.md) | Mediciones de rendimiento y huella RSS frente a Go, Rust y Python. |
| [**Checklist de Seguridad**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/security_checklist_v1_1.es.md) | Evidencia interna y estado honesto pre-auditoría. |

---

## Páginas de esta Wiki

- [Why Nokyma?](Why-Nokyma) — Cuándo usarlo hoy (prototipos y MCP `stdio` local) y cuándo no todavía.
- [Quickstart (<5 min) & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup) — Instalación prebuilt `v0.10.0-beta.4` y configuración para Claude Code, Cursor, Codex y Gemini CLI.
- [Cheatsheet: TS / Python / Rust → Nokyma](How-To-Cheatsheet-from-TS-Python-Rust) — Chuleta en 60 segundos con ejemplos compilables (`with`, `where`, `Result`/`?`, capacidades raíz).
- [Build an MCP Server (`2026-07-28`)](How-To-Build-an-MCP-Server) — Herramientas `/// @mcp` con tipos refinados y HTTP loopback por defecto.
- [CI Perms Gates & Executor SDKs](How-To-CI-Perms-and-Executor-SDKs) — Gate `nokymac perms --fail-on-escalation` en GitHub Actions y SDKs embebibles TypeScript/Python.
- [Build an A2A `1.0` Agent](How-To-Build-an-A2A-Agent) — Agentes A2A `1.0` (`/.well-known/agent-card.json`) con Macaroons.
- [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM) — Sandbox WASM (en endurecimiento Puerta 1–2).
- [Agent Workflow: AST & Patch](How-To-Agent-Workflow-AST-and-Patch) — Flujo semántico `inspect` → `ast` → `patch` → `test`.
- [Security & Honest Boundaries](Security-and-Honest-Boundaries) — Aviso de seguridad P0, límites honestos y alcance de auditoría.
- [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals) — Rendimiento y estado real de `evals/v2`.
- [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) — Puertas 1, 2 y 3 (`0.9.0` → `0.10.0` → `1.0.0`).
