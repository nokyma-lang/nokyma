# Application target reports / Compatibilidad por aplicación

[Core #291](https://github.com/nokyma-lang/nokyma/issues/291) · Beta source builds only. The published `v0.10.0-beta.4` binary predates this option. Check the commit or CLI help. Disponible al compilar la rama con este cambio, aún sin publicar.

## Quick check / Prueba rápida

Save as `app.nk`. Guarda el ejemplo en `app.nk`.

```nokyma
fn main() -> Int {
    return 42
}
```

```bash
nokymac check --target aot --target-report app.nk
nokymac check --target vm --target-report benchmarks/http_json/server.nk
nokymac check --target aot --target-report benchmarks/http_json/server.nk
```

Run from the repository root. The first example should report `supported`. After [#303](https://github.com/nokyma-lang/nokyma/issues/303) (`http_json`) and [#304](https://github.com/nokyma-lang/nokyma/issues/304) (`http_accept_req` and `net_narrow` in C AOT with byte-for-byte VM parity and ASan+UBSan verification), `benchmarks/http_json/server.nk` now also reports `supported` with 0 blockers (end-to-end parity and `#292` performance evidence tracked in [#299](https://github.com/nokyma-lang/nokyma/issues/299)). Omit `--target-report` for the usual first diagnostic. The report is read-only and incompatible with `--fix`.

EN — In `http_json`, VM and C AOT use identical decimal text for finite floats (for example, `0.1`). NaN and infinities become JSON `null`.

ES — En `http_json`, la VM y AOT C escriben los decimales finitos de forma idéntica (por ejemplo, `0.1`). NaN y los infinitos se convierten en `null` de JSON.

## Reading schema 1

- Check `declared_support` first. Explicit backend rejections produce `blocked` and exit 1. Without rejections, unresolved indirect calls produce `unknown`, otherwise `supported`. Both exit 0. Frontend errors still produce a diagnostic. Check for the report schema before parsing fields.
- `blockers` groups each unsupported feature (NK2601) or primitive (NK2602) by enclosing function. Follow `path` from a root to that function. The analysis follows direct calls and lifted closures, including conditional branches. Without `main`, every function is a potential root. Inspect `unknown_calls` separately. Dynamic targets can hide more dependencies.
- `file` is relative to the working directory when possible. `spans` are half-open UTF-8 byte ranges. `callee_tokens` marks matching call names within the declaration. `declaration` gives enclosing source for synthesized or indirect operations. Generated code without an origin has null file and empty spans. Use these as navigation hints. Never apply patches based only on these spans.
- `link`, `execution` and `semantic_parity` remain `not_checked`. Build, run and compare outputs separately. The matrix lists declared capabilities. This report asks which of them the application needs.

## Uso con agentes

Ejecuta los comandos desde la raíz. Lee el JSON incluso si el proceso termina con código 1. En `blockers` sigue la ruta desde `main` hasta la función que usa la primitiva. Si falta `main`, se consideran todas las funciones como entradas posibles. Revisa `unknown_calls` antes de concluir que conoces todas las dependencias. Los rangos se expresan en bytes UTF-8 y pueden abarcar la declaración completa. El chequeo estático no demuestra que la aplicación enlace, se ejecute o produzca los mismos resultados que la VM.

## Regression evidence / Evidencia de regresión

Run `cargo build --locked` and `python3 scripts/target_reports.py`. Inspect the seven reports and `delta.json` in the CI artifact `application-target-reports`, alongside the pinned Examples and Playground checks. Use `--update` only after reviewing intentional snapshot changes. CI compares against the first parent when a baseline exists.
