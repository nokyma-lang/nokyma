# Contratos de Módulos Nokyma (`.nk`), Documentación `///` y API REST

> Generado automáticamente por `nokymac doc` verificando mediante compilación todos los bloques de ejemplo ```` ```nokyma ````.

## 2. Manifiestos Semánticos y Ejemplos Compilados por Módulo

### `std/collections.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/collections.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Sums all integers in a list deterministically.
fn list_sum(xs: List[Int]) -> Int
/// Returns true if `target` is present in `xs`.
fn list_contains_str(xs: List[String], target: String) -> Bool
/// Merges two string maps, with keys from `override_map` taking precedence.
fn map_merge_str(base: Map[String, String], override_map: Map[String, String]) -> Map[String, String]
```

### `std/result.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: std/result.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
adt StdResult = Ok(String) | Err(String)
/// Returns true if the result is Ok.
fn result_is_ok(r: StdResult) -> Bool
/// Unwraps Ok(v) or returns `fallback` on Err.
fn result_unwrap_or(r: StdResult, fallback: String) -> String
/// Enriches an Err with a context prefix before propagating with `?`.
fn result_with_context(r: StdResult, ctx: String) -> StdResult
```

