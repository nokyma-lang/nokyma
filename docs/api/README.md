# Documentación de API y Corpus de Entrenamiento LLM (`nokymac doc`)

Esta carpeta es generada de forma determinista por el propio compilador **`nokymac doc`** y publicada automáticamente mediante GitHub Actions.

## Artefactos para Humanos

- [`index.html`](index.html) — Portal interactivo HTML (GitHub Pages) con buscador en tiempo real, parámetros nombrados y ejemplos `.nk`.
- [`openapi.json`](openapi.json) — Especificación **OpenAPI 3.1.0** con `components.schemas` tipados autodescubiertos desde el AST (8 endpoints).
- [`stdlib_reference.md`](stdlib_reference.md) — Referencia completa de las 169 primitivas de la librería estándar con descripción y ejemplo compilado.
- [`modules_reference.md`](modules_reference.md) — Manifiestos de contratos Liskov, comentarios `///` y 4 doctests compilados en 23 módulos `.nk`.

## Artefactos AI-Ready (Entrenamiento SFT & Contexto RAG para LLMs)

- [`llms.txt`](llms.txt) — Índice estándar `llms.txt` para descubrimiento por agentes.
- [`llms-full.txt`](llms-full.txt) — Contexto autocontenido de un solo archivo con gramática, reglas Perceus y todos los ejemplos.
- [`llm_training_examples.jsonl`](llm_training_examples.jsonl) — Dataset JSON Lines con **192 ejemplos verificados por el compilador** listos para *fine-tuning* o RAG.

## Regeneración Local

```bash
cargo run -- doc --out docs/api demo
```
