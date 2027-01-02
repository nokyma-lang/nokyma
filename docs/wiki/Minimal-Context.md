# Minimal Agent Context (First-Attempt & Retry) / Contexto Mínimo para Agentes

[Core #297](https://github.com/nokyma-lang/nokyma/issues/297) · Available on beta source checkouts (after `v0.10.0-beta.4`). Disponible en compilaciones desde fuente posteriores a `v0.10.0-beta.4`. Builds on `#290` ([Atomic Fixes](Atomic-Fixes)) and coordinates empirical measurement with [#196](https://github.com/nokyma-lang/nokyma/issues/196).

---

## Opt-In Bounded Views / Vistas Acotadas Optativas

Full outputs (`inspect --symbol`, `check --json`, MCP `nokyma_inspect`, MCP `nokyma_check`) are **preserved unchanged by default**. Pass `--compact` (`compact: true` in MCP) and optional `--max-bytes <N>` (`max_bytes` in MCP) to request a deterministic, single-language, byte-bounded payload:

| Phase | CLI | MCP | Schema | Default Budget |
| :--- | :--- | :--- | :--- | ---: |
| **First attempt** | `nokymac inspect --symbol <NAME> --compact [--max-bytes N] [--lang en\|es] <file.nk>` | `nokyma_inspect` (`symbol`, `compact: true`, `max_bytes`, `lang`) | `nokyma.context.symbol.v1` | `2048 B` |
| **Retry / repair** | `nokymac check --json --compact [--max-bytes N] [--lang en\|es] <file.nk>` | `nokyma_check` (`compact: true`, `max_bytes`, `lang`) | `nokyma.context.retry.v1` | `1536 B` |

### What Each View Delivers

- **First-attempt symbol view (`nokyma.context.symbol.v1`):**
  - Fixed field order: `schema`, `lang`, `file`, `symbol`, `found`, `signature`, `imports`, `capabilities`, `contracts` (`requires`, `ensures`, `refinements`), `example`, `omitted`, `fetch_more`, `max_bytes`.
  - Never embeds function bodies or duplicates EN + ES prose.
  - Read-only metadata only: never grants or delegates capabilities.
  - If over `max_bytes`, sheds `example` → `contracts` → `imports` in deterministic order, lists them in `omitted`, and populates `fetch_more`.
- **Retry / failure view (`nokyma.context.retry.v1`):**
  - Fixed field order: `schema`, `ok`, `lang`, `code`, `phase`, `cause`, `location` (`file`, `line`, `column`), `expected`, `actual`, `next_action`, `repair_plan`, `omitted`, `fetch_more`, `max_bytes`.
  - Single-language `cause` (`en` or `es`), no `message_en` duplication, host paths and secret tokens redacted.
  - Attaches the validated `#290` single-file `repair_plan` (`source_sha256` + verified `edits`) when available.
  - If over `max_bytes`, sheds `repair_plan` → `next_action`, lists them in `omitted`, and populates `fetch_more`.

---

### Minimum budget / Presupuesto mínimo

EN — CLI and MCP reject budgets below 256 bytes. MCP counts the UTF-8 JSON text inside the tool response, excluding JSON-RPC framing. If the usual fields cannot fit after escaping, `omitted: ["details"]` signals a minimal response. Read `schema`, `lang`, `max_bytes` and `found` or `ok` first. Treat other details as optional. Repeat without compact mode to retrieve them.

ES — La CLI y MCP rechazan presupuestos inferiores a 256 bytes. MCP cuenta los bytes UTF-8 del JSON de la herramienta, sin el envoltorio JSON-RPC. Si los campos con sus escapes no caben, `omitted: ["details"]` indica una respuesta mínima. Lee primero `schema`, `lang`, `max_bytes` y `found` u `ok`. Los demás detalles son opcionales. Repite la consulta sin modo compacto para recuperarlos.

## Executable Example / Ejemplo Ejecutable

```nokyma
type PositiveAge = Int where value > 0

fn register_pet(age: PositiveAge, name: String) -> Int
    requires age > 0
    ensures result >= age
{
    return age + name.length
}

fn main() -> Int {
    return register_pet(3, "Milo")
}
```

```bash
# First-attempt symbol context (single language, <= 2048 bytes)
nokymac --lang en inspect --symbol register_pet --compact pets.nk

# Retry context with validated #290 repair plan (single language, <= 1536 bytes)
nokymac --lang es check --json --compact pets.nk
```

---

## Measurement Protocol (Coordinated with #196)

PR CI validates schemas, key ordering, EN/ES localization, redaction, and byte budgets **offline with zero paid API calls** (`tests/p1_297_minimal_agent_context.rs`). Live multi-model sweeps in [#196](https://github.com/nokyma-lang/nokyma/issues/196) compare full vs. compact context on `evals/v2` tasks using:
- `pass@1` and success after 1 repair,
- wall-clock time to green,
- total input + output tokens across **all attempts (including failed ones)** divided by solved tasks (trial target: ≥20% fewer tokens per solved task without reducing pass rate or safety).
