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

## Counting retained values / Recuento de valores retenidos

[Core #295](https://github.com/nokyma-lang/nokyma/issues/295) · Beta source change after the published `v0.10.0-beta.4`. The VM now counts retained nodes during parsing. Each array, object or scalar contributes one node. Object keys do not count as separate nodes. When a decoded key repeats, the overwritten subtree is deducted. The [live budget](Resource-Budgets) still charges the original input length plus the same structural estimate. The entire input must parse, even when only one field is read.

El compilador de la rama beta conserva las reglas de cuota y de enteros. Cada contenedor o valor cuenta una vez. Al repetir una clave se descuenta el subárbol sustituido. Se valida el documento completo y se mantiene el coste de los bytes originales. El ejemplo devuelve 42 y conserva dos nodos.

```nokyma
fn main() -> Int {
    return match json_parse("{\"v\":[1,2],\"v\":42}") {
        JsonParseResult::JsonOk(doc) => jdoc_int(doc, "v"),
        JsonParseResult::JsonInvalid(_) => -1
    }
}
```

Run the following from the source checkout. Ejecuta desde la raíz del repositorio.

```bash
cargo build --release --locked --features bench-counters --example phase_probe
python3 benchmarks/json_reads.py
```

## Indexed reads / Lecturas con índice

The beta VM can keep the original string and a sorted index for flat objects with 1–16 distinct, unescaped keys and exact signed 64-bit integer values. It checks every field and the trailing input before returning `JsonOk`. The index stores byte ranges and parsed numbers. Repeated reads and canonical serialization reuse them. The VM uses the general parser for other documents, including duplicates, escaped keys, nested values, mixed types and buffers with capacity above 4096 bytes or twice their length. These are internal selection rules. They impose no new limits on JSON input. A late fallback can rescan a prefix.

La VM de la beta puede conservar la cadena original y un índice ordenado en objetos planos con entre 1 y 16 claves únicas sin escapes y valores enteros exactos de 64 bits con signo. Valida todos los campos y el final de la entrada antes de devolver `JsonOk`. Las consultas y la serialización canónica reutilizan las claves y los números. El analizador general sigue cubriendo duplicados, escapes, anidamiento, tipos mixtos y búferes con capacidad superior a 4096 bytes o al doble de su longitud. Estos criterios internos no limitan los documentos aceptados. Si cambia al analizador general puede volver a leer el prefijo.

The [benchmark](Backend-Benchmarks) compares a tree with a separate walk (`walk`), a counted tree (`count`), the original experimental JsonTape reader (`tape`) and the VM parser (`vm`). See `target/json-reads.json` for batches, allocations and bytes. The eight-integer fixture exercises the index. The mixed product object checks the general parser. Results exclude VM dispatch, handle creation, HTTP and C AOT.

El banco de pruebas compara cuatro estrategias sobre un objeto de ocho enteros y comprueba la ruta general con un objeto de tipos mixtos. Mide el análisis seguido de la lectura de un campo, de ocho o de la serialización completa. Excluye el despacho de la VM, la creación del manejador, HTTP y AOT C.

### Allocation evidence / Asignaciones de memoria

Linux x86-64, release probe, allocations including reallocations per parse and operation / Asignaciones incluidas las reasignaciones por análisis y operación.

| Operation / Operación | Counted tree / Árbol | VM |
|---|---:|---:|
| One field / Un campo | 9 | 2 |
| Eight fields / Ocho campos | 9 | 2 |
| Canonical JSON / JSON canónico | 38 | 3 |
| Mixed object, canonical / Objeto mixto, canónico | 34 | 34 |

CI checks the allocation threshold on AMD64 and ARM64. Timing samples are reported separately. Fewer allocations do not guarantee lower latency for every input.

CI verifica el umbral de asignaciones en AMD64 y ARM64. Los tiempos se registran por separado. Menos asignaciones no garantizan menor latencia en todos los documentos.
