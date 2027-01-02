# JSON integers / Enteros JSON

**Availability** · [Core #289](https://github.com/nokyma-lang/nokyma/issues/289) describes a beta source change. The published `v0.10.0-beta.4` binary predates it. Check the commit or run the probe below. A version string alone cannot distinguish a local build from the published binary.

**Disponibilidad** · Esta mejora del código fuente aún no forma parte del binario publicado de `v0.10.0-beta.4`. Comprueba el commit o ejecuta la prueba. La versión por sí sola puede coincidir con una compilación local.

## Contract for developers and agents

For `json_parse` followed by `jdoc_int`, use an object field whose numeric value is an exact signed 64-bit integer. Keep external identifiers as strings when their formatting matters or another system might round them. Validate untrusted inputs before invoking a strict accessor. Parse success does not prove that the field exists or has the required type.

| Input field | Candidate VM and C AOT |
|---|---|
| `0`, `1e3`, `12500e-2` | `0`, `1000`, `125` |
| `9007199254740993` | `9007199254740993` |
| `-9223372036854775808` to `9223372036854775807` | Exact integer if integral |
| `1.5`, `9223372036854775808` | Runtime error, no truncation |
| Missing, `null`, `"42"` | Distinct runtime errors |
| Duplicate decoded keys | Last occurrence wins |
| Invalid number syntax, e.g. `01` | `JsonInvalid` during parsing |

VM-only `jdoc_int_or` uses its default for missing or null values. Wrong types, fractions and overflow still fail. The exact conversion applies to the original JSON text. A PostgreSQL driver value already converted to floating point cannot recover lost digits. Read large identifiers as text. This contract does not cover every JSON API, Rust emission or WASM.

## Guía rápida

Usa `json_parse` y después `jdoc_int` para leer un entero de 64 bits con signo. Se admiten decimales y exponentes cuyo valor sea entero exacto. Los valores fraccionarios, el desbordamiento, un campo ausente, `null` o texto provocan error. Si hay claves repetidas tras decodificarlas, prevalece la última. En la VM, `jdoc_int_or` solo usa el valor por defecto si la clave falta o contiene `null`. Conserva los identificadores externos como texto. Valida las entradas antes de usar el acceso estricto.

## Executable probe / Prueba ejecutable

Save as `amount.nk`. Run `nokymac run amount.nk` and `nokymac build --native -o amount amount.nk`, then `./amount`. Both candidate engines return `1000`. The published beta's native executable returns `1`. Its VM also rounds some large integers.

Guarda el código como `amount.nk` y ejecuta los comandos anteriores. Ambos motores corregidos devuelven `1000`. El binario nativo de la beta publicada devuelve `1` y su VM redondea ciertos enteros grandes.

```nokyma
fn main() -> Int {
    return match json_parse("{\"price_cents\":1e3}") {
        JsonParseResult::JsonOk(doc) => jdoc_int(doc, "price_cents"),
        JsonParseResult::JsonInvalid(_) => -1
    }
}
```

[Examples #45](https://github.com/nokyma-lang/nokyma-examples/pull/45) · [Playground #37](https://github.com/nokyma-lang/nokyma-playground/pull/37) · [Conformance cases](https://github.com/nokyma-lang/nokyma/blob/main/scripts/json_parity.py)
