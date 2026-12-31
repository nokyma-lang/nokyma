# Wiki de Nokyma — Inicio en Español (`v0.9.0-rc.1`)

> **Nicho objetivo:** El lenguaje en el que un agente de IA escribe código que orquesta herramientas MCP, con **permisos verificables antes de ejecutarlo**.

> [!CAUTION]
> **Estado Experimental (`v0.9.0-rc.1` — Gate 1 Release Candidate · NO apto para producción):**
> **Cero defectos P0 abiertos y toda la ingeniería de Fases 61–63 cerrada:** **P0-1** ([#253](https://github.com/nokyma-lang/nokyma/issues/253)), **P0-2** ([#254](https://github.com/nokyma-lang/nokyma/issues/254)), **P0-3** ([#257](https://github.com/nokyma-lang/nokyma/issues/257)), **P0-4** ([#258](https://github.com/nokyma-lang/nokyma/issues/258)), **P1-5** ([#259](https://github.com/nokyma-lang/nokyma/issues/259)), **P1-6** ([#260](https://github.com/nokyma-lang/nokyma/issues/260)), docs ejecutables en CI ([#261](https://github.com/nokyma-lang/nokyma/issues/261)), congelación de superficie no esencial ([#262](https://github.com/nokyma-lang/nokyma/issues/262)) y saneamiento `evals/v2` v2.1 ([#263](https://github.com/nokyma-lang/nokyma/issues/263)), más `nokymac perms` ([#255](https://github.com/nokyma-lang/nokyma/issues/255)) y `tests/redteam_soundness.rs` ([#256](https://github.com/nokyma-lang/nokyma/issues/256)). Para cortar `v0.9.0` final queda únicamente ejecutar el barrido en vivo multi-modelo ([#196](https://github.com/nokyma-lang/nokyma/issues/196), requiere claves API externas) y, para Puerta 2, la auditoría externa ([#268](https://github.com/nokyma-lang/nokyma/issues/268)).

---

## Wikis de los 3 Repositorios (Sincronizadas Automáticamente)

- **Wiki de `nokyma`** *(estás aquí)*
- [**Wiki de `nokyma-examples` (ES)**](https://github.com/nokyma-lang/nokyma-examples/wiki/Inicio-ES)
- [**Wiki de `nokyma-playground` (ES)**](https://github.com/nokyma-lang/nokyma-playground/wiki/Inicio-ES)

---

## Guías Completas en Español (en el repositorio)

| Recurso | Descripción |
| :--- | :--- |
| [**README en Español**](https://github.com/nokyma-lang/nokyma/blob/main/README.es.md) | Estado real `v0.9.0-rc.1` (cero P0 abiertos) y comandos rápidos (`check`, `perms`, `mcp-serve`, `test`). |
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
- [Quickstart & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup) — Compilación y configuración para Claude Code, Cursor, Codex y Gemini CLI.
- [Build an MCP Server](How-To-Build-an-MCP-Server) — Herramientas `/// @mcp` con tipos refinados.
- [Build an A2A Agent](How-To-Build-an-A2A-Agent) — Agentes A2A (en actualización a A2A `1.0`).
- [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM) — Sandbox WASM (en endurecimiento Puerta 1–2).
- [Agent Workflow: AST & Patch](How-To-Agent-Workflow-AST-and-Patch) — Flujo semántico `inspect` → `ast` → `patch` → `test`.
- [Security & Honest Boundaries](Security-and-Honest-Boundaries) — Aviso de seguridad P0, límites honestos y alcance de auditoría.
- [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals) — Rendimiento y estado real de `evals/v2`.
- [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) — Puertas 1, 2 y 3 (`0.9.0` → `0.10.0` → `1.0.0`).
