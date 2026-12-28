# Referencia Completa de la Librería Estándar (`nokymac stdlib`)

> Documento autogenerado desde la tabla de símbolos del compilador y el catálogo semántico verificado (`nokymac doc`). Todas las firmas incluyen nombres explícitos de parámetros, semántica de memoria Perceus y ejemplos `.nk` compilados.

## 1. Capacidades y Recursos Lineales Opacos

| Tipo Opaco | Rol de Seguridad / Memoria |
| :--- | :--- |
| `FsCap` | Capacidad de sistema de ficheros confinada a un directorio raíz canónico. |
| `NetCap` | Capacidad de red confinada a una lista blanca explícita de `host:puerto`. |
| `EnvCap` | Capacidad de lectura de variables de entorno restringida por lista blanca. |
| `ConfigCap` | Capacidad de configuración multi-stage (`default.json` + `<stage>.json` + overrides `EnvCap`). |
| `ClockCap` | Recurso nativo gestionado por el runtime. |
| `RandCap` | Recurso nativo gestionado por el runtime. |
| `StdioCap` | Recurso nativo gestionado por el runtime. |
| `Money` | Recurso nativo gestionado por el runtime. |
| `JsonDoc` | Árbol JSON inmutable pre-parseado en una sola pasada (`Arc<JsonVal>`) con acceso `O(log K)` / `O(1)`. |
| `Matrix` | Matriz 2D contigua `f64` con reutilización de buffer in-place Perceus. |
| `KvStore` | Almacén clave-valor transaccional en memoria. |
| `KvTx` | Transacción lineal en memoria (`unique KvTx`) con `ROLLBACK` automático en `Drop`. |
| `HttpListener` | Socket servidor HTTP/1.1 activo autorizado por `NetCap`. |
| `HttpReply` | Token lineal de respuesta HTTP (`unique HttpReply`) con auto-500 en `Drop`. |
| `QueueCap` | Cola transaccional multi-agente con soporte integrado de Dead-Letter Queue. |
| `QueueMsg` | Lease lineal de mensaje (`unique QueueMsg`) con reencolado automático en `Drop`. |
| `SftpCap` | Cliente SFTP confinado con verificación criptográfica lateral `.sha256`. |
| `EmailCap` | Pasarela de correo anti-exfiltración con dominios destinatarios restringidos. |
| `PgCap` | Capacidad de conexión autenticada (SCRAM-SHA-256) a PostgreSQL v3.0. |
| `PgTx` | Transacción SQL lineal (`unique PgTx`) con `ROLLBACK` automático en `PERCEUS_DROP`. |
| `MongoCap` | Capacidad de proyección y lectura CQRS sobre MongoDB (`OP_MSG` + `BSON`). |
| `TcpConn` | Recurso nativo gestionado por el runtime. |
| `CancellationToken` | Recurso nativo gestionado por el runtime. |
| `Fn` | Recurso nativo gestionado por el runtime. |

## 2. Tipos Suma Predeclarados (ADTs sin Excepciones)

- **`Result[T, E]`** = `Ok(T) | Err(E)`
- **`Option[T]`** = `Some(T) | None`
- **`ChannelSendOutcome`** = `Sent | Cancelled`
- **`ChannelRecvOutcome[T]`** = `Received(T) | Cancelled | TimedOut`
- **`ErrorKind`** = `Timeout | Unavailable | AuthFailed | PermissionDenied | NotFound | InvalidInput | Conflict | ResourceExhausted | Malformed | AmbiguousWrite | Internal`
- **`DriverError`** = `Failure(ErrorKind, String)`
- **`EnvelopeResult`** = `Verified(String, Int, String) | Rejected(String)`
- **`HttpResult`** = `HttpOk(Int, String) | HttpErr(String)`
- **`HttpInbound`** = `HttpReq(String, String, String, String, unique HttpReply)`
- **`HttpInboundReq`** = `HttpReqFull(String, String, String, String, String, unique HttpReply)`
- **`QueueLease`** = `QueueItem(unique QueueMsg) | QueueEmpty`
- **`JsonParseResult`** = `JsonOk(JsonDoc) | JsonInvalid(String)`
- **`PgCommitResult`** = `Ok(Bool) | Err(String)`

## 3. Catálogo Detallado de Primitivas y Ejemplos de Uso

### Core Primitives, Strings & Concurrency

Polymorphic core primitives, string routing helpers, and Share-Nothing channels.

#### `fn err_context(result: R, context: String) -> R`

- **Descripción:** Wraps an `Err`/`JsonInvalid` value with a business context prefix while leaving `Ok`/`JsonOk` untouched; ideal before `?`.
- **Memoria / Perceus:** Enriches Err/JsonInvalid before ? propagation

```nokyma
test "err context" {
    let r = err_context(json_parse("bad"), "loading config")
    let msg = match r {
        JsonParseResult::JsonOk(_) => "",
        JsonParseResult::JsonInvalid(e) => e
    }
    assert(str_starts_with(msg, "loading config:"), "wrapped")
}
```

#### `fn map_new() -> Map[String, V]`

- **Descripción:** Creates an empty deterministic ordered `Map[String, V]` backed by `BTreeMap`.
- **Memoria / Perceus:** Deterministic ordered BTreeMap

```nokyma
test "map basics" {
    let m = map_set(map_new(), "a", 42)
    assert(map_get(m, "a", 0) == 42, "map lookup")
}
```

#### `fn map_set(map: Map[String, V], key: String, value: V) -> Map[String, V]`

- **Descripción:** Returns a new `Map[String, V]` with `key` mapped to `value` (immutable copy-on-write).
- **Memoria / Perceus:** Immutable copy-on-write update

```nokyma
test "map set" {
    let m = map_set(map_new(), "lang", "en")
    assert(map_len(m) == 1, "size 1")
}
```

#### `fn map_get(map: Map[String, V], key: String, default: V) -> V`

- **Descripción:** Returns the value associated with `key` in `map`, or `default` if absent (legacy alias of `map_get_or`).
- **Memoria / Perceus:** Typed lookup with default (alias of map_get_or)

```nokyma
test "map get" {
    let m = map_new()
    assert(map_get(m, "missing", 7) == 7, "fallback")
}
```

#### `fn map_get_or(map: Map[String, V], key: String, default: V) -> V`

- **Descripción:** Canonical fallback lookup following the uniform `(resource, key, default)` + `*_or` stdlib convention.
- **Memoria / Perceus:** Canonical typed lookup with fallback default (uniform *_or convention)

```nokyma
test "map get or" {
    let m = map_new()
    assert(map_get_or(m, "missing", 7) == 7, "fallback")
}
```

#### `fn map_has(map: Map[String, V], key: String) -> Bool`

- **Descripción:** Returns `true` if `key` exists in `map`.
- **Memoria / Perceus:** Key membership check

```nokyma
test "map has" {
    let m = map_set(map_new(), "k", true)
    assert(map_has(m, "k"), "key exists")
}
```

#### `fn map_remove(map: Map[String, V], key: String) -> Map[String, V]`

- **Descripción:** Returns a new `Map[String, V]` with `key` removed.
- **Memoria / Perceus:** Immutable key removal

```nokyma
test "map remove" {
    let m = map_remove(map_set(map_new(), "k", 1), "k")
    assert(map_len(m) == 0, "removed")
}
```

#### `fn map_keys(map: Map[String, V]) -> List[String]`

- **Descripción:** Returns a lexicographically sorted `List[String]` of all keys in `map`.
- **Memoria / Perceus:** Sorted key list

```nokyma
test "map keys" {
    let m = map_set(map_set(map_new(), "b", 2), "a", 1)
    let ks = map_keys(m)
    assert(ks[0] == "a", "sorted keys")
}
```

#### `fn map_len(map: Map[String, V]) -> Int`

- **Descripción:** Returns the number of key-value pairs stored in `map`.
- **Memoria / Perceus:** Map entry count

```nokyma
test "map len" {
    assert(map_len(map_new()) == 0, "empty")
}
```

#### `fn assert(cond: Bool, msg: String) -> Unit`

- **Descripción:** Verifies a boolean condition at runtime and aborts with `Assertion failed: <msg>` if false; ideal for `test "..." { ... }` blocks.
- **Memoria / Perceus:** Core testing assertion

```nokyma
test "basic math" {
    assert(21 * 2 == 42, "21 * 2 must equal 42")
}
```

#### `fn print(value: T) -> Unit`

- **Descripción:** Imprime cualquier valor tipado en la salida estándar formateado de forma determinista y devuelve `Unit`.
- **Memoria / Perceus:** Polymorphic

```nokyma
fn demo_print() {
    print("Hola Nokyma")
}
```

#### `fn to_string(value: T) -> String`

- **Descripción:** Convierte explícitamente cualquier valor primitivo, colección o estructura a su representación `String`.
- **Memoria / Perceus:** Polymorphic

```nokyma
fn demo_to_string(n: Int) -> String {
    return "total=" + to_string(n)
}
```

#### `fn json_stringify(value: T) -> String`

- **Descripción:** Serializa cualquier valor, `struct` o lista a JSON RFC 8259 canónico con claves ordenadas lexicográficamente.
- **Memoria / Perceus:** Canonical deterministic JSON

```nokyma
struct Evento { id: String, ok: Bool }
fn demo_stringify(e: Evento) -> String {
    return json_stringify(e)
}
```

#### `fn json_encode(value: T) -> String`

- **Descripción:** Serializes any pure Nokyma value (`Struct`, `Option`, `List`, `Map`, ADT, scalar) into canonical deterministic JSON.
- **Memoria / Perceus:** Canonical deterministic JSON (alias of json_stringify)

```nokyma
test "json_encode" {
    assert(json_encode([1, 2, 3]) == "[1,2,3]", "json_encode")
}
```

#### `fn json_decode[T](raw: String) -> Result[T, DecodeError]`

- **Descripción:** Decodes `raw` JSON into a statically typed target `T` (`json_decode[T](raw)`), validating structs, `Option`, `List`, `Map`, ADTs, and non-aborting `where` refinements into `Result[T, DecodeError]`.
- **Memoria / Perceus:** Typed JSON decoder with non-aborting where-refinement validation

```nokyma
struct Item { name: String, qty: Int }
test "json_decode" {
    let r = json_decode[Item]("{\"name\":\"bone\",\"qty\":2}")
    let ok = match r { Result::Ok(it) => it.qty == 2, Result::Err(_) => false }
    assert(ok, "decoded Item")
}
```

#### `fn abs(x: Int | Float) -> Int | Float`

- **Descripción:** Returns the absolute value of an `Int` or `Float`.
- **Memoria / Perceus:** Polymorphic numeric absolute value

```nokyma
test "abs" {
    assert(abs(-7) == 7, "abs int")
}
```

#### `fn min(a: Int | Float, b: Int | Float) -> Int | Float`

- **Descripción:** Returns the smaller of two `Int` or `Float` values.
- **Memoria / Perceus:** Polymorphic minimum

```nokyma
test "min" {
    assert(min(3, 9) == 3, "min")
}
```

#### `fn max(a: Int | Float, b: Int | Float) -> Int | Float`

- **Descripción:** Returns the larger of two `Int` or `Float` values.
- **Memoria / Perceus:** Polymorphic maximum

```nokyma
test "max" {
    assert(max(3, 9) == 9, "max")
}
```

#### `fn clamp(value: Int | Float, lo: Int | Float, hi: Int | Float) -> Int | Float`

- **Descripción:** Clamps `value` into the inclusive range `[lo, hi]`.
- **Memoria / Perceus:** Polymorphic range clamp

```nokyma
test "clamp" {
    assert(clamp(15, 0, 10) == 10, "clamp")
}
```

#### `fn map_get_opt(map: Map[String, V], key: String) -> Option[V]`

- **Descripción:** Looks up `key` in `Map[String, V]`, returning `Option::Some(v)` or `Option::None`.
- **Memoria / Perceus:** Optional map lookup

```nokyma
test "map_get_opt" {
    let m = map_new() |> map_set("a", 7)
    let v = match map_get_opt(m, "a") { Option::Some(x) => x, Option::None => 0 }
    assert(v == 7, "map_get_opt")
}
```

#### `fn map_values(map: Map[String, V]) -> List[V]`

- **Descripción:** Returns the values of `Map[String, V]` in deterministic sorted-key order.
- **Memoria / Perceus:** Sorted-key map values

```nokyma
test "map_values" {
    let m = map_new() |> map_set("b", 2) |> map_set("a", 1)
    let vs = map_values(m)
    assert(vs.length == 2 and vs[0] == 1, "map_values")
}
```

#### `fn list_get(list: List[T], index: Int) -> Option[T]`

- **Descripción:** Safely reads `list[index]` as `Option[T]` (`Option::None` if out of bounds).
- **Memoria / Perceus:** Bounds-safe optional list indexing

```nokyma
test "list_get" {
    let v = match list_get([10, 20], 1) { Option::Some(x) => x, Option::None => 0 }
    assert(v == 20, "list_get")
}
```

#### `fn list_slice(list: List[T], start: Int, end: Int) -> List[T]`

- **Descripción:** Returns a new sublist covering `[start, end)` clamped to bounds.
- **Memoria / Perceus:** Clamped sublist copy

```nokyma
test "list_slice" {
    let s = list_slice([1, 2, 3, 4], 1, 3)
    assert(s.length == 2 and s[0] == 2, "list_slice")
}
```

#### `fn list_concat(a: List[T], b: List[T]) -> List[T]`

- **Descripción:** Concatenates two lists of the same element type into a new list.
- **Memoria / Perceus:** Concatenates two lists

```nokyma
test "list_concat" {
    assert(list_concat([1, 2], [3]).length == 3, "concat")
}
```

#### `fn list_reverse(list: List[T]) -> List[T]`

- **Descripción:** Returns a reversed copy of `list`.
- **Memoria / Perceus:** Reversed copy of list

```nokyma
test "list_reverse" {
    let r = list_reverse([1, 2, 3])
    assert(r[0] == 3, "reverse")
}
```

#### `fn list_contains(list: List[T], item: T) -> Bool`

- **Descripción:** Returns `true` if `item` equals any element of `list`.
- **Memoria / Perceus:** Element membership test

```nokyma
test "list_contains" {
    assert(list_contains(["a", "b"], "b"), "contains")
}
```

#### `fn list_index_of(list: List[T], item: T) -> Int`

- **Descripción:** Returns the first 0-based index of `item` in `list`, or `-1`.
- **Memoria / Perceus:** First 0-based index or -1

```nokyma
test "list_index_of" {
    assert(list_index_of([10, 20, 30], 20) == 1, "index_of")
}
```

#### `fn list_sort(list: List[Int | Float | String | Bool]) -> List[T]`

- **Descripción:** Returns a deterministically sorted copy of `List[Int|Float|String|Bool]`.
- **Memoria / Perceus:** Deterministic ascending sort

```nokyma
test "list_sort" {
    let s = list_sort([3, 1, 2])
    assert(s[0] == 1 and s[2] == 3, "sorted")
}
```

#### `fn list_dedup(list: List[T]) -> List[T]`

- **Descripción:** Returns a copy of `list` with duplicate elements removed (preserving first-seen order).
- **Memoria / Perceus:** Deduplicates preserving first-seen order

```nokyma
test "list_dedup" {
    assert(list_dedup([1, 2, 1, 3, 2]).length == 3, "dedup")
}
```

#### `fn to_int(value: Int | Float | Bool | String) -> Int`

- **Descripción:** Convierte un `Int`, `Float` (truncado), `Bool` (1/0) o `String` numérico a `Int`; falla en runtime si el texto no es entero válido.
- **Memoria / Perceus:** Explicit conversion

```nokyma
fn demo_to_int() -> Int {
    return to_int("42")
}
```

#### `fn to_float(value: Int | Float | String) -> Float`

- **Descripción:** Convierte un `Int`, `Float` o `String` decimal a `Float` IEEE-754 de 64 bits.
- **Memoria / Perceus:** Explicit conversion

```nokyma
fn demo_to_float() -> Float {
    return to_float("19.95")
}
```

#### `fn channel[T]() -> Channel[T]`

- **Descripción:** Crea un canal tipado `Channel[T]` seguro entre hilos para concurrencia Share-Nothing sin `Mutex` expuestos.
- **Memoria / Perceus:** Share-Nothing channel between tasks

```nokyma
fn demo_channel() -> Int {
    let ch: Channel[Int] = channel()
    send(ch, 7)
    return recv(ch)
}
```

#### `fn channel_bounded[T](cap: Int) -> Channel[T]`

- **Descripción:** Creates a bounded Share-Nothing `Channel[T]` with capacity `cap` that applies deterministic backpressure when full.
- **Memoria / Perceus:** Bounded Share-Nothing channel with backpressure

```nokyma
fn demo_channel_bounded() -> Int {
    let ch: Channel[Int] = channel_bounded(4)
    send(ch, 42)
    return recv(ch)
}
```

#### `fn send(channel: Channel[T], msg: unique T) -> Unit`

- **Descripción:** Envía `mensaje` por `canal` transfiriendo propiedad si es `unique` y prohibiendo en compilación valores prestados (`borrow` y `borrow mut`).
- **Memoria / Perceus:** Transfers ownership into channel

```nokyma
fn demo_send(ch: Channel[String]) {
    send(ch, "listo")
}
```

#### `fn recv(channel: Channel[T]) -> T`

- **Descripción:** Bloquea la tarea actual hasta recibir el siguiente valor tipado `T` desde `canal`.
- **Memoria / Perceus:** Typed blocking receive

```nokyma
fn demo_recv(ch: Channel[Int]) -> Int {
    return recv(ch)
}
```

#### `fn recv_timeout_or(channel: Channel[T], timeout_ms: Int, default: T) -> T`

- **Descripción:** Waits up to `timeout_ms` milliseconds for a value from `ch`, returning `default` if the deadline elapses.
- **Memoria / Perceus:** Typed receive with millisecond timeout fallback

```nokyma
fn demo_recv_timeout() -> Int {
    let ch: Channel[Int] = channel()
    return recv_timeout_or(ch, 5, -1)
}
```

#### `fn current_cancel_token() -> CancellationToken`

- **Descripción:** Returns an opaque cloneable handle to the current task's hierarchical cancellation context.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_current_cancel_token() -> Bool {
    let token = current_cancel_token()
    return is_cancelled(token)
}
```

#### `fn is_cancelled(token: CancellationToken) -> Bool`

- **Descripción:** Checks whether the supplied cancellation context or one of its ancestors has been cancelled.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_is_cancelled(token: CancellationToken) -> Bool {
    return is_cancelled(token)
}
```

#### `fn cancel_token(token: CancellationToken) -> Unit`

- **Descripción:** Requests monotonic cooperative cancellation of the supplied context and its descendants, never its parent or siblings.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_cancel_token(token: CancellationToken) {
    cancel_token(token)
}
```

#### `fn sleep_ms(ms: Int) -> Unit`

- **Descripción:** Suspends the current thread/task for `ms` milliseconds.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_sleep() {
    sleep_ms(1)
}
```

#### `fn normalize(tensor: unique Tensor) -> unique Tensor`

- **Descripción:** Normaliza un `unique Tensor` unidimensional consumiendo y devolviendo su propiedad exclusiva.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_norm(unique t: Tensor) -> unique Tensor {
    return normalize(t)
}
```

#### `fn compute(tensor: unique Tensor, factor: Int) -> unique Tensor`

- **Descripción:** Aplica transformación escalar por `factor` sobre un `unique Tensor` reutilizando su memoria lineal.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_compute(unique t: Tensor) -> unique Tensor {
    return compute(t, 3)
}
```

#### `fn calculate_metrics(tensor: borrow Tensor) -> Unit`

- **Descripción:** Inspecciona métricas de un `Tensor` en modo lectura (`borrow`) sin consumir su propiedad.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_metrics(borrow t: Tensor) {
    calculate_metrics(t)
}
```

#### `fn str_starts_with(texto: String, prefijo: String) -> Bool`

- **Descripción:** Devuelve `true` si `texto` comienza exactamente por `prefijo` (ideal para enrutadores HTTP verticales).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_starts(ruta: String) -> Bool {
    return str_starts_with(ruta, "/pets/")
}
```

#### `fn str_slice(texto: String, inicio_char: Int, fin_char: Int) -> String`

- **Descripción:** Extrae de forma segura sobre caracteres UTF-8 la subcadena `[inicio_char..fin_char)` acotando índices fuera de rango.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_slice() -> String {
    return str_slice("/pets/pet-01", 6, 12)
}
```

#### `fn sign_cap_from_seed(seed_hex: String) -> SignCap`

- **Descripción:** Mints an opaque `SignCap` Ed25519 signing capability from a 32-byte hex seed without exposing private key bytes to user code.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_sign_cap(seed_hex: String) -> String {
    let cap = sign_cap_from_seed(seed_hex)
    return sign_cap_public_key(cap)
}
```

#### `fn sign_cap_public_key(signer: borrow SignCap) -> String`

- **Descripción:** Returns the 64-char hex Ed25519 public key associated with a borrowed opaque `SignCap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sign_pub(borrow signer: SignCap) -> String {
    return sign_cap_public_key(signer)
}
```

#### `fn sign_cap_sign(signer: borrow SignCap, message: String) -> String`

- **Descripción:** Signs `message` with Ed25519 (RFC 8032) using a borrowed opaque `SignCap` without passing raw private key strings.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sign_msg(borrow signer: SignCap, msg: String) -> String {
    return sign_cap_sign(signer, msg)
}
```

#### `fn str_contains(text: String, sub: String) -> Bool`

- **Descripción:** Returns `true` if `text` contains substring `sub`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str contains" {
    assert(str_contains("HTTP/1.1 200 OK", "200"), "contains 200")
}
```

#### `fn str_index_of(text: String, sub: String) -> Int`

- **Descripción:** Returns the 0-based character index of the first occurrence of `sub` in `text`, or `-1` if absent.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str index of" {
    assert(str_index_of("a:b", ":") == 1, "colon index")
}
```

#### `fn str_trim(text: String) -> String`

- **Descripción:** Returns `text` with leading and trailing ASCII/Unicode whitespace stripped.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str trim" {
    assert(str_trim("  ok \r\n") == "ok", "trimmed")
}
```

#### `fn str_split(text: String, sep: String) -> List[String]`

- **Descripción:** Splits `text` by delimiter `sep` and returns a `List[String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str split" {
    let parts = str_split("a,b,c", ",")
    assert(parts.length == 3, "3 parts")
}
```

#### `fn parse_int(raw: String) -> Result[Int, String]`

- **Descripción:** Parses a base-10 integer string without panicking, returning `Result[Int, String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "parse_int" {
    let ok = match parse_int("42") { Result::Ok(n) => n, Result::Err(_) => 0 }
    assert(ok == 42, "parsed 42")
}
```

#### `fn parse_float(raw: String) -> Result[Float, String]`

- **Descripción:** Parses a finite floating-point string without panicking, returning `Result[Float, String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "parse_float" {
    let ok = match parse_float("3.5") { Result::Ok(x) => x, Result::Err(_) => 0.0 }
    assert(ok > 3.0, "parsed float")
}
```

#### `fn parse_bool(raw: String) -> Result[Bool, String]`

- **Descripción:** Parses `"true"` or `"false"` without panicking, returning `Result[Bool, String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "parse_bool" {
    let ok = match parse_bool("true") { Result::Ok(b) => b, Result::Err(_) => false }
    assert(ok, "parsed true")
}
```

#### `fn pow(base: Float, exp: Float) -> Float`

- **Descripción:** Raises `Float` `base` to `Float` `exp` (`base^exp`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "pow" {
    assert(pow(2.0, 3.0) == 8.0, "2^3")
}
```

#### `fn int_pow(base: Int, exp: Int) -> Int`

- **Descripción:** Raises `Int` `base` to non-negative `Int` `exp` with saturating arithmetic.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "int_pow" {
    assert(int_pow(2, 10) == 1024, "2^10")
}
```

#### `fn sqrt(x: Float) -> Float`

- **Descripción:** Returns the square root of `Float` `x`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "sqrt" {
    assert(sqrt(9.0) == 3.0, "sqrt 9")
}
```

#### `fn floor(x: Float) -> Int`

- **Descripción:** Returns the largest integer value less than or equal to `x` as `Int`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "floor" {
    assert(floor(3.9) == 3, "floor")
}
```

#### `fn ceil(x: Float) -> Int`

- **Descripción:** Returns the smallest integer value greater than or equal to `x` as `Int`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "ceil" {
    assert(ceil(3.1) == 4, "ceil")
}
```

#### `fn round(x: Float) -> Int`

- **Descripción:** Rounds `Float` `x` to the nearest integer value as `Int`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "round" {
    assert(round(3.6) == 4, "round")
}
```

#### `fn float_is_nan(x: Float) -> Bool`

- **Descripción:** Returns `true` if `Float` `x` is NaN.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "float_is_nan" {
    assert(not float_is_nan(1.0), "not nan")
}
```

#### `fn float_is_finite(x: Float) -> Bool`

- **Descripción:** Returns `true` if `Float` `x` is neither infinite nor NaN.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "float_is_finite" {
    assert(float_is_finite(1.5), "finite")
}
```

#### `fn str_replace(s: String, from: String, to: String) -> String`

- **Descripción:** Replaces all non-overlapping occurrences of `from` with `to`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_replace" {
    assert(str_replace("a-b-c", "-", "_") == "a_b_c", "replace all")
}
```

#### `fn str_replace_first(s: String, from: String, to: String) -> String`

- **Descripción:** Replaces only the first occurrence of `from` with `to`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_replace_first" {
    assert(str_replace_first("a-b-c", "-", "_") == "a_b-c", "replace first")
}
```

#### `fn str_join(parts: List[String], sep: String) -> String`

- **Descripción:** Joins a `List[String]` with separator `sep`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_join" {
    assert(str_join(["a", "b", "c"], ",") == "a,b,c", "join")
}
```

#### `fn str_to_upper(s: String) -> String`

- **Descripción:** Converts `s` to Unicode uppercase.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_to_upper" {
    assert(str_to_upper("hola") == "HOLA", "upper")
}
```

#### `fn str_to_lower(s: String) -> String`

- **Descripción:** Converts `s` to Unicode lowercase.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_to_lower" {
    assert(str_to_lower("HOLA") == "hola", "lower")
}
```

#### `fn str_trim_start(s: String) -> String`

- **Descripción:** Trims leading whitespace from `s`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_trim_start" {
    assert(str_trim_start("  hi ") == "hi ", "trim start")
}
```

#### `fn str_trim_end(s: String) -> String`

- **Descripción:** Trims trailing whitespace from `s`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_trim_end" {
    assert(str_trim_end(" hi  ") == " hi", "trim end")
}
```

#### `fn str_ends_with(s: String, suffix: String) -> Bool`

- **Descripción:** Returns `true` if `s` ends with `suffix`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_ends_with" {
    assert(str_ends_with("pet.png", ".png"), "ends_with")
}
```

#### `fn str_last_index_of(s: String, needle: String) -> Int`

- **Descripción:** Returns the last Unicode character index of `needle` in `s`, or `-1`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_last_index_of" {
    assert(str_last_index_of("ababa", "ba") == 3, "last index")
}
```

#### `fn str_repeat(s: String, count: Int) -> String`

- **Descripción:** Repeats `s` `count` times (empty when `count <= 0`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_repeat" {
    assert(str_repeat("ab", 3) == "ababab", "repeat")
}
```

#### `fn str_pad_start(s: String, width: Int, pad: String) -> String`

- **Descripción:** Pads `s` on the left up to `width` characters using `pad`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_pad_start" {
    assert(str_pad_start("7", 3, "0") == "007", "pad start")
}
```

#### `fn str_pad_end(s: String, width: Int, pad: String) -> String`

- **Descripción:** Pads `s` on the right up to `width` characters using `pad`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_pad_end" {
    assert(str_pad_end("hi", 4, ".") == "hi..", "pad end")
}
```

#### `fn str_lines(s: String) -> List[String]`

- **Descripción:** Splits `s` into lines (`\n` / `\r\n`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_lines" {
    assert(str_lines("a\nb").length == 2, "two lines")
}
```

#### `fn str_chars(s: String) -> List[String]`

- **Descripción:** Splits `s` into single-character strings.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_chars" {
    assert(str_chars("abc").length == 3, "three chars")
}
```

#### `fn str_char_at(s: String, index: Int) -> Option[String]`

- **Descripción:** Returns the character at `index` as `Option[String]`, or `Option::None` if out of bounds.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_char_at" {
    let c = match str_char_at("abc", 1) { Option::Some(ch) => ch, Option::None => "" }
    assert(c == "b", "char at 1")
}
```

#### `fn char_code(ch: String) -> Int`

- **Descripción:** Returns the Unicode scalar value of the first character of `ch` (or `-1` if empty).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "char_code" {
    assert(char_code("A") == 65, "ASCII A")
}
```

#### `fn char_from_code(code: Int) -> String`

- **Descripción:** Converts a Unicode scalar value to a 1-character `String` (or empty string if invalid).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "char_from_code" {
    assert(char_from_code(65) == "A", "from 65")
}
```

#### `fn url_encode(raw: String) -> String`

- **Descripción:** Percent-encodes `raw` according to RFC 3986.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "url_encode" {
    assert(url_encode("a b") == "a%20b", "url_encode")
}
```

#### `fn url_decode(raw: String) -> Result[String, String]`

- **Descripción:** Percent-decodes an RFC 3986 `%XX` UTF-8 string into `Result[String, String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "url_decode" {
    let s = match url_decode("a%20b") { Result::Ok(v) => v, Result::Err(_) => "" }
    assert(s == "a b", "url_decode")
}
```

#### `fn regex_match(pattern: String, text: String) -> Result[Bool, String]`

- **Descripción:** Linear-time ReDoS-immune Thompson NFA regex match returning `Result[Bool, String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "regex_match" {
    let ok = match regex_match("^[a-z]+-[0-9]+$", "pet-42") { Result::Ok(b) => b, Result::Err(_) => false }
    assert(ok, "regex matched")
}
```

#### `fn regex_find(pattern: String, text: String) -> Result[Option[String], String]`

- **Descripción:** Finds the first match of `pattern` in `text` using a linear-time NFA, returning `Result[Option[String], String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "regex_find" {
    let r = regex_find("[0-9]+", "pet-42")
    let ok = match r { Result::Ok(Option::Some(m)) => m == "42", _ => false }
    assert(ok, "found 42")
}
```

#### `fn list_range(start: Int, end: Int) -> List[Int]`

- **Descripción:** Creates `List[Int]` containing `[start, start+1, ..., end-1]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "list_range" {
    let xs = list_range(0, 4)
    assert(xs.length == 4 and xs[3] == 3, "range 0..4")
}
```

#### `fn rand_system() -> RandCap`

- **Descripción:** Mints a `RandCap` backed by OS CSPRNG entropy.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "rand_system" {
    let r = rand_system()
    let id = uuid_v4(r)
    assert(str_is_uuid(id), "valid uuid")
}
```

#### `fn rand_seeded(seed: Int) -> RandCap`

- **Descripción:** Mints a deterministic `RandCap` seeded with `seed` for reproducible tests.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "rand_seeded" {
    let r = rand_seeded(42)
    let n = random_int(r, 1, 100)
    assert(n >= 1 and n < 100, "in range")
}
```

#### `fn random_int(rand: borrow RandCap, min: Int, max: Int) -> Int`

- **Descripción:** Returns a random integer in `[min, max)` using `RandCap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
test "random_int" {
    let r = rand_seeded(7)
    let n = random_int(r, 10, 20)
    assert(n >= 10 and n < 20, "bounded")
}
```

#### `fn random_hex(rand: borrow RandCap, num_bytes: Int) -> String`

- **Descripción:** Returns `num_bytes` random bytes encoded as lowercase hex using `RandCap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
test "random_hex" {
    let r = rand_seeded(9)
    assert(random_hex(r, 16).length == 32, "16 bytes = 32 hex chars")
}
```

#### `fn uuid_v4(rand: borrow RandCap) -> String`

- **Descripción:** Generates an RFC 4122 version-4 UUID string using `RandCap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
test "uuid_v4" {
    let r = rand_seeded(1)
    assert(str_is_uuid(uuid_v4(r)), "uuid v4")
}
```

#### `fn stdio_cap() -> StdioCap`

- **Descripción:** Mints a `StdioCap` authorizing bounded line reading from standard input.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_stdio() -> StdioCap {
    return stdio_cap()
}
```

#### `fn stdio_read_line_opt(stdio: borrow StdioCap) -> Option[String]`

- **Descripción:** Reads one line from `StdioCap`, returning `Option::None` on EOF.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn read_one(s: borrow StdioCap) -> Option[String] {
    return stdio_read_line_opt(s)
}
```

#### `fn hex_encode(raw: String) -> String`

- **Descripción:** Encodes UTF-8 bytes of `raw` as lowercase hexadecimal.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "hex_encode" {
    assert(hex_encode("hi") == "6869", "hex")
}
```

#### `fn hex_decode_try(hex: String) -> Result[String, DriverError]`

- **Descripción:** Decodes a hexadecimal string into UTF-8 `Result[String, String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "hex_decode_try" {
    let s = match hex_decode_try("6869") { Result::Ok(v) => v, Result::Err(_) => "" }
    assert(s == "hi", "decoded")
}
```

#### `fn base64_encode(raw: String) -> String`

- **Descripción:** Encodes `raw` bytes as RFC 4648 standard Base64.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "base64_encode" {
    assert(base64_encode("hi") == "aGk=", "b64")
}
```

#### `fn base64_decode_try(b64: String) -> Result[String, DriverError]`

- **Descripción:** Decodes RFC 4648 Base64 into UTF-8 `Result[String, String]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "base64_decode_try" {
    let s = match base64_decode_try("aGk=") { Result::Ok(v) => v, Result::Err(_) => "" }
    assert(s == "hi", "b64 dec")
}
```

#### `fn base64_decoded_len(b64: String) -> Int`

- **Descripción:** Returns the exact decoded byte length of a Base64 payload (`-1` if invalid).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "base64_decoded_len" {
    assert(base64_decoded_len("aGk=") == 2, "2 bytes")
}
```

#### `fn base64_sha256(b64: String) -> Result[String, DriverError]`

- **Descripción:** Computes the SHA-256 hex digest of the raw bytes decoded from `b64`, returning `Result[String, DriverError]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "base64_sha256" {
    let h = match base64_sha256("aGk=") { Result::Ok(v) => v, Result::Err(_) => "" }
    assert(h.length == 64, "sha256 hex")
}
```

#### `fn base64_image_mime(b64: String) -> Option[String]`

- **Descripción:** Sniffs magic bytes of a Base64 payload and returns `Option::Some(mime)` only for safe raster formats (`image/jpeg`, `image/png`, `image/webp`), returning `Option::None` for SVG/HTML/executables.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "base64_image_mime" {
    let is_none = match base64_image_mime("aGk=") { Option::Some(_) => false, Option::None => true }
    assert(is_none, "rejects non-image")
}
```

### 2D Contiguous Matrix & Perceus Zero-Copy (unique Matrix)

2D linear algebra over contiguous f64 buffers with in-place Perceus zero-copy mutation when Arc::strong_count == 1.

#### `fn matrix_zeros(filas: Int, columnas: Int) -> unique Matrix`

- **Descripción:** Reserva una matriz 2D contigua `f64` inicializada a `0.0` con propiedad exclusiva `unique Matrix`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mzeros() -> unique Matrix {
    return matrix_zeros(3, 3)
}
```

#### `fn matrix_fill(filas: Int, columnas: Int, valor: Float) -> unique Matrix`

- **Descripción:** Crea una `unique Matrix` de dimensiones `filas x columnas` rellena con `valor`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mfill() -> unique Matrix {
    return matrix_fill(2, 4, 1.5)
}
```

#### `fn matrix_identity(dimension_n: Int) -> unique Matrix`

- **Descripción:** Construye la matriz identidad cuadrada `n x n` (`1.0` en la diagonal principal).
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mid() -> unique Matrix {
    return matrix_identity(4)
}
```

#### `fn matrix_from_list(filas: Int, columnas: Int, valores_row_major: List[Float]) -> unique Matrix`

- **Descripción:** Construye una `unique Matrix` validando que `valores_row_major.length == filas * columnas`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mfrom() -> unique Matrix {
    return matrix_from_list(2, 2, [1.0, 2.0, 3.0, 4.0])
}
```

#### `fn matrix_to_list(matriz: borrow Matrix) -> List[Float]`

- **Descripción:** Exporta en orden *row-major* los elementos de `matriz` como `List[Float]` sin consumir la matriz.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mtolist(borrow m: Matrix) -> List[Float] {
    return matrix_to_list(m)
}
```

#### `fn matrix_rows(matriz: borrow Matrix) -> Int`

- **Descripción:** Devuelve el número de filas de `matriz`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mrows(borrow m: Matrix) -> Int {
    return matrix_rows(m)
}
```

#### `fn matrix_cols(matriz: borrow Matrix) -> Int`

- **Descripción:** Devuelve el número de columnas de `matriz`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mcols(borrow m: Matrix) -> Int {
    return matrix_cols(m)
}
```

#### `fn matrix_get(matriz: borrow Matrix, fila: Int, columna: Int) -> Float`

- **Descripción:** Lee el elemento `(fila, columna)` verificando límites de índice.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mget(borrow m: Matrix) -> Float {
    return matrix_get(m, 0, 0)
}
```

#### `fn matrix_set(matriz: unique Matrix, fila: Int, columna: Int, valor: Float) -> unique Matrix`

- **Descripción:** Actualiza `(fila, columna)` reutilizando el buffer *in-place* sin realojar memoria cuando Perceus garantiza unicidad.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mset(unique m: Matrix) -> unique Matrix {
    return matrix_set(m, 0, 0, 9.0)
}
```

#### `fn matrix_scale(matriz: unique Matrix, escalar: Float) -> unique Matrix`

- **Descripción:** Multiplica cada elemento por `escalar` mutando el buffer contiguo *in-place* (cero copias).
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mscale(unique m: Matrix) -> unique Matrix {
    return matrix_scale(m, 0.5)
}
```

#### `fn matrix_relu(matriz: unique Matrix) -> unique Matrix`

- **Descripción:** Aplica la función de activación `max(0.0, x)` *in-place* sobre toda la matriz.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mrelu(unique m: Matrix) -> unique Matrix {
    return matrix_relu(m)
}
```

#### `fn matrix_add(acumulador: unique Matrix, sumando: borrow Matrix) -> unique Matrix`

- **Descripción:** Suma elemento a elemento `acumulador + sumando` reutilizando el buffer de `acumulador`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_madd(unique a: Matrix, borrow b: Matrix) -> unique Matrix {
    return matrix_add(a, b)
}
```

#### `fn matrix_sub(minuendo: unique Matrix, sustraendo: borrow Matrix) -> unique Matrix`

- **Descripción:** Resta elemento a elemento `minuendo - sustraendo` *in-place* sobre `minuendo`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_msub(unique a: Matrix, borrow b: Matrix) -> unique Matrix {
    return matrix_sub(a, b)
}
```

#### `fn matrix_hadamard(matriz_a: unique Matrix, matriz_b: borrow Matrix) -> unique Matrix`

- **Descripción:** Calcula el producto elemento a elemento (Hadamard) reutilizando el buffer de `matriz_a`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mhad(unique a: Matrix, borrow b: Matrix) -> unique Matrix {
    return matrix_hadamard(a, b)
}
```

#### `fn matrix_matmul(izquierda: borrow Matrix, derecha: borrow Matrix) -> unique Matrix`

- **Descripción:** Multiplicación matricial densa con recorrido `i-k-j` amigable con la caché L1/L2 (`izquierda.cols == derecha.rows`).
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_matmul(borrow a: Matrix, borrow b: Matrix) -> unique Matrix {
    return matrix_matmul(a, b)
}
```

#### `fn matrix_transpose(matriz: borrow Matrix) -> unique Matrix`

- **Descripción:** Devuelve una nueva `unique Matrix` transpuesta (`cols x rows`).
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_mtrans(borrow m: Matrix) -> unique Matrix {
    return matrix_transpose(m)
}
```

#### `fn matrix_sum(matriz: borrow Matrix) -> Float`

- **Descripción:** Suma todos los elementos `f64` de `matriz`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_msum(borrow m: Matrix) -> Float {
    return matrix_sum(m)
}
```

#### `fn matrix_dot(matriz_a: borrow Matrix, matriz_b: borrow Matrix) -> Float`

- **Descripción:** Producto interno de Frobenius entre dos matrices de idéntica dimensión.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mdot(borrow a: Matrix, borrow b: Matrix) -> Float {
    return matrix_dot(a, b)
}
```

### Canonical JSON & Single-Pass JsonDoc Tree (RFC 8259)

Single-pass O(|raw|) parser into immutable JsonDoc with O(log K) / O(1) in-memory accessors (jdoc_*, zero re-parse) and canonical BTreeMap serialization.

#### `fn json_valid(json_raw: String) -> Bool`

- **Descripción:** Devuelve `true` si `json_raw` cumple estrictamente la gramática RFC 8259 sin lanzar error en caso negativo.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jvalid(s: String) -> Bool {
    return json_valid(s)
}
```

#### `fn json_canonicalize(json_raw: String) -> String`

- **Descripción:** Parsea y re-serializa `json_raw` sin espacios superfluos y con todas las claves ordenadas alfabéticamente (ideal antes de firmar con HMAC).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jcanon() -> String {
    return json_canonicalize("{\"b\":1,\"a\":2}")
}
```

#### `fn json_has_key(json_objeto: String, clave: String) -> Bool`

- **Descripción:** Devuelve `true` si el objeto JSON raíz contiene la propiedad `clave`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jhas(doc: String) -> Bool {
    return json_has_key(doc, "price")
}
```

#### `fn json_get_str(json_objeto: String, clave: String) -> String`

- **Descripción:** Extrae con validación de tipo el campo `String` asociado a `clave`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jstr(doc: String) -> String {
    return json_get_str(doc, "name")
}
```

#### `fn json_get_int(json_objeto: String, clave: String) -> Int`

- **Descripción:** Extrae como `Int` el campo numérico asociado a `clave`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jint(doc: String) -> Int {
    return json_get_int(doc, "id")
}
```

#### `fn json_get_float(json_objeto: String, clave: String) -> Float`

- **Descripción:** Extrae como `Float` el campo numérico asociado a `clave`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jfloat(doc: String) -> Float {
    return json_get_float(doc, "price")
}
```

#### `fn json_get_bool(json_objeto: String, clave: String) -> Bool`

- **Descripción:** Extrae el valor booleano `Bool` asociado a `clave`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jbool(doc: String) -> Bool {
    return json_get_bool(doc, "published")
}
```

#### `fn json_array_len(json_array: String) -> Int`

- **Descripción:** Devuelve el número de elementos de un array JSON (`"[...]"`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jarrlen(filas: String) -> Int {
    return json_array_len(filas)
}
```

#### `fn json_array_get(json_array: String, indice: Int) -> String`

- **Descripción:** Devuelve como JSON canónico el elemento en la posición `indice` (`0 <= indice < len`) de un array JSON.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jarrget(filas: String) -> String {
    return json_array_get(filas, 0)
}
```

#### `fn json_parse(json_raw: String) -> JsonParseResult`

- **Descripción:** Parsea `json_raw` en una única pasada `O(|raw|)` devolviendo `JsonParseResult::JsonOk(JsonDoc)` o `JsonInvalid(motivo)` sin volver a parsear en cada acceso.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_jparse(raw: String) -> String {
    return match json_parse(raw) {
        JsonParseResult::JsonOk(doc) => jdoc_str_or(doc, "name", "anon"),
        JsonParseResult::JsonInvalid(err) => "ERR:" + err,
    }
}
```

#### `fn jdoc_has(doc: borrow JsonDoc, clave: String) -> Bool`

- **Descripción:** Consulta en memoria `O(log K)` si el objeto `JsonDoc` contiene `clave` (cero re-parseo).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_has(borrow doc: JsonDoc) -> Bool {
    return jdoc_has(doc, "id")
}
```

#### `fn jdoc_has_all(doc: borrow JsonDoc, claves_requeridas: List[String]) -> Bool`

- **Descripción:** Verifica en una sola llamada sobre el árbol ya parseado que todas las `claves_requeridas` existan en `doc`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_all(borrow doc: JsonDoc) -> Bool {
    return jdoc_has_all(doc, ["name", "category", "price"])
}
```

#### `fn jdoc_str(doc: borrow JsonDoc, clave: String) -> String`

- **Descripción:** Extrae en `O(log K)` el campo `String` de `doc` sin re-parsear texto.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_str(borrow doc: JsonDoc) -> String {
    return jdoc_str(doc, "name")
}
```

#### `fn jdoc_str_or(doc: borrow JsonDoc, clave: String, defecto: String) -> String`

- **Descripción:** Extrae el campo `String` de `doc`, o devuelve `defecto` si la clave está ausente o es `null`; falla si existe con otro tipo.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_str_or(borrow doc: JsonDoc) -> String {
    return jdoc_str_or(doc, "status", "available")
}
```

#### `fn jdoc_int(doc: borrow JsonDoc, clave: String) -> Int`

- **Descripción:** Extrae en `O(log K)` el campo entero `Int` de `doc`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_int(borrow doc: JsonDoc) -> Int {
    return jdoc_int(doc, "id")
}
```

#### `fn jdoc_int_or(doc: borrow JsonDoc, clave: String, defecto: Int) -> Int`

- **Descripción:** Extrae el campo `Int` de `doc` o devuelve `defecto` si no está presente.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_int_or(borrow doc: JsonDoc) -> Int {
    return jdoc_int_or(doc, "limit", 50)
}
```

#### `fn jdoc_float(doc: borrow JsonDoc, clave: String) -> Float`

- **Descripción:** Extrae en `O(log K)` el campo numérico `Float` de `doc`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_float(borrow doc: JsonDoc) -> Float {
    return jdoc_float(doc, "price")
}
```

#### `fn jdoc_float_or(doc: borrow JsonDoc, clave: String, defecto: Float) -> Float`

- **Descripción:** Extrae el campo `Float` de `doc` o devuelve `defecto` si está ausente o es `null`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_float_or(borrow doc: JsonDoc) -> Float {
    return jdoc_float_or(doc, "discount", 0.0)
}
```

#### `fn jdoc_bool(doc: borrow JsonDoc, clave: String) -> Bool`

- **Descripción:** Extrae en `O(log K)` el campo booleano `Bool` de `doc`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_bool(borrow doc: JsonDoc) -> Bool {
    return jdoc_bool(doc, "published")
}
```

#### `fn jdoc_bool_or(doc: borrow JsonDoc, clave: String, defecto: Bool) -> Bool`

- **Descripción:** Extrae el campo `Bool` de `doc` o devuelve `defecto` si está ausente o es `null`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_bool_or(borrow doc: JsonDoc) -> Bool {
    return jdoc_bool_or(doc, "published", false)
}
```

#### `fn jdoc_len(doc: borrow JsonDoc) -> Int`

- **Descripción:** Devuelve en tiempo constante `O(1)` la longitud de un `JsonDoc` de tipo Array u Object.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_len(borrow doc: JsonDoc) -> Int {
    return jdoc_len(doc)
}
```

#### `fn jdoc_get(doc: borrow JsonDoc, clave: String) -> JsonDoc`

- **Descripción:** Obtiene en `O(log K)` el subdocumento `JsonDoc` anidado (objeto o array) asociado a `clave` sin re-parsear.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_get(borrow doc: JsonDoc) -> JsonDoc {
    return jdoc_get(doc, "meta")
}
```

#### `fn jdoc_at(doc_array: borrow JsonDoc, indice: Int) -> JsonDoc`

- **Descripción:** Obtiene en `O(1)` el subdocumento `JsonDoc` en la posición `indice` de un array sin serializar ni re-parsear.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_at(borrow filas: JsonDoc) -> JsonDoc {
    return jdoc_at(filas, 0)
}
```

#### `fn jdoc_to_json(doc: borrow JsonDoc) -> String`

- **Descripción:** Serializa un `JsonDoc` en memoria a texto JSON RFC 8259 canónico.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_jdoc_str_out(borrow doc: JsonDoc) -> String {
    return jdoc_to_json(doc)
}
```

### Declarative Validation & 8-Language i18n Errors

Zero-reflection accumulating DTO validators (Hibernate Validator equivalent) with automatic 8-language i18n HTTP 400 JSON formatting and OpenAPI 3.1 schema constraints.

#### `fn str_is_email(text: String) -> Bool`

- **Descripción:** Returns `true` if `text` is a syntactically valid email address (zero-reflection validator).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "email validator" {
    assert(str_is_email("ada@nokyma.dev"), "valid email")
}
```

#### `fn str_is_uuid(text: String) -> Bool`

- **Descripción:** Returns `true` if `text` is a canonical 36-character hyphenated UUID.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "uuid validator" {
    assert(str_is_uuid("550e8400-e29b-41d4-a716-446655440000"), "valid uuid")
}
```

#### `fn str_is_alnum(text: String) -> Bool`

- **Descripción:** Returns `true` if `text` is non-empty and contains only ASCII alphanumeric characters, `_`, or `-`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "alnum validator" {
    assert(str_is_alnum("pet_01"), "valid alnum")
}
```

#### `fn val_new() -> List[String]`

- **Descripción:** Creates an empty accumulating validation error collector for non-failing DTO validation.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "val new" {
    assert(val_is_ok(val_new()), "starts valid")
}
```

#### `fn val_check(acc: List[String], field: String, ok: Bool, code: String) -> List[String]`

- **Descripción:** Appends a structured `(field, code)` error when `ok` is `false`; pipeline-friendly for collecting all DTO errors at once.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "val check" {
    let v = val_new() |> val_check("email", false, "INVALID_EMAIL")
    assert(not val_is_ok(v), "has error")
}
```

#### `fn val_is_ok(acc: List[String]) -> Bool`

- **Descripción:** Returns `true` if no validation errors have been accumulated.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "val is ok" {
    let v = val_new() |> val_check("price", 10 > 0, "MIN_VALUE")
    assert(val_is_ok(v), "valid")
}
```

#### `fn val_errors_json_i18n(acc: List[String], lang: String) -> String`

- **Descripción:** Renders all accumulated validation errors as canonical HTTP 400 JSON localized in `lang` (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "val i18n json" {
    let v = val_new() |> val_check("email", false, "INVALID_EMAIL")
    let body = val_errors_json_i18n(v, "es")
    assert(str_contains(body, "correo"), "spanish message")
}
```

#### `fn str_is_digits(s: String) -> Bool`

- **Descripción:** Returns `true` if `s` is non-empty and consists solely of ASCII digits.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "str_is_digits" {
    assert(str_is_digits("12345"), "digits")
}
```

### PostgreSQL v3.0 & Linear Outbox (PgCap / unique PgTx)

Native PostgreSQL v3.0 wire-protocol driver with SCRAM-SHA-256, parameterized anti-SQLi queries ($1..$n), and automatic ROLLBACK when Perceus drops unique PgTx without pg_commit.

#### `fn pg_connect(net_cap: borrow NetCap, endpoint: String, usuario: String, password: String, base_datos: String) -> PgCap`

- **Descripción:** Autentica contra PostgreSQL v3.0 (Cleartext o SCRAM-SHA-256) tras verificar `net_cap` y devuelve `PgCap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_conn(net: NetCap, pass: String) -> PgCap {
    return pg_connect(net, "127.0.0.1:5432", "nokyma", pass, "petshop")
}
```

#### `fn pg_exec(pg_cap: borrow PgCap, sql_parametrizado: String, parametros: List[String]) -> Int`

- **Descripción:** Ejecuta DDL/DML con parámetros separados (`$1..$n` anti-inyección SQL) y devuelve el número de filas afectadas.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_exec(pg: PgCap) -> Int {
    return pg_exec(pg, "UPDATE outbox_events SET published = TRUE WHERE id = CAST($1 AS INTEGER)", ["1"])
}
```

#### `fn pg_query_json(pg_cap: borrow PgCap, sql_select: String, parametros: List[String]) -> String`

- **Descripción:** Ejecuta un `SELECT` parametrizado decodificando tipos nativos de PostgreSQL en un array JSON canónico `"[{...}]"`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_query(pg: PgCap) -> String {
    return pg_query_json(pg, "SELECT id, name FROM pets WHERE status = $1", ["available"])
}
```

#### `fn pg_begin(pg_cap: borrow PgCap) -> unique PgTx`

- **Descripción:** Abre una transacción SQL real (`BEGIN`) devolviendo `unique PgTx`; cualquier salida sin `pg_commit` dispara `ROLLBACK` automático en `PERCEUS_DROP`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_pg_begin(pg: PgCap) -> PgCommitResult {
    let tx = pg_begin(pg)
    return pg_commit(tx)
}
```

#### `fn pg_tx_exec(tx: unique PgTx, sql_parametrizado: String, parametros: List[String]) -> unique PgTx`

- **Descripción:** Ejecuta una sentencia parametrizada dentro de la transacción lineal `unique PgTx` y devuelve el handle `unique PgTx`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_pg_tx_exec(pg: PgCap) -> PgCommitResult {
    let tx = pg_begin(pg)
    let tx = pg_tx_exec(tx, "DELETE FROM pets WHERE id = $1", ["pet-1"])
    return pg_commit(tx)
}
```

#### `fn pg_tx_query_json(tx: borrow PgTx, sql_select: String, parametros: List[String]) -> String`

- **Descripción:** Ejecuta un `SELECT` en préstamo (`borrow PgTx`) viendo los cambios propios no confirmados de la transacción activa.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_tx_q(borrow tx: PgTx) -> String {
    return pg_tx_query_json(tx, "SELECT id FROM pets WHERE id = $1", ["pet-1"])
}
```

#### `fn pg_commit(tx: unique PgTx) -> PgCommitResult`

- **Descripción:** Envía `COMMIT` a PostgreSQL, consume definitivamente `unique PgTx` (impidiendo doble commit en compilación) y devuelve `PgCommitResult::Ok(true)` o `PgCommitResult::Err(motivo)`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_pg_commit(unique tx: PgTx) -> PgCommitResult {
    return pg_commit(tx)
}
```

#### `fn pg_rollback(tx: unique PgTx) -> Bool`

- **Descripción:** Envía `ROLLBACK` explícito a PostgreSQL y consume `unique PgTx`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_pg_rb(unique tx: PgTx) -> Bool {
    return pg_rollback(tx)
}
```

#### `fn pg_query_doc(pg_cap: borrow PgCap, sql_select: String, parametros: List[String]) -> JsonDoc`

- **Descripción:** Ejecuta un `SELECT` parametrizado devolviendo las filas directamente como `JsonDoc` en memoria (cero serialización/parseo intermedio).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_qdoc(pg: PgCap) -> Int {
    let filas = pg_query_doc(pg, "SELECT id FROM pets WHERE status = $1", ["available"])
    return jdoc_len(filas)
}
```

#### `fn pg_tx_query_doc(tx: borrow PgTx, sql_select: String, parametros: List[String]) -> JsonDoc`

- **Descripción:** Ejecuta un `SELECT` parametrizado dentro de `borrow PgTx` devolviendo `JsonDoc` directo en memoria sin pasar por texto JSON.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_tx_qdoc(borrow tx: PgTx) -> Int {
    let filas = pg_tx_query_doc(tx, "SELECT id FROM pets WHERE id = $1", ["pet-1"])
    return jdoc_len(filas)
}
```

#### `fn pg_pool_stats(pg: PgCap) -> Map`

- **Descripción:** Returns a `Map` with live PostgreSQL pool metrics (`idle`, `max_conns`, `total_checkouts`) for `/readyz` probes.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn check_pool(pg: PgCap) -> Int {
    let st = pg_pool_stats(pg)
    return map_get(st, "max_conns", 0)
}
```

#### `fn pg_connect_try(net_cap: borrow NetCap, endpoint: String, user: String, password: String, database: String) -> Result[PgCap, DriverError]`

- **Descripción:** Connects and authenticates against PostgreSQL v3.0 under `net_cap`, returning `Result[PgCap, DriverError]` instead of panicking.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_connect_try(net: borrow NetCap) -> Result[PgCap, DriverError] {
    return pg_connect_try(net, "127.0.0.1:5432", "app", "secret", "pets")
}
```

#### `fn pg_exec_try(pg_cap: borrow PgCap, sql: String, params: List[String]) -> Result[Int, DriverError]`

- **Descripción:** Executes parameterized DDL/DML (`$1..$n`) on `pg_cap`, returning `Result[Int, DriverError]` with the affected row count.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_exec_try(pg: borrow PgCap) -> Result[Int, DriverError] {
    return pg_exec_try(pg, "DELETE FROM pets WHERE id = $1", ["1"])
}
```

#### `fn pg_query_json_try(pg_cap: borrow PgCap, sql: String, params: List[String]) -> Result[String, DriverError]`

- **Descripción:** Runs a parameterized `SELECT` query on `pg_cap`, returning rows as canonical JSON in `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_query_json_try(pg: borrow PgCap) -> Result[String, DriverError] {
    return pg_query_json_try(pg, "SELECT id FROM pets WHERE id = $1", ["1"])
}
```

#### `fn pg_query_doc_try(pg_cap: borrow PgCap, sql: String, params: List[String]) -> Result[JsonDoc, DriverError]`

- **Descripción:** Runs a parameterized `SELECT` query on `pg_cap`, returning rows directly as `Result[JsonDoc, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_pg_query_doc_try(pg: borrow PgCap) -> Result[JsonDoc, DriverError] {
    return pg_query_doc_try(pg, "SELECT id FROM pets WHERE id = $1", ["1"])
}
```

#### `fn pg_begin_try(pg_cap: borrow PgCap) -> Result[unique PgTx, DriverError]`

- **Descripción:** Opens a PostgreSQL transaction returning `Result[unique PgTx, DriverError]`; early exit before `pg_commit_try` triggers automatic rollback on drop.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_pg_begin_try(pg: borrow PgCap) -> Result[Bool, DriverError] {
    let tx = pg_begin_try(pg)?
    return pg_rollback_try(tx)
}
```

#### `fn pg_tx_exec_try(tx: borrow mut PgTx, sql: String, params: List[String]) -> Result[Int, DriverError]`

- **Descripción:** Executes parameterized SQL inside `tx: borrow mut PgTx`, returning `Result[Int, DriverError]` so `?` cleanly drops and rolls back the transaction.
- **Memoria / Perceus:** Mutable borrowed (`borrow mut` — exclusive call-scoped loan)

```nokyma
fn demo_pg_tx_exec_try(tx: borrow mut PgTx) -> Result[Int, DriverError] {
    return pg_tx_exec_try(tx, "UPDATE pets SET name = $1 WHERE id = $2", ["Milo", "1"])
}
```

#### `fn pg_tx_query_json_try(tx: borrow mut PgTx, sql: String, params: List[String]) -> Result[String, DriverError]`

- **Descripción:** Runs a parameterized `SELECT` inside `tx: borrow mut PgTx`, returning rows as canonical JSON in `Result[String, DriverError]`.
- **Memoria / Perceus:** Mutable borrowed (`borrow mut` — exclusive call-scoped loan)

```nokyma
fn demo_pg_tx_query_json_try(tx: borrow mut PgTx) -> Result[String, DriverError] {
    return pg_tx_query_json_try(tx, "SELECT id FROM pets WHERE id = $1", ["1"])
}
```

#### `fn pg_tx_query_doc_try(tx: borrow mut PgTx, sql: String, params: List[String]) -> Result[JsonDoc, DriverError]`

- **Descripción:** Runs a parameterized `SELECT` inside `tx: borrow mut PgTx`, returning rows directly as `Result[JsonDoc, DriverError]`.
- **Memoria / Perceus:** Mutable borrowed (`borrow mut` — exclusive call-scoped loan)

```nokyma
fn demo_pg_tx_query_doc_try(tx: borrow mut PgTx) -> Result[JsonDoc, DriverError] {
    return pg_tx_query_doc_try(tx, "SELECT id FROM pets WHERE id = $1", ["1"])
}
```

#### `fn pg_commit_try(tx: unique PgTx) -> Result[Bool, DriverError]`

- **Descripción:** Consumes `unique PgTx` and sends `COMMIT`, classifying uncertain mid-commit disconnects as `ErrorKind::AmbiguousWrite`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_pg_commit_try(tx: unique PgTx) -> Result[Bool, DriverError] {
    return pg_commit_try(tx)
}
```

#### `fn pg_rollback_try(tx: unique PgTx) -> Result[Bool, DriverError]`

- **Descripción:** Consumes `unique PgTx` and sends an explicit `ROLLBACK`, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_pg_rollback_try(tx: unique PgTx) -> Result[Bool, DriverError] {
    return pg_rollback_try(tx)
}
```

### MongoDB 7 CQRS Read Model (MongoCap / OP_MSG + BSON)

Native BSON + OP_MSG (opCode 2013) driver confined by NetCap for idempotent CQRS read projections (_id upsert).

#### `fn mongo_connect(net_cap: borrow NetCap, endpoint: String, base_datos: String) -> MongoCap`

- **Descripción:** Verifica `net_cap`, ejecuta `ping` sobre protocolo binario MongoDB `OP_MSG` (2013) y devuelve `MongoCap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_conn(net: NetCap) -> MongoCap {
    return mongo_connect(net, "127.0.0.1:27017", "petshop_cqrs")
}
```

#### `fn mongo_upsert_doc(mongo_cap: borrow MongoCap, coleccion: String, id_documento: String, documento_json: String) -> Bool`

- **Descripción:** Realiza un `upsert` idempotente (`_id = id_documento`) codificando `documento_json` a BSON binario (ideal para proyectar eventos Outbox).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_up(m: MongoCap, payload: String) -> Bool {
    return mongo_upsert_doc(m, "pets_view", "pet-1", payload)
}
```

#### `fn mongo_find_one(mongo_cap: borrow MongoCap, coleccion: String, id_documento: String) -> String`

- **Descripción:** Recupera por `_id` un documento de `coleccion` decodificado como JSON canónico (o `""` si no existe).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_one(m: MongoCap) -> String {
    return mongo_find_one(m, "pets_view", "pet-1")
}
```

#### `fn mongo_find_all(mongo_cap: borrow MongoCap, coleccion: String, filtro_json: String) -> String`

- **Descripción:** Consulta todos los documentos que cumplan `filtro_json` (`"{}"` para catálogo completo) devolviendo un array JSON canónico.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_all(m: MongoCap) -> String {
    return mongo_find_all(m, "pets_view", "{}")
}
```

#### `fn mongo_delete_one(mongo_cap: borrow MongoCap, coleccion: String, id_documento: String) -> Bool`

- **Descripción:** Elimina por `_id` un documento de la proyección CQRS en `coleccion`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_del(m: MongoCap) -> Bool {
    return mongo_delete_one(m, "pets_view", "pet-1")
}
```

#### `fn mongo_connect_try(net_cap: borrow NetCap, endpoint: String, database: String) -> Result[MongoCap, DriverError]`

- **Descripción:** Verifies `net_cap`, pings MongoDB over `OP_MSG` (2013), and returns `Result[MongoCap, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_connect_try(net: borrow NetCap) -> Result[MongoCap, DriverError] {
    return mongo_connect_try(net, "127.0.0.1:27017", "pets")
}
```

#### `fn mongo_upsert_doc_try(mongo_cap: borrow MongoCap, collection: String, doc_id: String, doc_json: String) -> Result[Bool, DriverError]`

- **Descripción:** Performs an idempotent upsert (`_id = doc_id`) encoding `doc_json` to BSON, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_upsert_doc_try(mc: borrow MongoCap) -> Result[Bool, DriverError] {
    return mongo_upsert_doc_try(mc, "pets", "p1", "{\"name\":\"Milo\"}")
}
```

#### `fn mongo_find_one_try(mongo_cap: borrow MongoCap, collection: String, doc_id: String) -> Result[Option[String], DriverError]`

- **Descripción:** Fetches a document by `_id`, distinguishing absence (`Result::Ok(Option::None)`) from transport/driver errors (`Result::Err`).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_find_one_try(mc: borrow MongoCap) -> Result[Option[String], DriverError] {
    return mongo_find_one_try(mc, "pets", "p1")
}
```

#### `fn mongo_find_all_try(mongo_cap: borrow MongoCap, collection: String, filter_json: String) -> Result[String, DriverError]`

- **Descripción:** Queries all matching documents from `collection` as canonical JSON, returning `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_find_all_try(mc: borrow MongoCap) -> Result[String, DriverError] {
    return mongo_find_all_try(mc, "pets", "{}")
}
```

#### `fn mongo_delete_one_try(mongo_cap: borrow MongoCap, collection: String, doc_id: String) -> Result[Bool, DriverError]`

- **Descripción:** Deletes a single document by `_id` from `collection`, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_mongo_delete_one_try(mc: borrow MongoCap) -> Result[Bool, DriverError] {
    return mongo_delete_one_try(mc, "pets", "p1")
}
```

### Transactional In-Memory KV Store (KvStore / unique KvTx)

In-memory ACID transactions with automatic rollback on PERCEUS_DROP and verified FsCap snapshots.

#### `fn kv_open() -> KvStore`

- **Descripción:** Abre un almacén clave-valor transaccional aislado en memoria (`KvStore`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_kvopen() -> KvStore {
    return kv_open()
}
```

#### `fn kv_get(store: borrow KvStore, clave: String) -> String`

- **Descripción:** Lee el valor confirmado de `clave` (o `""` si no existe); no expone escrituras de transacciones aún sin `commit`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kvget(s: KvStore) -> String {
    return kv_get(s, "usuario:1")
}
```

#### `fn kv_has(store: borrow KvStore, clave: String) -> Bool`

- **Descripción:** Indica si `clave` existe en el estado confirmado de `store`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kvhas(s: KvStore) -> Bool {
    return kv_has(s, "usuario:1")
}
```

#### `fn kv_len(store: borrow KvStore) -> Int`

- **Descripción:** Devuelve el total de claves confirmadas en `store`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kvlen(s: KvStore) -> Int {
    return kv_len(s)
}
```

#### `fn kv_commit_count(store: borrow KvStore) -> Int`

- **Descripción:** Contador de auditoría de transacciones confirmadas exitosamente sobre `store`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kvcommits(s: KvStore) -> Int {
    return kv_commit_count(s)
}
```

#### `fn kv_rollback_count(store: borrow KvStore) -> Int`

- **Descripción:** Contador de auditoría de transacciones revertidas (explícitas o por `PERCEUS_DROP` automático en retornos tempranos).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kvrollbacks(s: KvStore) -> Int {
    return kv_rollback_count(s)
}
```

#### `fn kv_begin(store: borrow KvStore) -> unique KvTx`

- **Descripción:** Inicia una transacción lineal `unique KvTx`; si sale de ámbito sin `kv_commit`, Perceus la revierte automáticamente.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_kvbegin(s: KvStore) -> Bool {
    let tx = kv_begin(s)
    return kv_commit(tx)
}
```

#### `fn kv_tx_put(tx: unique KvTx, clave: String, valor: String) -> unique KvTx`

- **Descripción:** Registra una escritura aislada en `unique KvTx` y devuelve la transacción lineal actualizada.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_kvput(s: KvStore) -> Bool {
    let tx = kv_begin(s)
    let tx = kv_tx_put(tx, "k", "v")
    return kv_commit(tx)
}
```

#### `fn kv_tx_delete(tx: unique KvTx, clave: String) -> unique KvTx`

- **Descripción:** Registra el borrado de `clave` dentro de `unique KvTx`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_kvdel(s: KvStore) -> Bool {
    let tx = kv_begin(s)
    let tx = kv_tx_delete(tx, "k")
    return kv_commit(tx)
}
```

#### `fn kv_commit(tx: unique KvTx) -> Bool`

- **Descripción:** Consume definitivamente `unique KvTx` aplicando de forma atómica todos sus cambios en `KvStore`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_kvcommit(unique tx: KvTx) -> Bool {
    return kv_commit(tx)
}
```

#### `fn kv_rollback(tx: unique KvTx) -> Bool`

- **Descripción:** Consume `unique KvTx` descartando explícitamente todos sus cambios en borrador.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_kvrb(unique tx: KvTx) -> Bool {
    return kv_rollback(tx)
}
```

#### `fn kv_save_snapshot(store: borrow KvStore, fs_cap: borrow FsCap, ruta_relativa: String) -> Bool`

- **Descripción:** Persiste de forma atómica el estado confirmado de `store` como JSON canónico dentro de `fs_cap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kvsave(s: KvStore, fs: FsCap) -> Bool {
    return kv_save_snapshot(s, fs, "estado.json")
}
```

#### `fn kv_load_snapshot(fs_cap: borrow FsCap, ruta_relativa: String) -> KvStore`

- **Descripción:** Restaura un `KvStore` desde una instantánea JSON almacenada en `fs_cap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kvload(fs: FsCap) -> KvStore {
    return kv_load_snapshot(fs, "estado.json")
}
```

#### `fn kv_begin_try(store: borrow KvStore) -> Result[unique KvTx, DriverError]`

- **Descripción:** Begins a linear transactional session on `store`, returning `Result[unique KvTx, DriverError]`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_kv_begin_try(store: borrow KvStore) -> Result[Bool, DriverError] {
    let tx = kv_begin_try(store)?
    return kv_rollback_try(tx)
}
```

#### `fn kv_commit_try(tx: unique KvTx) -> Result[Bool, DriverError]`

- **Descripción:** Consumes `unique KvTx` and commits buffered writes, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_kv_commit_try(tx: unique KvTx) -> Result[Bool, DriverError] {
    return kv_commit_try(tx)
}
```

#### `fn kv_rollback_try(tx: unique KvTx) -> Result[Bool, DriverError]`

- **Descripción:** Consumes `unique KvTx` and discards buffered writes, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_kv_rollback_try(tx: unique KvTx) -> Result[Bool, DriverError] {
    return kv_rollback_try(tx)
}
```

#### `fn kv_save_snapshot_try(store: borrow KvStore, fs_cap: borrow FsCap, rel_path: String) -> Result[Bool, DriverError]`

- **Descripción:** Atomically persists a canonical JSON snapshot of `store` inside `fs_cap`, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kv_save_snapshot_try(store: borrow KvStore, fs: borrow FsCap) -> Result[Bool, DriverError] {
    return kv_save_snapshot_try(store, fs, "kv_snapshot.json")
}
```

#### `fn kv_load_snapshot_try(fs_cap: borrow FsCap, rel_path: String) -> Result[KvStore, DriverError]`

- **Descripción:** Loads a `KvStore` snapshot from `fs_cap`, returning `Result[KvStore, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_kv_load_snapshot_try(fs: borrow FsCap) -> Result[KvStore, DriverError] {
    return kv_load_snapshot_try(fs, "kv_snapshot.json")
}
```

### Atomic Sandboxed Filesystem (FsCap)

Atomic read/write (tmp + rename) resistant to path traversal (..) and symlink escapes.

#### `fn fs_write_text(fs_cap: borrow FsCap, ruta_relativa: String, contenido: String) -> Bool`

- **Descripción:** Escribe `contenido` de forma atómica (`.tmp` + `rename`) dentro del sandbox `fs_cap`; rechaza capacidades de solo lectura.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fswrite(fs: FsCap) -> Bool {
    return fs_write_text(fs, "notas.txt", "hola")
}
```

#### `fn fs_append_text(fs_cap: borrow FsCap, ruta_relativa: String, fragmento: String) -> Bool`

- **Descripción:** Añade `fragmento` al final de un fichero confinado dentro de `fs_cap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fsappend(fs: FsCap) -> Bool {
    return fs_append_text(fs, "audit.log", "evento\n")
}
```

#### `fn fs_read_text(fs_cap: borrow FsCap, ruta_relativa: String) -> String`

- **Descripción:** Lee el contenido UTF-8 de `ruta_relativa` dentro de `fs_cap` respetando cuotas de memoria `VmLimits`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fsread(fs: FsCap) -> String {
    return fs_read_text(fs, "notas.txt")
}
```

#### `fn fs_exists(fs_cap: borrow FsCap, ruta_relativa: String) -> Bool`

- **Descripción:** Devuelve `true` si el archivo o carpeta `ruta_relativa` existe dentro del sandbox `fs_cap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fsexists(fs: FsCap) -> Bool {
    return fs_exists(fs, "notas.txt")
}
```

#### `fn fs_delete(fs_cap: borrow FsCap, ruta_relativa: String) -> Bool`

- **Descripción:** Elimina un fichero dentro de `fs_cap` (bloqueado si `fs_cap` es `readonly`).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fsdel(fs: FsCap) -> Bool {
    return fs_delete(fs, "temporal.txt")
}
```

#### `fn fs_list_dir(fs_cap: borrow FsCap, subruta_relativa: String) -> List[String]`

- **Descripción:** Lista en orden lexicográfico determinista los nombres de entrada dentro de `subruta_relativa` (`"."` para la raíz del sandbox).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fslist(fs: FsCap) -> List[String] {
    return fs_list_dir(fs, ".")
}
```

#### `fn fs_write_text_try(fs_cap: borrow FsCap, rel_path: String, content: String) -> Result[Bool, DriverError]`

- **Descripción:** Atomically writes UTF-8 `content` inside the `fs_cap` sandbox, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fs_write_text_try(fs: borrow FsCap) -> Result[Bool, DriverError] {
    return fs_write_text_try(fs, "hello.txt", "nokyma")
}
```

#### `fn fs_append_text_try(fs_cap: borrow FsCap, rel_path: String, content: String) -> Result[Bool, DriverError]`

- **Descripción:** Appends UTF-8 `content` to `rel_path` inside the `fs_cap` sandbox, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fs_append_text_try(fs: borrow FsCap) -> Result[Bool, DriverError] {
    return fs_append_text_try(fs, "log.txt", "entry\n")
}
```

#### `fn fs_read_text_try(fs_cap: borrow FsCap, rel_path: String) -> Result[String, DriverError]`

- **Descripción:** Reads a UTF-8 file from the `fs_cap` sandbox, returning `Result[String, DriverError]` with `NotFound` or `PermissionDenied` on failure.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fs_read_text_try(fs: borrow FsCap) -> Result[String, DriverError] {
    return fs_read_text_try(fs, "hello.txt")
}
```

#### `fn fs_exists_try(fs_cap: borrow FsCap, rel_path: String) -> Result[Bool, DriverError]`

- **Descripción:** Checks whether `rel_path` exists inside the `fs_cap` sandbox, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fs_exists_try(fs: borrow FsCap) -> Result[Bool, DriverError] {
    return fs_exists_try(fs, "hello.txt")
}
```

#### `fn fs_delete_try(fs_cap: borrow FsCap, rel_path: String) -> Result[Bool, DriverError]`

- **Descripción:** Deletes `rel_path` inside the `fs_cap` sandbox, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fs_delete_try(fs: borrow FsCap) -> Result[Bool, DriverError] {
    return fs_delete_try(fs, "hello.txt")
}
```

#### `fn fs_list_dir_try(fs_cap: borrow FsCap, rel_path: String) -> Result[List[String], DriverError]`

- **Descripción:** Lists entries in `rel_path` inside the `fs_cap` sandbox, returning `Result[List[String], DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fs_list_dir_try(fs: borrow FsCap) -> Result[List[String], DriverError] {
    return fs_list_dir_try(fs, ".")
}
```

#### `fn fs_write_base64_try(fs: borrow FsCap, path: String, b64: String) -> Result[Int, DriverError]`

- **Descripción:** Atomically decodes Base64 and writes raw binary bytes inside `FsCap`, returning `Result[Int, DriverError]` (bytes written).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn save_bin(fs: borrow FsCap, b64: String) -> Result[Int, DriverError] {
    return fs_write_base64_try(fs, "img.png", b64)
}
```

#### `fn fs_read_base64_try(fs: borrow FsCap, path: String) -> Result[String, DriverError]`

- **Descripción:** Reads raw binary bytes inside `FsCap` and returns them Base64-encoded as `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn load_bin(fs: borrow FsCap) -> Result[String, DriverError] {
    return fs_read_base64_try(fs, "img.png")
}
```

### HTTP/1.1 REST Server & Client (NetCap / unique HttpReply)

Real TCP sockets confined by NetCap. unique HttpReply guarantees automatic HTTP 500 on Drop if a handler returns early without replying.

#### `fn http_json(reply: unique HttpReply, status: Int, payload: Struct | List[Struct]) -> Unit`

- **Descripción:** Consume el token lineal `unique HttpReply` enviando un `struct` o `List[Struct]` serializado a JSON canónico sin escapes manuales y registra su esquema en OpenAPI 3.1.
- **Memoria / Perceus:** Linear + Polymorphic (consumes unique HttpReply, serializes struct to canonical JSON & OpenAPI 3.1 schema)

```nokyma
struct RespOk { ok: Bool }
fn demo_http_json(unique reply: HttpReply) {
    reply |> http_json(200, RespOk { ok: true })
}
```

#### `fn http_listen(net_cap: borrow NetCap, direccion_bind: String) -> HttpListener`

- **Descripción:** Abre un socket TCP servidor HTTP/1.1 en `direccion_bind` (ej. `"127.0.0.1:0"` o `"0.0.0.0:8080"`) previa validación de `net_cap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_listen(net: NetCap) -> HttpListener {
    return http_listen(net, "127.0.0.1:0")
}
```

#### `fn http_listener_addr(listener: borrow HttpListener) -> String`

- **Descripción:** Devuelve el `host:puerto` real asignado por el sistema operativo a `listener`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_addr(srv: HttpListener) -> String {
    return http_listener_addr(srv)
}
```

#### `fn http_accept_once(listener: borrow HttpListener) -> HttpInbound`

- **Descripción:** Acepta una petición HTTP/1.1 devolviendo `HttpInbound::HttpReq(metodo, ruta, token_nokyma, cuerpo, unique HttpReply)`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
struct Pong { ok: Bool }
fn demo_accept(srv: HttpListener) {
    match http_accept_once(srv) {
        HttpInbound::HttpReq(_m, _r, _t, _b, reply) => {
            reply |> http_json(200, Pong { ok: true })
        }
    }
}
```

#### `fn http_accept_req(srv: borrow HttpListener) -> HttpInboundReq`

- **Descripción:** Accepts an incoming HTTP/1.1 request returning `HttpInboundReq::HttpReqFull(method, path, token, accept_language, body, unique HttpReply)`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_accept_req(borrow srv: HttpListener) -> Bool {
    match http_accept_req(srv) {
        HttpInboundReq::HttpReqFull(_m, _p, _t, _al, _b, reply) => {
            let _ = http_respond(reply, 200, "{}")
            return true
        }
    }
}
```

#### `fn http_respond(reply: unique HttpReply, status: Int, cuerpo_json_raw: String) -> Bool`

- **Descripción:** Consume `unique HttpReply` enviando un cuerpo JSON ya serializado (ej. proyecciones leídas directamente de MongoDB CQRS).
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_respond(unique reply: HttpReply, doc: String) -> Bool {
    return http_respond(reply, 200, doc)
}
```

#### `fn http_get(net_cap: borrow NetCap, url: String) -> HttpResult`

- **Descripción:** Ejecuta una petición cliente `GET` hacia `url` verificando `net_cap` contra SSRF y devolviendo `HttpResult`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_get(net: NetCap) -> HttpResult {
    return http_get(net, "http://127.0.0.1:8080/health")
}
```

#### `fn http_post_json(net_cap: borrow NetCap, url: String, cuerpo_json: String, token_nokyma: String) -> HttpResult`

- **Descripción:** Ejecuta `POST` con `Content-Type: application/json` y cabecera `X-Nokyma-Token`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_post(net: NetCap, body: String, tok: String) -> HttpResult {
    return http_post_json(net, "http://127.0.0.1:8080/pets", body, tok)
}
```

#### `fn http_put_json(net_cap: borrow NetCap, url: String, cuerpo_json: String, token_nokyma: String) -> HttpResult`

- **Descripción:** Ejecuta `PUT` con payload JSON y cabecera de autenticación `X-Nokyma-Token`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_put(net: NetCap, body: String, tok: String) -> HttpResult {
    return http_put_json(net, "http://127.0.0.1:8080/pets/pet-1", body, tok)
}
```

#### `fn http_delete(net_cap: borrow NetCap, url: String, token_nokyma: String) -> HttpResult`

- **Descripción:** Ejecuta `DELETE` sobre un recurso REST incluyendo `X-Nokyma-Token`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_del(net: NetCap, tok: String) -> HttpResult {
    return http_delete(net, "http://127.0.0.1:8080/pets/pet-1", tok)
}
```

#### `fn http_request(net_cap: borrow NetCap, metodo: String, url: String, cuerpo_opcional: String, token_nokyma: String) -> HttpResult`

- **Descripción:** Ejecuta cualquier verbo HTTP/1.1 (`PATCH`, `HEAD`, etc.) confinado por `net_cap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_req(net: NetCap) -> HttpResult {
    return http_request(net, "GET", "http://127.0.0.1:8080/health", "", "")
}
```

#### `fn http_aot_bind(addr: String) -> Int`

- **Descripción:** Binds a native TCP HTTP/1.1 listener inside a standalone AOT ELF binary (`libnokyma_rt_cabi.a`) and returns a listener handle.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn bind_srv() -> Int {
    return http_aot_bind("127.0.0.1:0")
}
```

#### `fn http_aot_addr(handle: Int) -> String`

- **Descripción:** Returns the bound local `ip:port` address of an AOT HTTP listener handle.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn get_addr(h: Int) -> String {
    return http_aot_addr(h)
}
```

#### `fn http_aot_serve_once(handle: Int, status: Int, body: String) -> String`

- **Descripción:** Accepts one live HTTP/1.1 request in a native AOT ELF server, replies with `status` + JSON `body`, and returns `"METHOD PATH"`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn serve_one(h: Int) -> String {
    return http_aot_serve_once(h, 200, "{\"ok\":true}")
}
```

#### `fn http_aot_close(handle: Int) -> Unit`

- **Descripción:** Closes an AOT HTTP listener handle cleanly.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn stop_srv(h: Int) {
    http_aot_close(h)
}
```

#### `fn http_get_try(net_cap: borrow NetCap, url: String) -> Result[String, DriverError]`

- **Descripción:** Performs an SSRF-checked HTTP `GET` request under `net_cap`, returning `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_http_get_try(net: borrow NetCap) -> Result[String, DriverError] {
    return http_get_try(net, "http://127.0.0.1:8080/healthz")
}
```

#### `fn http_post_json_try(net_cap: borrow NetCap, url: String, body_json: String) -> Result[String, DriverError]`

- **Descripción:** Performs an SSRF-checked HTTP `POST` with JSON payload under `net_cap`, returning `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_http_post_json_try(net: borrow NetCap) -> Result[String, DriverError] {
    return http_post_json_try(net, "http://127.0.0.1:8080/items", "{\"ok\":true}")
}
```

#### `fn http_listen_try(net_cap: borrow NetCap, bind_addr: String) -> Result[HttpListener, DriverError]`

- **Descripción:** Binds an HTTP/1.1 listener socket under `net_cap`, returning `Result[HttpListener, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_http_listen_try(net: borrow NetCap) -> Result[HttpListener, DriverError] {
    return http_listen_try(net, "127.0.0.1:0")
}
```

#### `fn http_accept_req_try(listener: borrow HttpListener) -> Result[HttpInboundReq, DriverError]`

- **Descripción:** Accepts an incoming HTTP/1.1 request from `listener`, returning `Result[HttpInboundReq, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_http_accept_req_try(srv: borrow HttpListener) -> Result[Bool, DriverError] {
    let req = http_accept_req_try(srv)?
    return match req {
        HttpInboundReq::HttpReqFull(_m, _p, _t, _al, _b, reply) => http_respond_try(reply, 200, "{}")
    }
}
```

#### `fn http_respond_try(reply: unique HttpReply, status: Int, body_json: String) -> Result[Bool, DriverError]`

- **Descripción:** Consumes `unique HttpReply` and sends an HTTP/1.1 response with `status` and JSON body, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_http_respond_try(reply: unique HttpReply) -> Result[Bool, DriverError] {
    return http_respond_try(reply, 200, "{\"ok\":true}")
}
```

#### `fn http_respond_typed(reply: unique HttpReply, status: Int, content_type: String, body: String) -> Bool`

- **Descripción:** Consumes `unique HttpReply` and writes a CRLF-safe response with explicit `Content-Type` and `X-Content-Type-Options: nosniff`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn reply_prom(reply: unique HttpReply) -> Bool {
    return http_respond_typed(reply, 200, "text/plain; version=0.0.4", "up 1\n")
}
```

#### `fn http_respond_typed_try(reply: unique HttpReply, status: Int, content_type: String, body: String) -> Result[Bool, DriverError]`

- **Descripción:** Fallible variant of `http_respond_typed` returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn reply_prom_try(reply: unique HttpReply) -> Result[Bool, DriverError] {
    return http_respond_typed_try(reply, 200, "text/plain; version=0.0.4", "up 1\n")
}
```

#### `fn http_respond_file_try(reply: unique HttpReply, status: Int, content_type: String, fs: borrow FsCap, path: String) -> Result[Bool, DriverError]`

- **Descripción:** Consumes `unique HttpReply` and streams a binary file confined by `FsCap` with `nosniff` and `Cache-Control` headers.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn serve_photo(reply: unique HttpReply, fs: borrow FsCap) -> Result[Bool, DriverError] {
    return http_respond_file_try(reply, 200, "image/jpeg", fs, "luna.jpg")
}
```

#### `fn http_put_json_try(net: borrow NetCap, url: String, body: String) -> Result[String, DriverError]`

- **Descripción:** Sends an HTTP/HTTPS `PUT` JSON request confined by `NetCap`, returning `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn put_item(net: borrow NetCap, url: String) -> Result[String, DriverError] {
    return http_put_json_try(net, url, "{\"ok\":true}")
}
```

#### `fn http_delete_try(net: borrow NetCap, url: String, token: String) -> Result[String, DriverError]`

- **Descripción:** Sends an HTTP/HTTPS `DELETE` request with optional bearer/token header confined by `NetCap`, returning `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn del_item(net: borrow NetCap, url: String) -> Result[String, DriverError] {
    return http_delete_try(net, url, "")
}
```

#### `fn http_request_try(net: borrow NetCap, method: String, url: String, token: String, body: String) -> Result[String, DriverError]`

- **Descripción:** Sends a custom HTTP/HTTPS request with optional token header and body confined by `NetCap`, returning `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn custom_req(net: borrow NetCap, url: String) -> Result[String, DriverError] {
    return http_request_try(net, "GET", url, "", "")
}
```

### Raw NetCap TCP Kernel (Native Protocols)

Minimal OS TCP socket kernel strictly confined by NetCap, enabling real wire protocols (HTTP/1.1, Redis RESP, SMTP) to be written 100% natively in Nokyma.

#### `fn tcp_connect(net: NetCap, addr: String) -> TcpConn`

- **Descripción:** Opens a raw TCP socket to `addr` (`host:port`) strictly confined by `NetCap`, enabling native wire protocols in `.nk`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn open_socket(net: NetCap) -> TcpConn {
    return tcp_connect(net, "127.0.0.1:6379")
}
```

#### `fn tcp_write(conn: TcpConn, data: String) -> Int`

- **Descripción:** Writes UTF-8/ASCII protocol bytes to an open `TcpConn` and flushes immediately, returning bytes written.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn send_ping(conn: TcpConn) -> Int {
    return tcp_write(conn, "*1\r\n$4\r\nPING\r\n")
}
```

#### `fn tcp_read(conn: TcpConn, max_bytes: Int) -> String`

- **Descripción:** Reads up to `max_bytes` from an open `TcpConn` and returns the received chunk as a `String`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn read_reply(conn: TcpConn) -> String {
    return tcp_read(conn, 4096)
}
```

#### `fn tcp_close(conn: TcpConn) -> Unit`

- **Descripción:** Closes an open `TcpConn` socket handle immediately.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn close_socket(conn: TcpConn) {
    tcp_close(conn)
}
```

#### `fn tcp_connect_try(net_cap: borrow NetCap, addr: String) -> Result[TcpConn, DriverError]`

- **Descripción:** Opens a raw TCP socket under `net_cap`, returning `Result[TcpConn, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_tcp_connect_try(net: borrow NetCap) -> Result[TcpConn, DriverError] {
    return tcp_connect_try(net, "127.0.0.1:6379")
}
```

#### `fn tcp_write_try(conn: borrow TcpConn, data: String) -> Result[Int, DriverError]`

- **Descripción:** Writes UTF-8 bytes to `conn` and flushes immediately, returning bytes written in `Result[Int, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_tcp_write_try(conn: borrow TcpConn) -> Result[Int, DriverError] {
    return tcp_write_try(conn, "PING\r\n")
}
```

#### `fn tcp_read_try(conn: borrow TcpConn, max_bytes: Int) -> Result[String, DriverError]`

- **Descripción:** Reads up to `max_bytes` from `conn`, returning the chunk as `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_tcp_read_try(conn: borrow TcpConn) -> Result[String, DriverError] {
    return tcp_read_try(conn, 4096)
}
```

### Multi-Agent Queues with Drop Requeue & DLQ (QueueCap)

Linear-lease messaging (unique QueueMsg): any failure before queue_ack automatically requeues until routed to the Dead-Letter Queue.

#### `fn queue_open(max_intentos: Int) -> QueueCap`

- **Descripción:** Abre una cola concurrente `QueueCap` que deriva mensajes a la Dead-Letter Queue tras superar `max_intentos`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_qopen() -> QueueCap {
    return queue_open(3)
}
```

#### `fn queue_open_durable(fs: borrow FsCap, ruta: String, max_intentos: Int) -> QueueCap`

- **Descripción:** Abre o restaura una cola durable en disco (snapshot atómico con DLQ e idempotencia persistentes).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qopen_durable(fs: borrow FsCap) -> Int {
    let q = queue_open_durable(fs, "orders.json", 3)
    return queue_len(q)
}
```

#### `fn queue_open_pg(pg: borrow PgCap, topic: String, max_intentos: Int) -> QueueCap`

- **Descripción:** Abre una cola durable distribuida sobre PostgreSQL (`FOR UPDATE SKIP LOCKED` + `NOTIFY` + DLQ persistente).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qopen_pg(pg: borrow PgCap) -> Int {
    let q = queue_open_pg(pg, "orders", 3)
    return queue_len(q)
}
```

#### `fn queue_push(cola: borrow QueueCap, payload: String) -> Bool`

- **Descripción:** Encola un mensaje al final de `cola`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qpush(q: QueueCap) -> Bool {
    return queue_push(q, "tarea-01")
}
```

#### `fn queue_push_idempotent(cola: borrow QueueCap, payload: String, idempotency_key: String, traceparent: String) -> Bool`

- **Descripción:** Encola un mensaje deduplicado por `idempotency_key` adjuntando cabecera W3C `traceparent`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qpush_idem(q: QueueCap) -> Bool {
    return queue_push_idempotent(q, "tarea-01", "idem-1", "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01")
}
```

#### `fn queue_lease(cola: borrow QueueCap) -> QueueLease`

- **Descripción:** Extrae un mensaje bajo contrato lineal `QueueLease::QueueItem(unique QueueMsg)`; si se libera sin `queue_ack`, se reencola automáticamente.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qlease(q: QueueCap) -> Bool {
    return match queue_lease(q) {
        QueueLease::QueueEmpty => false,
        QueueLease::QueueItem(msg) => queue_ack(msg),
    }
}
```

#### `fn queue_msg_body(mensaje: borrow QueueMsg) -> String`

- **Descripción:** Inspecciona el contenido de texto de `QueueMsg` sin consumir el lease lineal.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qbody(borrow m: QueueMsg) -> String {
    return queue_msg_body(m)
}
```

#### `fn queue_msg_traceparent(mensaje: borrow QueueMsg) -> String`

- **Descripción:** Devuelve la cabecera W3C `traceparent` propagada en `QueueMsg` sin consumir el lease.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qtp(borrow m: QueueMsg) -> String {
    return queue_msg_traceparent(m)
}
```

#### `fn queue_msg_idempotency_key(mensaje: borrow QueueMsg) -> String`

- **Descripción:** Devuelve la clave de idempotencia asociada a `QueueMsg` sin consumir el lease.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qidem(borrow m: QueueMsg) -> String {
    return queue_msg_idempotency_key(m)
}
```

#### `fn queue_msg_attempts(mensaje: borrow QueueMsg) -> Int`

- **Descripción:** Devuelve el número de entregas acumuladas por `mensaje`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qatt(borrow m: QueueMsg) -> Int {
    return queue_msg_attempts(m)
}
```

#### `fn queue_ack(mensaje: unique QueueMsg) -> Bool`

- **Descripción:** Confirma el procesamiento exitoso consumiendo `unique QueueMsg`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_qack(unique m: QueueMsg) -> Bool {
    return queue_ack(m)
}
```

#### `fn queue_nack(mensaje: unique QueueMsg) -> Bool`

- **Descripción:** Rechaza explícitamente `unique QueueMsg` devolviéndolo a la cola o enviándolo a la DLQ si agotó reintentos.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_qnack(unique m: QueueMsg) -> Bool {
    return queue_nack(m)
}
```

#### `fn queue_len(cola: borrow QueueCap) -> Int`

- **Descripción:** Número de mensajes listos para procesar en `cola`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qlen(q: QueueCap) -> Int {
    return queue_len(q)
}
```

#### `fn queue_dlq_len(cola: borrow QueueCap) -> Int`

- **Descripción:** Número de mensajes aislados en la Dead-Letter Queue tras agotar `max_intentos`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qdlq(q: QueueCap) -> Int {
    return queue_dlq_len(q)
}
```

#### `fn queue_acked_count(cola: borrow QueueCap) -> Int`

- **Descripción:** Total histórico de mensajes confirmados con `queue_ack`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qacked(q: QueueCap) -> Int {
    return queue_acked_count(q)
}
```

#### `fn queue_requeued_count(cola: borrow QueueCap) -> Int`

- **Descripción:** Total histórico de reencolados (por `queue_nack` o por caída/retorno temprano vía `PERCEUS_DROP`).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_qreq(q: QueueCap) -> Int {
    return queue_requeued_count(q)
}
```

#### `fn queue_open_try(max_attempts: Int) -> Result[QueueCap, DriverError]`

- **Descripción:** Opens an in-process concurrent `QueueCap` with DLQ retry limit `max_attempts`, returning `Result[QueueCap, DriverError]`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_queue_open_try() -> Result[QueueCap, DriverError] {
    return queue_open_try(3)
}
```

#### `fn queue_push_try(queue: borrow QueueCap, payload: String) -> Result[Bool, DriverError]`

- **Descripción:** Enqueues `payload` onto `queue`, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_queue_push_try(q: borrow QueueCap) -> Result[Bool, DriverError] {
    return queue_push_try(q, "{\"job\":\"send_email\"}")
}
```

#### `fn queue_lease_try(queue: borrow QueueCap) -> Result[Option[unique QueueMsg], DriverError]`

- **Descripción:** Leases the next message as `Result[Option[unique QueueMsg], DriverError]`, distinguishing empty queues (`Option::None`) from poisoned/driver errors.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_queue_lease_try(q: borrow QueueCap) -> Result[Bool, DriverError] {
    let opt = queue_lease_try(q)?
    return match opt {
        Option::Some(msg) => queue_ack_try(msg),
        Option::None => Result::Ok(false)
    }
}
```

#### `fn queue_ack_try(msg: unique QueueMsg) -> Result[Bool, DriverError]`

- **Descripción:** Consumes `unique QueueMsg` and acknowledges processing completion, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_queue_ack_try(msg: unique QueueMsg) -> Result[Bool, DriverError] {
    return queue_ack_try(msg)
}
```

#### `fn queue_nack_try(msg: unique QueueMsg) -> Result[Bool, DriverError]`

- **Descripción:** Consumes `unique QueueMsg` and negatively acknowledges it for retry or DLQ routing, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Linear (`unique` — moved/consumed or automatic Perceus Drop)

```nokyma
fn demo_queue_nack_try(msg: unique QueueMsg) -> Result[Bool, DriverError] {
    return queue_nack_try(msg)
}
```

### Secure Enterprise Protocols (SftpCap / EmailCap)

SHA-256 sidecar verified file transfers and anti-exfiltration SMTP gateway with strict recipient domain allowlists.

#### `fn sftp_connect(net_cap: borrow NetCap, endpoint_sftp: String, fs_backing: borrow FsCap) -> SftpCap`

- **Descripción:** Establece una capacidad `SftpCap` autorizada por `net_cap` con verificación automática de integridad SHA-256.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sftp(net: NetCap, fs: FsCap) -> SftpCap {
    return sftp_connect(net, "sftp.empresa.local:22", fs)
}
```

#### `fn sftp_put(sftp_cap: borrow SftpCap, ruta_remota: String, contenido: String) -> Bool`

- **Descripción:** Transfiere atómicamente `ruta_remota` junto a su huella criptográfica lateral `.sha256`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sftp_put(s: SftpCap) -> Bool {
    return sftp_put(s, "lote/facturas.json", "[]")
}
```

#### `fn sftp_get(sftp_cap: borrow SftpCap, ruta_remota: String) -> String`

- **Descripción:** Descarga `ruta_remota` verificando que su resumen SHA-256 coincida con el sidecar; falla si hubo corrupción o adulteración.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sftp_get(s: SftpCap) -> String {
    return sftp_get(s, "lote/facturas.json")
}
```

#### `fn sftp_list(sftp_cap: borrow SftpCap, directorio_remoto: String) -> List[String]`

- **Descripción:** Lista archivos remotos ocultando metadatos `.sha256` internos.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sftp_ls(s: SftpCap) -> List[String] {
    return sftp_list(s, "lote")
}
```

#### `fn email_sandbox(net_cap: borrow NetCap, endpoint_smtp: String, dominios_permitidos: List[String], fs_outbox: borrow FsCap) -> EmailCap`

- **Descripción:** Crea una pasarela `EmailCap` que bloquea el envío a cualquier dominio fuera de `dominios_permitidos` (anti-exfiltración por agentes).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_email_cap(net: NetCap, fs: FsCap) -> EmailCap {
    return email_sandbox(net, "smtp.empresa.local:587", ["empresa.local"], fs)
}
```

#### `fn email_send(email_cap: borrow EmailCap, destinatario: String, asunto: String, cuerpo: String) -> Bool`

- **Descripción:** Envía un correo validando dominio autorizado y ausencia de inyección de cabeceras CRLF.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_email_send(em: EmailCap) -> Bool {
    return email_send(em, "alertas@empresa.local", "Estado OK", "Sin incidencias")
}
```

#### `fn email_sent_count(email_cap: borrow EmailCap) -> Int`

- **Descripción:** Devuelve el número total de correos despachados a través de `email_cap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_email_cnt(em: EmailCap) -> Int {
    return email_sent_count(em)
}
```

#### `fn sftp_connect_try(net_cap: borrow NetCap, endpoint: String, fs_backing: borrow FsCap) -> Result[SftpCap, DriverError]`

- **Descripción:** Creates a sandboxed `SftpCap` authorized by `net_cap` with SHA-256 integrity checks, returning `Result[SftpCap, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sftp_connect_try(net: borrow NetCap, fs: borrow FsCap) -> Result[SftpCap, DriverError] {
    return sftp_connect_try(net, "sftp://127.0.0.1:22", fs)
}
```

#### `fn sftp_put_try(sftp_cap: borrow SftpCap, remote_path: String, content: String) -> Result[Bool, DriverError]`

- **Descripción:** Uploads `content` atomically to `remote_path` with a `.sha256` sidecar, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sftp_put_try(sftp: borrow SftpCap) -> Result[Bool, DriverError] {
    return sftp_put_try(sftp, "report.csv", "id,name\n1,Milo\n")
}
```

#### `fn sftp_get_try(sftp_cap: borrow SftpCap, remote_path: String) -> Result[String, DriverError]`

- **Descripción:** Downloads `remote_path` verifying its SHA-256 digest, returning `Result[String, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sftp_get_try(sftp: borrow SftpCap) -> Result[String, DriverError] {
    return sftp_get_try(sftp, "report.csv")
}
```

#### `fn sftp_list_try(sftp_cap: borrow SftpCap, remote_dir: String) -> Result[List[String], DriverError]`

- **Descripción:** Lists files in `remote_dir` over `sftp_cap`, returning `Result[List[String], DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_sftp_list_try(sftp: borrow SftpCap) -> Result[List[String], DriverError] {
    return sftp_list_try(sftp, ".")
}
```

#### `fn email_sandbox_try(net_cap: borrow NetCap, endpoint: String, allowed_domains: List[String], fs_backing: borrow FsCap) -> Result[EmailCap, DriverError]`

- **Descripción:** Opens a domain-restricted sandboxed `EmailCap` under `net_cap` and `fs_backing`, returning `Result[EmailCap, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_email_sandbox_try(net: borrow NetCap, fs: borrow FsCap) -> Result[EmailCap, DriverError] {
    return email_sandbox_try(net, "smtp://127.0.0.1:25", ["example.com"], fs)
}
```

#### `fn email_send_try(email_cap: borrow EmailCap, recipient: String, subject: String, body: String) -> Result[Bool, DriverError]`

- **Descripción:** Sends an email validating allowed domains and rejecting CRLF header injection, returning `Result[Bool, DriverError]`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_email_send_try(mail: borrow EmailCap) -> Result[Bool, DriverError] {
    return email_send_try(mail, "ada@example.com", "Hello", "Welcome to Nokyma")
}
```

### Zero-Trust Capabilities (FsCap, NetCap, EnvCap)

Object-capability security with zero ambient authority: no module can access files, sockets, or environment variables without an explicit capability token.

#### `fn fs_sandbox(ruta_raiz: String) -> FsCap`

- **Descripción:** Instancia una capacidad `FsCap` confinada al directorio canónico `ruta_raiz` bloqueando escapes `..` y symlinks externos.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_fs() -> FsCap {
    return fs_sandbox("./sandbox_datos")
}
```

#### `fn fs_narrow(cap_padre: borrow FsCap, subdirectorio: String) -> FsCap`

- **Descripción:** Deriva una capacidad `FsCap` aún más restringida confinada a un subdirectorio dentro de `cap_padre` (atenuación monótona).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fs_narrow(cap: FsCap) -> FsCap {
    return fs_narrow(cap, "logs")
}
```

#### `fn fs_readonly(cap: borrow FsCap) -> FsCap`

- **Descripción:** Transforma una capacidad `FsCap` en inmutable de solo lectura; cualquier intento posterior de escritura o borrado fallará.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_fs_ro(cap: FsCap) -> FsCap {
    return fs_readonly(cap)
}
```

#### `fn fs_is_readonly(cap: borrow FsCap) -> Bool`

- **Descripción:** Consulta si la capacidad `FsCap` está marcada en modo de solo lectura.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_is_ro(cap: FsCap) -> Bool {
    return fs_is_readonly(cap)
}
```

#### `fn net_sandbox(endpoints_permitidos: List[String]) -> NetCap`

- **Descripción:** Crea una capacidad de red `NetCap` que autoriza únicamente conexiones o escuchas hacia los `host:puerto` o `host:*` indicados.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_net() -> NetCap {
    return net_sandbox(["127.0.0.1:5432", "127.0.0.1:8080"])
}
```

#### `fn net_narrow(cap_padre: borrow NetCap, subconjunto_endpoints: List[String]) -> NetCap`

- **Descripción:** Restringe un `NetCap` a un subconjunto estricto de sus endpoints; aborta si se intenta escalar privilegios hacia un host nuevo.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_net_narrow(net: NetCap) -> NetCap {
    return net_narrow(net, ["127.0.0.1:5432"])
}
```

#### `fn net_allows(cap: borrow NetCap, endpoint: String) -> Bool`

- **Descripción:** Verifica sin abrir socket si `endpoint` (`host:puerto`) está autorizado por `cap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_net_allows(net: NetCap) -> Bool {
    return net_allows(net, "127.0.0.1:5432")
}
```

#### `fn env_sandbox(variables_permitidas: List[String]) -> EnvCap`

- **Descripción:** Crea una capacidad `EnvCap` que impide exfiltrar variables de entorno del sistema salvo las declaradas en `variables_permitidas`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_env() -> EnvCap {
    return env_sandbox(["NOKYMA_STAGE", "API_SECRET"])
}
```

#### `fn env_get_or(env_cap: borrow EnvCap, nombre_var: String, valor_defecto: String) -> String`

- **Descripción:** Lee `nombre_var` si está autorizada en `env_cap` (devolviendo `valor_defecto` si no está definida); falla si `nombre_var` no fue autorizada.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_env_get(env: EnvCap) -> String {
    return env_get_or(env, "NOKYMA_STAGE", "dev")
}
```

### Authentication & Authorization (JWT, PBKDF2 & RBAC)

Polymorphic core primitives, string routing helpers, and Share-Nothing channels.

#### `fn jwt_sign_hs256(secret: String, sub: String, roles: String, scopes: String, ttl_secs: Int, clk: ClockCap) -> String`

- **Descripción:** Signs an RFC 7519 JWT with `HS256` (`HMAC-SHA256`) using deterministic `ClockCap` timestamps.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "jwt hs256" {
    let clk = clock_fixed(1770000000000)
    let tok = jwt_sign_hs256("s3cr3t", "usr_1", "ADMIN", "pets:write", 3600, clk)
    assert(str_contains(tok, "."), "jwt format")
}
```

#### `fn jwt_verify_hs256(secret: String, token: String, clk: ClockCap) -> Map`

- **Descripción:** Verifies an `HS256` JWT in constant time and checks `exp` against `ClockCap`, returning a claims `Map` (`ok`, `sub`, `roles`, `scopes`, `error`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "jwt verify hs256" {
    let clk = clock_fixed(1770000000000)
    let tok = jwt_sign_hs256("s3cr3t", "usr_1", "ADMIN", "pets:write", 3600, clk)
    let m = jwt_verify_hs256("s3cr3t", tok, clk)
    assert(map_get(m, "ok", "") == "true", "valid token")
}
```

#### `fn jwt_sign_eddsa(seed_hex: String, sub: String, roles: String, scopes: String, ttl_secs: Int, clk: ClockCap) -> String`

- **Descripción:** Signs an RFC 7519 JWT with asymmetric `EdDSA` (`Ed25519` RFC 8032) using a 32-byte hex private seed.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn sign_ed(seed: String, clk: ClockCap) -> String {
    return jwt_sign_eddsa(seed, "svc_a", "SERVICE", "read", 600, clk)
}
```

#### `fn jwt_verify_eddsa(pub_hex: String, token: String, clk: ClockCap) -> Map`

- **Descripción:** Verifies an asymmetric `EdDSA` (`Ed25519`) JWT against a 32-byte hex public key and `ClockCap`, returning a claims `Map`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn verify_ed(pk: String, tok: String, clk: ClockCap) -> String {
    let m = jwt_verify_eddsa(pk, tok, clk)
    return map_get(m, "sub", "")
}
```

#### `fn password_hash(plain: String, salt: String, iterations: Int) -> String`

- **Descripción:** Hashes a password with RFC 2898 `PBKDF2-HMAC-SHA256` into a self-contained `pbkdf2_sha256$<iter>$<salt>$<dk>` string.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "password hash" {
    let h = password_hash("hunter2", "salt_123", 1000)
    assert(str_starts_with(h, "pbkdf2_sha256$"), "encoded")
}
```

#### `fn password_verify(plain: String, encoded: String) -> Bool`

- **Descripción:** Verifies a plaintext password against a `PBKDF2-HMAC-SHA256` hash in constant time.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "password verify" {
    let h = password_hash("hunter2", "salt_123", 1000)
    assert(password_verify("hunter2", h), "matches")
}
```

#### `fn auth_error_json_i18n(status: Int, code: String, lang: String) -> String`

- **Descripción:** Renders a canonical HTTP `401`/`403` JSON auth error localized in `lang` (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "auth error i18n" {
    let j = auth_error_json_i18n(403, "FORBIDDEN", "es")
    assert(str_contains(j, "Permisos insuficientes"), "spanish 403")
}
```

### Cryptography & Multi-Agent Integrity (Ed25519 / SHA-256 / HMAC)

Deterministic pure-Rust cryptographic primitives for constant-time authentication and anti-replay signed envelopes between agents.

#### `fn sha256(mensaje: String) -> String`

- **Descripción:** Calcula el resumen criptográfico SHA-256 (FIPS 180-4) en hexadecimal minúsculas.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_sha() -> String {
    return sha256("payload-canonico")
}
```

#### `fn hmac_sha256(clave_secreta: String, mensaje: String) -> String`

- **Descripción:** Calcula el código de autenticación HMAC-SHA256 (RFC 2104) en hexadecimal.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_hmac() -> String {
    return hmac_sha256("clave-secreta-segura", "orden:100")
}
```

#### `fn constant_time_eq(a: String, b: String) -> Bool`

- **Descripción:** Compara dos cadenas en tiempo constante mitigando ataques de canal lateral por temporización sobre tokens o firmas.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_ct_eq(tok: String, esperado: String) -> Bool {
    return constant_time_eq(tok, esperado)
}
```

#### `fn seal_envelope(secreto: String, emisor_id: String, secuencia: Int, payload: String) -> String`

- **Descripción:** Empaqueta y firma con HMAC-SHA256 un sobre inter-agente con número de secuencia monótono anti-replay (`secreto.length >= 8`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_seal() -> String {
    return seal_envelope("secreto-malla-01", "agente-a", 1, "{\"cmd\":\"ping\"}")
}
```

#### `fn verify_envelope(secreto: String, sobre_json: String, min_secuencia: Int) -> EnvelopeResult`

- **Descripción:** Verifica autenticidad HMAC y que `seq >= min_secuencia`, devolviendo `EnvelopeResult::Verified(emisor, seq, payload)` o `Rejected(motivo)`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_verify(sobre: String) -> String {
    return match verify_envelope("secreto-malla-01", sobre, 1) {
        EnvelopeResult::Verified(emisor, _seq, carga) => emisor + ":" + carga,
        EnvelopeResult::Rejected(err) => "ERR:" + err,
    }
}
```

#### `fn ed25519_public_key(semilla_privada_hex: String) -> String`

- **Descripción:** Deriva la clave pública Ed25519 (RFC 8032, 64 hex chars) desde una semilla privada de 32 bytes.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_ed_pub(seed_hex: String) -> String {
    return ed25519_public_key(seed_hex)
}
```

#### `fn ed25519_sign(semilla_privada_hex: String, mensaje: String) -> String`

- **Descripción:** Genera una firma asimétrica determinista Ed25519 (RFC 8032, 128 hex chars) sin requerir secreto compartido en los verificadores.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_ed_sign(seed_hex: String, msg: String) -> String {
    return ed25519_sign(seed_hex, msg)
}
```

#### `fn ed25519_verify(clave_publica_hex: String, mensaje: String, firma_hex: String) -> Bool`

- **Descripción:** Verifica criptográficamente una firma Ed25519 (RFC 8032) usando únicamente la clave pública del emisor.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_ed_ver(pub_hex: String, msg: String, sig_hex: String) -> Bool {
    return ed25519_verify(pub_hex, msg, sig_hex)
}
```

### Multi-Stage CI/CD Configuration (ConfigCap)

Deterministic hierarchical merge (default.json + <stage>.json + EnvCap overrides) with strict schema validation across CI/CD stages (dev, staging, prod).

#### `fn config_load(fs_config_dir: borrow FsCap, env_cap: borrow EnvCap, stage: String) -> ConfigCap`

- **Descripción:** Fusiona jerárquicamente `default.json` + `<stage>.json` + overrides `NOKYMA_CFG__*` de `env_cap`, abortando si hay conflictos de tipo entre stages.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_cfg(fs: FsCap, env: EnvCap) -> ConfigCap {
    return config_load(fs, env, "prod")
}
```

#### `fn config_stage(cfg: borrow ConfigCap) -> String`

- **Descripción:** Devuelve el identificador del stage activo (`dev`, `staging`, `prod`, etc.) cargado en `cfg`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_cfg_stage(cfg: ConfigCap) -> String {
    return config_stage(cfg)
}
```

#### `fn config_has(cfg: borrow ConfigCap, ruta_clave: String) -> Bool`

- **Descripción:** Comprueba si existe la ruta jerárquica separada por puntos (ej. `"postgres.endpoint"`) en `cfg`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_cfg_has(cfg: ConfigCap) -> Bool {
    return config_has(cfg, "postgres.endpoint")
}
```

#### `fn config_str(cfg: borrow ConfigCap, ruta_clave: String) -> String`

- **Descripción:** Extrae un parámetro `String` por ruta punteada desde `cfg`; falla descriptivamente si falta o tiene otro tipo.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_cfg_str(cfg: ConfigCap) -> String {
    return config_str(cfg, "postgres.endpoint")
}
```

#### `fn config_int(cfg: borrow ConfigCap, ruta_clave: String) -> Int`

- **Descripción:** Extrae un parámetro entero `Int` por ruta punteada desde `cfg`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_cfg_int(cfg: ConfigCap) -> Int {
    return config_int(cfg, "outbox.batch_size")
}
```

#### `fn config_float(cfg: borrow ConfigCap, ruta_clave: String) -> Float`

- **Descripción:** Extrae un parámetro numérico `Float` por ruta punteada desde `cfg`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_cfg_float(cfg: ConfigCap) -> Float {
    return config_float(cfg, "app.timeout_sec")
}
```

#### `fn config_bool(cfg: borrow ConfigCap, ruta_clave: String) -> Bool`

- **Descripción:** Extrae un flag booleano `Bool` por ruta punteada desde `cfg`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_cfg_bool(cfg: ConfigCap) -> Bool {
    return config_bool(cfg, "outbox.auto_relay")
}
```

### Enterprise Observability (Structured JSON Logs & Prometheus)

Production-grade structured JSON logging with automatic trace_id correlation and in-process Prometheus counters/summaries ready for /metrics scraping.

#### `fn log_json(level: String, msg: String, fields: Map) -> String`

- **Descripción:** Formats a deterministic structured JSON log line with automatic `trace_id`, UTC millisecond timestamp, and `Map` fields.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "structured json log" {
    let f = map_set(map_new(), "service", "petshop")
    let line = log_json("info", "order created", f)
    assert(str_starts_with(line, "{"), "json line")
}
```

#### `fn metric_inc(name: String, delta: Int) -> Int`

- **Descripción:** Atomically increments an in-process Prometheus counter metric by `delta` and returns the updated value.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "prometheus counter" {
    let v = metric_inc("http_requests_total", 1)
    assert(v >= 1, "incremented")
}
```

#### `fn metric_observe(name: String, value: Float) -> Float`

- **Descripción:** Records a latency or numeric observation into an in-process Prometheus summary metric (count, sum, min, max).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "prometheus observe" {
    let ms = metric_observe("http_latency_ms", 4.2)
    assert(ms > 0.0, "recorded")
}
```

#### `fn metrics_prometheus() -> String`

- **Descripción:** Exports all recorded counters and summaries in Prometheus text exposition format ready for `/metrics`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "prometheus export" {
    let _ = metric_inc("boot_ok", 1)
    let body = metrics_prometheus()
    assert(body != "", "non-empty metrics")
}
```

#### `fn metric_inc_labeled(name: String, labels: Map, delta: Int) -> Int`

- **Descripción:** Increments a labeled Prometheus counter by `delta` and returns the new total.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "metric_inc_labeled" {
    let m = map_new() |> map_set("route", "/pets")
    assert(metric_inc_labeled("demo_req_total", m, 1) >= 1, "inc")
}
```

#### `fn metric_gauge_set(name: String, value: Float) -> Float`

- **Descripción:** Sets an unlabeled Prometheus gauge to `value`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "metric_gauge_set" {
    assert(metric_gauge_set("demo_up", 1.0) == 1.0, "gauge")
}
```

#### `fn metric_gauge_set_labeled(name: String, labels: Map, value: Float) -> Float`

- **Descripción:** Sets a labeled Prometheus gauge to `value`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "metric_gauge_set_labeled" {
    let m = map_new() |> map_set("stage", "dev")
    assert(metric_gauge_set_labeled("demo_stage_up", m, 1.0) == 1.0, "labeled gauge")
}
```

#### `fn metric_histogram_observe(name: String, labels: Map, value: Float) -> Float`

- **Descripción:** Observes a sample into a labeled Prometheus histogram (emitting `_bucket`, `_sum`, `_count`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
test "metric_histogram_observe" {
    let m = map_new() |> map_set("route", "/pets")
    assert(metric_histogram_observe("demo_latency_seconds", m, 0.025) > 0.0, "hist")
}
```

### Global i18n, Exact ISO 4217 Money & ClockCap

CLDR locales, exact integer minor-unit ISO 4217 Money (zero Float drift), 22 IANA time zones with DST, deterministic ClockCap, CLDR plurals, ICU messages, and RFC 4647 Accept-Language negotiation.

#### `fn clock_system() -> ClockCap`

- **Descripción:** Mints a `ClockCap` backed by the host wall clock (UTC epoch milliseconds).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_clock_sys() -> Int {
    let clk = clock_system()
    return clock_now_ms(clk)
}
```

#### `fn clock_fixed(epoch_ms: Int) -> ClockCap`

- **Descripción:** Creates a pure deterministic `ClockCap` pinned to `epoch_ms` for reproducible tests.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_clock_fixed() -> Int {
    let clk = clock_fixed(1764860356000)
    return clock_now_ms(clk)
}
```

#### `fn clock_now_ms(clk: borrow ClockCap) -> Int`

- **Descripción:** Reads UTC epoch milliseconds from a borrowed `ClockCap`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_clock_now(borrow clk: ClockCap) -> Int {
    return clock_now_ms(clk)
}
```

#### `fn money_parse(amount: String, currency: String) -> Money`

- **Descripción:** Parses an exact decimal amount string into an ISO 4217 `Money` value (minor-unit integer, never `Float`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_money_parse() -> Int {
    let m = money_parse("19.95", "EUR")
    return money_minor(m)
}
```

#### `fn money_from_minor(minor: Int, currency: String) -> Money`

- **Descripción:** Constructs an exact ISO 4217 `Money` directly from integer minor units (e.g. cents or yen).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_money_minor_ctor() -> String {
    let m = money_from_minor(1500, "JPY")
    return money_to_decimal(m)
}
```

#### `fn money_minor(m: borrow Money) -> Int`

- **Descripción:** Returns the signed integer minor units stored inside a `Money` value.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_m_minor(borrow m: Money) -> Int {
    return money_minor(m)
}
```

#### `fn money_currency(m: borrow Money) -> String`

- **Descripción:** Returns the ISO 4217 3-letter currency code of a `Money` value.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_m_cur(borrow m: Money) -> String {
    return money_currency(m)
}
```

#### `fn money_add(a: borrow Money, b: borrow Money) -> Money`

- **Descripción:** Adds two `Money` values of the same currency with exact integer overflow checks.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_m_add() -> String {
    let a = money_parse("10.25", "EUR")
    let b = money_parse("4.75", "EUR")
    return money_to_decimal(money_add(a, b))
}
```

#### `fn money_sub(a: borrow Money, b: borrow Money) -> Money`

- **Descripción:** Subtracts two `Money` values of the same currency with exact integer overflow checks.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_m_sub() -> String {
    let a = money_parse("10.00", "USD")
    let b = money_parse("2.50", "USD")
    return money_to_decimal(money_sub(a, b))
}
```

#### `fn money_mul(m: borrow Money, factor: String) -> Money`

- **Descripción:** Multiplies `Money` by an exact decimal string factor (e.g. `"1.21"` VAT) using HALF-EVEN rounding.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_m_mul() -> String {
    let m = money_parse("100.00", "EUR")
    return money_to_decimal(money_mul(m, "1.21"))
}
```

#### `fn money_convert(m: borrow Money, rate: String, target: String) -> Money`

- **Descripción:** Converts `Money` to `target` ISO 4217 currency at an exact decimal rate with HALF-EVEN rounding.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_m_conv() -> String {
    let usd = money_parse("10.00", "USD")
    let jpy = money_convert(usd, "150.25", "JPY")
    return money_to_decimal(jpy)
}
```

#### `fn money_to_decimal(m: borrow Money) -> String`

- **Descripción:** Formats `Money` as a canonical plain decimal string (`"19.95"`, `"1500"`, `"3.350"`).
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_m_dec(borrow m: Money) -> String {
    return money_to_decimal(m)
}
```

#### `fn money_format(locale: String, m: borrow Money, style: String) -> String`

- **Descripción:** Formats `Money` per CLDR locale rules with style `"symbol"`, `"code"`, or `"name"`.
- **Memoria / Perceus:** Borrowed (`borrow` — no ownership transfer)

```nokyma
fn demo_m_fmt() -> String {
    let m = money_parse("1234.56", "EUR")
    return money_format("es-ES", m, "symbol")
}
```

#### `fn i18n_format_int(locale: String, n: Int) -> String`

- **Descripción:** Formats an `Int` using CLDR digit grouping for `locale` (including Indian 3-then-2 grouping in `en-IN`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_int() -> String {
    return i18n_format_int("en-IN", 1234567)
}
```

#### `fn i18n_format_decimal(locale: String, x: Float, min_frac: Int, max_frac: Int) -> String`

- **Descripción:** Formats a `Float` with locale separators and HALF-EVEN rounding.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_dec() -> String {
    return i18n_format_decimal("de-DE", 1234.5, 2, 2)
}
```

#### `fn i18n_format_percent(locale: String, ratio: Float, max_frac: Int) -> String`

- **Descripción:** Formats a ratio (`0.125` -> `12.5%`) according to `locale` percent spacing rules.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_pct() -> String {
    return i18n_format_percent("fr-FR", 0.125, 1)
}
```

#### `fn i18n_parse_iso8601(iso: String) -> Int`

- **Descripción:** Parses an ISO 8601 date or timestamp into UTC epoch milliseconds, rejecting invalid calendar dates.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_parse_iso() -> Int {
    return i18n_parse_iso8601("2026-12-04T14:59:16Z")
}
```

#### `fn i18n_format_iso8601(ms: Int, tz: String) -> String`

- **Descripción:** Formats UTC epoch milliseconds as ISO 8601 with the IANA/fixed timezone offset active at `ms`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_fmt_iso() -> String {
    let ms = i18n_parse_iso8601("2026-12-04T14:59:16Z")
    return i18n_format_iso8601(ms, "Europe/Madrid")
}
```

#### `fn i18n_format_date(locale: String, ms: Int, tz: String, style: String) -> String`

- **Descripción:** Formats a date in `locale` and `tz` using `"short"`, `"medium"`, `"long"`, or `"full"` CLDR presets.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_date() -> String {
    let ms = i18n_parse_iso8601("2026-12-04T14:59:16Z")
    return i18n_format_date("es-ES", ms, "Europe/Madrid", "long")
}
```

#### `fn i18n_format_datetime(locale: String, ms: Int, tz: String, style: String) -> String`

- **Descripción:** Formats both date and time in `locale` and `tz`.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_dt() -> String {
    let ms = i18n_parse_iso8601("2026-12-04T14:59:16Z")
    return i18n_format_datetime("en-US", ms, "America/New_York", "long")
}
```

#### `fn i18n_relative_time(locale: String, delta_seconds: Int) -> String`

- **Descripción:** Formats a signed delta in seconds into localized relative time (e.g. `"hace 3 días"`, `"in 3 days"`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_rel() -> String {
    return i18n_relative_time("es-ES", -259200)
}
```

#### `fn i18n_tz_offset(tz: String, ms: Int) -> Int`

- **Descripción:** Returns the UTC offset in minutes for an IANA time zone at `ms`, applying DST transition rules.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_tz() -> Int {
    let ms = i18n_parse_iso8601("2026-07-01T12:00:00Z")
    return i18n_tz_offset("Europe/Madrid", ms)
}
```

#### `fn i18n_plural_category(locale: String, n_str: String) -> String`

- **Descripción:** Evaluates the CLDR cardinal plural category (`zero`, `one`, `two`, `few`, `many`, `other`) from a decimal string.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_plural() -> String {
    return i18n_plural_category("fr", "1.5")
}
```

#### `fn i18n_format_message(locale: String, pattern: String, args_json: String) -> String`

- **Descripción:** Formats an ICU MessageFormat pattern (`plural`, `select`, `number`) using a JSON object of arguments.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_msg() -> String {
    return i18n_format_message("en-US", "{n, plural, one {# pet} other {# pets}}", "{\"n\":3}")
}
```

#### `fn i18n_negotiate_lang(header: String, available: List[String], default_lang: String) -> String`

- **Descripción:** Negotiates the best language tag from an HTTP `Accept-Language` header using RFC 4647 Lookup.
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_neg() -> String {
    return i18n_negotiate_lang("fr-CA;q=0.9, en;q=0.8", ["en", "es", "fr"], "en")
}
```

#### `fn i18n_collate_cmp(locale: String, a: String, b: String) -> Int`

- **Descripción:** Compares two strings using locale-aware collation (returns `-1`, `0`, or `1`; Spanish sorts `ñ` after `n`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_col() -> Int {
    return i18n_collate_cmp("es", "nube", "ñandú")
}
```

#### `fn i18n_fold_diacritics(s: String) -> String`

- **Descripción:** Strips combining marks and folds common Latin diacritics (`ñ` -> `n`, `ß` -> `ss`, `œ` -> `oe`).
- **Memoria / Perceus:** Pure / immutable value

```nokyma
fn demo_i18n_fold() -> String {
    return i18n_fold_diacritics("Niño, Straße")
}
```

