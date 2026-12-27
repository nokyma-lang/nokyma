# Política de Compatibilidad y Estabilidad de Nokyma

Nokyma (`nokymac`) sigue [Semantic Versioning 2.0.0](https://semver.org/) en toda la línea `1.x`.

## 1. Garantías de Estabilidad (`1.x`)

### Garantizado Estable
- **Sintaxis y Semántica del Núcleo**: Declaraciones (`fn`, `struct`, `type`, `interface`, `impl`, `task`, `test`, `import`), calificadores lineales de Perceus (`unique`, `borrow`, `borrow mut`), `match`, refinamientos `where`, propagación `?` y argumentos de tipo en llamada (`json_decode[T]`).
- **Códigos de Diagnóstico Estables (`NKxxxx`)**: Los códigos existentes (`NK0001`–`NK2602`) conservan su significado y se localizan de forma uniforme en los 8 idiomas soportados (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`). Nuevas condiciones de error reciben códigos nuevos (p. ej., `NK1211` en `v1.2.0`).
- **Firmas de la Librería Estándar con Capacidades**: Las primitivas existentes (`nokymac manifest`) no eliminan parámetros ni cambian tipos de retorno dentro de `1.x`. Las versiones menores (`1.y.0`) solo añaden primitivas o variantes falibles (`*_try`).
- **CLI y Salidas Estructuradas**: Los esquemas `--json` de `nokymac check`, `nokymac inspect`, `nokymac manifest`, `nokymac backends` y `nokymac test` son estrictamente aditivos en `1.x`.

### Experimental / Opt-In
- **Cobertura de Backends**: La Bytecode VM (`nokymac run`) y la Reference IR VM (`nokymac run --ir`) soportan el 100% del lenguaje y la stdlib. Los backends C11 AOT (`--native`) y Rust (`--emit-rust`) rechazan en compilación cualquier primitiva no soportada (`NK2601`/`NK2602`) según [backend_compatibility_matrix.md](../ai_ready/backend_compatibility_matrix.md).
- **Drivers Nativos en `.nk` (Fase 29+)**: Se introducirán junto a los drivers actuales con pruebas de paridad antes de cualquier migración.

## 2. Proceso de Deprecación

1. Toda característica deprecada se anuncia en `CHANGELOG.md` y `nokymac doc` durante al menos **dos versiones menores** antes de poder retirarse en una versión mayor (`2.0.0`).
2. Cuando existe reemplazo directo, `nokymac check` emite un `suggested_fix` con aplicabilidad `machine_applicable`.

## 3. Puertas de Calidad por Release

Toda release `1.x` debe superar:
- `cargo fmt --all -- --check` y `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace` y `nokymac test std`
- Puerta de uniformidad en 8 idiomas (`p30_02_mcp_a2a_and_uniform_diagnostics`)
- Paridad del catálogo de documentación y ejemplos compilables (`p3_04_stdlib_catalog_rustdoc_and_jsonl`)
- Cero deriva documental (`scripts/check_docs_drift.py`)
- Binarios multi-arquitectura (`x86_64` y `aarch64`) con `SHA-256` y `libnokyma_rt_cabi.a`.
