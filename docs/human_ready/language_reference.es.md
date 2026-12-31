> [🇬🇧 English](language_reference.md) | 🇪🇸 **Español**

# Manual de Referencia del Lenguaje Nokyma (LRM — `v0.10.0-alpha.1`)

Nokyma es un lenguaje estáticamente tipado, orientado a expresiones, sin GC, con propiedad lineal **Perceus** y seguridad por capacidades de objetos.

---

## 1. Tipos Primitivos e Incorporados

| Tipo | Descripción |
| :--- | :--- |
| `Int` | Entero con signo de 64 bits (`i64`) con trampa de desbordamiento tanto en VM como en AOT C11. |
| `Float` | Flotante IEEE 754 de 64 bits (`f64`). **Nunca usar para dinero** (usar enteros en céntimos o `Money`). |
| `Bool` | `true` o `false`. Operadores lógicos: `and`, `or`, `!`. |
| `String` | Cadena UTF-8 inmutable con propiedad `.length` y concatenación `+`. |
| `Unit` | Tipo vacío (equivalente a `()`). |
| `List[T]` | Lista dinámica homogénea (`[1, 2, 3]`, `xs[i]`, `xs.length`, `xs.push(v)` sobre `let mut`). |
| `Map[K, V]` | Mapa clave-valor persistente/COW (`map_new`, `map_set`, `map_get_or`, `map_has`, `map_remove`, `map_keys`, `map_len`). |
| `Channel[T]` | Canal tipado thread-safe (`channel()`, `channel_bounded(cap)`, `send`, `recv`, `recv_timeout_or`). |
| `Matrix` | Matriz 2D contigua `f64` con reutilización *in-place* Perceus (`rc == 1`) y kernels SIMD por bloques. |
| `Money`, `JsonDoc` | Tipo monetario exacto ISO 4217 en unidades menores y handle JSON parseado en una sola pasada. |
| Capacidades y Handles Lineales | `FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `ClockCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`, `unique PgTx`, `unique KvTx`, `unique HttpReply`, `unique QueueMsg`. |

---

## 2. Variables, Mutabilidad y Flujo de Control

- **Sin puntos y coma:** las sentencias terminan en saltos de línea.
- **Inmutabilidad por defecto:** `let x = 10` no puede reasignarse; usa `let mut x = 10`.
- **Descarte explícito:** `let _ = expr` descarta valores no lineales; descartar un recurso lineal `unique` es error de compilación (`NK1203`).
- **Condicionales y bucles:** `if cond { ... } else if ... { ... } else { ... }` (expresión o sentencia), `while cond { ... }` con `break` y `continue`.
- **Operador pipeline (`|>`):** `x |> f(y)` se desazucara a `f(x, y)`.

---

## 3. Funciones, Closures, Contratos y Tipos Refinados

- **Tipos refinados:** `type Port = Int where value >= 1 and value <= 65535` (variable implícita `value`).
- **Pre/postcondiciones:** `requires <bool_expr>` y `ensures <bool_expr>` (variable implícita `result`). Se evalúan como aserciones en tiempo de ejecución en IR (no pruebas SMT).
- **Closures de primera clase:** `(x: Int) => x * 2` con firmas tipadas `Fn(Int) -> Int`. Capturar un `borrow` en un closure que escapa o en `spawn` se rechaza en compilación.
- **Visibilidad e imports:** `pub fn ...`, `import "ruta.nk"`, `import "std/http_router.nk" as router` (`router::route_match`). Los imports están confinados a la raíz del proyecto, `std/` y dependencias en `nokyma.policy.json` (`NK0203` en violación, `NK0202` en ciclo).

---

## 4. Structs, ADTs Genéricos, `match`, `?` e Interfaces

- **Structs y tipos suma (ADTs) genéricos:**
  ```nokyma
  struct Page[T] { items: List[T], total: Int }
  type Res[T] = Ok(T) | Err(String)
  ```
- **`match` exhaustivo:** todas las variantes de un ADT (o `true`/`false` para `Bool`, o comodín `_`) deben cubrirse en compilación.
- **Propagación de errores (`?`):** extrae el único payload de la variante de éxito y retorna anticipadamente el payload de error mediante la variante de error resuelta del tipo de retorno. Los protocolos admitidos son el `Result[T, E]` genérico predeclarado, ADT de usuario con exactamente `Ok(T) | Err(E)`, el `StdResult` heredado, `PgCommitResult` y `JsonParseResult` (`JsonOk(JsonDoc) | JsonInvalid(String)`). El operando se evalúa una sola vez y la compatibilidad de los payloads de error genéricos se comprueba estáticamente. `HttpResult` sigue siendo compatible con `match`, pero no con `?`, porque `HttpOk` contiene dos payloads.
- **Errores recuperables de drivers:** `Result[T, E]` es el ADT genérico de resultado; el error estándar de driver es `DriverError = Failure(ErrorKind, String)`, donde `ErrorKind` es un enum cerrado de categorías estables. `Result[T, DriverError]` es la firma reutilizable recomendada para drivers. El helper Rust compartido puede limitar y redactar el detalle; los drivers se están migrando a él y los adaptadores nunca deben incluir secretos en ese texto.
- **Interfaces (`interface` / `impl`):** los métodos usan `borrow self: Self` o `unique self: Self` y heredan automáticamente todos los contratos `requires`/`ensures` de la interfaz (sustitución de Liskov).

---

## 5. Propiedad Lineal (`unique` / `borrow`) y Concurrencia (`task` / `spawn` / `sync`)

- `unique` exige consumo único (*use-after-move* es `NK1201`; consumo externo en `while` es `NK1204`).
- `borrow` es una vista temporal de solo lectura que no puede promoverse a `unique` (`NK1202`) ni enviarse entre hilos.
- `sync { spawn worker(ch) }` espera a todos los hilos OS lanzados antes de salir del bloque `sync` y propaga errores de tareas de forma determinista (tanto en Bytecode VM como en AOT C11 `pthreads` vía `setjmp`).

---

## 6. Tests Nativos (`test "..." { ... }`) y Doc-Comments (`///`)

- Los bloques `test "descripción" { ... }` se descubren y ejecutan aisladamente con `nokymac test [--json] [--junit]`.
- Los comentarios `///` se adjuntan a declaraciones y son extraídos por `nokymac doc` al Portal API, OpenAPI 3.1 y corpus `llms.txt`.
