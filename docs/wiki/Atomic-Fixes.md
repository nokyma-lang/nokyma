# Atomic fixes / Correcciones atómicas

[Core #290](https://github.com/nokyma-lang/nokyma/issues/290) · Beta source builds only. The published `v0.10.0-beta.4` binary predates these options. Check the build commit before using them. Never fall back automatically to bare `check --fix`, which writes each successful step even if a later check fails.

## Try it / Prueba reproducible

Save as `app.nk`. Guarda el ejemplo en `app.nk`.

```nokyma compile-fail
fn main() -> Int {
    let count = 1
    count = 2
    return count
}
```

```bash
plan=$(nokymac check --fix --dry-run --json app.nk) || exit 1
printf '%s\n' "$plan"
hash=$(printf '%s' "$plan" | python3 -c 'import json,sys; print(json.load(sys.stdin)["source_sha256"])') || exit 1
nokymac check --fix --atomic --expect-sha256 "$hash" app.nk
nokymac check app.nk
nokymac check --fix --dry-run --json app.nk
```

Expected result / Resultado esperado · The last preview returns an empty edits array. La última vista previa devuelve cero cambios.

```nokyma
fn main() -> Int {
    let mut count = 1
    count = 2
    return count
}
```

## Developer and agent contract

- Preview checks the loaded project in memory. Add the same `--target aot` (or other backend) to both invocations for backend compatibility checks. A successful check does not run tests.
- Bind a preview to its file and `source_sha256`. Each machine-applicable span is a half-open UTF-8 byte range in the original source. Replay from highest offset to lowest. Prefer letting the compiler recompute the plan. A stale hash requires a fresh preview.
- MCP `nokyma_apply_fix` accepts `{"path":"app.nk","dry_run":true}`. Read `plan.source_sha256`, then send the same path with `write:true` and `expected_sha256`. Preview wins over write. Inline `source` is memory-only. Check `written` for disk changes. Explicit spans must match the sole current machine suggestion. Use `nokyma_apply_edit` for manual edits.
- LSP quick fixes expose the plan in `data` and group UTF-16 edits in a workspace edit. Prefer clients with versioned documentChanges. Discard stale edits on clients without version support.
- An unresolved error, ambiguous declarations, invalid ranges or more than 16 edits abort the plan. Only the regular entry file is replaced, using a sibling temporary file and preserving permission bits. Imports are checked again before replacement. The lock coordinates cooperating writers. An external writer can still race the final check and rename. Avoid simultaneous saves. There is no multi-file transaction.

## Guía para agentes y desarrolladores

Estas opciones aún no están en el binario publicado. El modo clásico `check --fix` puede dejar cambios parciales. Usa `--dry-run` para revisar el plan y `--atomic` con el hash del original para aplicarlo. Si cambia el archivo, repite la vista previa. Mantén el mismo destino en ambas llamadas. El compilador valida el proyecto en memoria y solo sustituye el archivo de entrada si pasa la comprobación. Ejecuta las pruebas después.

En MCP usa `dry_run`, después `write` y `expected_sha256`. Confirma la escritura con `written`. En LSP comprueba la versión antes de aplicar el grupo de cambios. Evita guardar a la vez desde otro programa. El bloqueo es cooperativo y no cubre varios archivos.
