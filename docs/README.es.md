> [🇬🇧 English](README.md) | 🇪🇸 **Español**

# Centro de Documentación de Nokyma (`v0.10.0-alpha.2`)

Bienvenido a la documentación oficial de **Nokyma (`.nk`)**, un lenguaje *AI-First*, estáticamente tipado, sin recolector de basura, con memoria lineal **Perceus** y seguridad por capacidades de objetos (*Object Capabilities*).

---

## 1. Guías para Humanos (`docs/human_ready/`)

Cada guía se mantiene en **inglés (principal)** y **español (`*.es.md`)**:

| Tema | Inglés (Principal) | Español (Secundario) |
| :--- | :--- | :--- |
| **Filosofía y Diseño** | [`philosophy.md`](human_ready/philosophy.md) | [`philosophy.es.md`](human_ready/philosophy.es.md) |
| **Tutorial Rápido (10 minutos)** | [`tutorial.md`](human_ready/tutorial.md) | [`tutorial.es.md`](human_ready/tutorial.es.md) |
| **Manual de Referencia (LRM)** | [`language_reference.md`](human_ready/language_reference.md) | [`language_reference.es.md`](human_ready/language_reference.es.md) |
| **Arquitectura del Compilador y Workspace** | [`architecture.md`](human_ready/architecture.md) | [`architecture.es.md`](human_ready/architecture.es.md) |
| **Benchmarks Reproducibles y RSS** | [`benchmarks.md`](human_ready/benchmarks.md) | [`benchmarks.es.md`](human_ready/benchmarks.es.md) |
| **Checklist de Seguridad y Release Gate** | [`security_checklist_v1_1.md`](human_ready/security_checklist_v1_1.md) | [`security_checklist_v1_1.es.md`](human_ready/security_checklist_v1_1.es.md) |
| **Hoja de Ruta y Guía de Contribución** | [`roadmap_and_contributing.md`](human_ready/roadmap_and_contributing.md) | [`roadmap_and_contributing.es.md`](human_ready/roadmap_and_contributing.es.md) |

---

## 2. Especificaciones AI-Ready (`docs/ai_ready/` — Protocolo `llms.txt` en inglés)

Diseñadas para agentes autónomos de código y pipelines RAG con el mínimo consumo de tokens:

- [`ai_ready/README.md`](ai_ready/README.md) — Enrutamiento rápido de contexto y comandos canónicos de verificación.
- [`ai_ready/system_prompt_compact.md`](ai_ready/system_prompt_compact.md) — Prompt compacto *failure-first* (<1.5k tokens).
- [`ai_ready/system_prompt.md`](ai_ready/system_prompt.md) — Especificación completa del lenguaje y las 344 primitivas stdlib.
- [`ai_ready/grammar.ebnf`](ai_ready/grammar.ebnf) — Gramática formal EBNF.
- [`ai_ready/memory_rules.md`](ai_ready/memory_rules.md) — Invariantes de linealidad Perceus, `PERCEUS_DROP`, mapas COW y concurrencia Share-Nothing.
- [`ai_ready/diagnostics_and_cli.md`](ai_ready/diagnostics_and_cli.md) — CLI, esquema JSON de diagnósticos `NKxxxx` (`suggested_fix`), políticas Ed25519, LSP y servidor MCP.

---

## 3. Portal API Autogenerado y OpenAPI (`docs/api/`)

Generado determinísticamente con `nokymac doc --out docs/api std` y publicado en [GitHub Pages](https://nokyma-lang.github.io/nokyma/):
- [`api/index.html`](api/index.html) — Portal API interactivo versionado (EN/ES + `Ctrl+K`).
- [`api/stdlib_reference.md`](api/stdlib_reference.md) y [`api/modules_reference.md`](api/modules_reference.md) — Referencia completa de las 344 primitivas stdlib y módulos `std/*.nk`.
- [`api/openapi.json`](api/openapi.json) — Especificación OpenAPI 3.1 derivada del AST.
- [`api/llms.txt`](api/llms.txt), [`api/llms-full.txt`](api/llms-full.txt), [`api/llm_training_examples.jsonl`](api/llm_training_examples.jsonl) — Corpus LLM verificado por el compilador.
