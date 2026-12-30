# Wiki de Nokyma — Inicio en Español (`v3.0.0`)

> **Nokyma permite a los agentes de IA y equipos humanos desarrollar y mantener aplicaciones seguras mediante un lenguaje verificable y herramientas diseñadas para reducir errores de generación.**

La Wiki principal está redactada en inglés para facilitar la adopción internacional, mientras que todas las guías principales del repositorio están mantenidas oficialmente en **español e inglés**. Desde aquí puedes acceder a ambos recursos.

---

## Guías Completas en Español (en el repositorio)

| Recurso | Descripción |
| :--- | :--- |
| [**README en Español**](https://github.com/nokyma-lang/nokyma/blob/main/README.es.md) | Resumen ejecutivo, matriz de verificación y comandos rápidos de `nokymac v3.0.0`. |
| [**Filosofía y Diseño**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/philosophy.es.md) | Por qué existe Nokyma y sus principios de diseño orientado a agentes. |
| [**Tutorial Rápido (10 min)**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/tutorial.es.md) | Primeros pasos guiados con tipos, capacidades y pruebas nativas. |
| [**Manual de Referencia (LRM)**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/language_reference.es.md) | Sintaxis, sistema de tipos, refinamientos, contratos y módulos `std/*.nk`. |
| [**Arquitectura del Compilador**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/architecture.es.md) | Pipeline de compilación, Perceus, Bytecode VM, C11 AOT y WASM. |
| [**Benchmarks Reproducibles**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/benchmarks.es.md) | Mediciones de rendimiento, latencia p50/p95 y huella RSS frente a Go, Rust y Python. |
| [**Checklist de Seguridad**](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/security_checklist_v1_1.es.md) | Evidencia interna de ingeniería y estado honesto *pre-auditoría externa*. |
| [**Roadmap y Contribución**](https://github.com/nokyma-lang/nokyma/blob/main/ROADMAP.es.md) | Fases completadas y cómo participar en el proyecto. |

---

## Recetas Rápidas (How-Tos en la Wiki)

- [Why Nokyma?](Why-Nokyma) — Cuándo elegir Nokyma hoy y dónde aporta valor diferencial.
- [Quickstart & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup) — Instalación en 1 línea y configuración para Claude Code, Cursor, Codex y Gemini CLI.
- [Build an MCP Server](How-To-Build-an-MCP-Server) — Exponer funciones `/// @mcp` con JSON Schema automático y Macaroons.
- [Build an A2A Agent](How-To-Build-an-A2A-Agent) — Agentes Agent-to-Agent con `AgentCard`, streaming HTTP/SSE y clientes Python/TS.
- [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM) — Ejecutar plugins generados por IA con política *fail-closed* y auditoría JSONL.
- [Agent Workflow: AST & Patch](How-To-Agent-Workflow-AST-and-Patch) — Flujo semántico `inspect` → `ast` → `patch` → `check --fix` → `test`.
- [Security & Honest Boundaries](Security-and-Honest-Boundaries) — Garantías estáticas vs dinámicas y alcance de la futura auditoría externa.
- [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals) — Estado real de benchmarks de runtime y de la suite comparativa `evals/v2`.
- [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028) — Hoja de ruta estratégica a corto, medio y largo plazo.
