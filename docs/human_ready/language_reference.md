> 🇬🇧 **English** | [🇪🇸 Español](language_reference.es.md)

# Nokyma Language Reference Manual (LRM — `v0.10.0-alpha.3`)

Nokyma is a statically typed, expression-oriented, zero-GC language with Perceus linear ownership and object-capability security.

---

## 1. Primitive & Built-in Types

| Type | Description |
| :--- | :--- |
| `Int` | Signed 64-bit integer (`i64`) with overflow trapping in both VM and C11 AOT. |
| `Float` | IEEE 754 64-bit float (`f64`). **Never use for money** (use integer minor units or `Money`). |
| `Bool` | `true` or `false`. Logical operators: `and`, `or`, `!`. |
| `String` | Immutable UTF-8 string with `.length` property and `+` concatenation. |
| `Unit` | Empty result type (equivalent to `()`). |
| `List[T]` | Dynamic homogeneous list (`[1, 2, 3]`, `xs[i]`, `xs.length`, `xs.push(v)` on `let mut`). |
| `Map[K, V]` | Persistent/COW key-value map (`map_new`, `map_set`, `map_get_or`, `map_has`, `map_remove`, `map_keys`, `map_len`). |
| `Channel[T]` | Typed thread-safe message channel (`channel()`, `channel_bounded(cap)`, `send`, `recv`, `recv_timeout_or`). |
| `Matrix` | Contiguous 2D `f64` matrix with Perceus in-place reuse (`rc == 1`) and blocked SIMD kernels. |
| `Money`, `JsonDoc` | Exact ISO 4217 minor-unit monetary type and single-pass parsed JSON handle. |
| Capabilities & Linear Handles | `FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `ClockCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`, `unique PgTx`, `unique KvTx`, `unique HttpReply`, `unique QueueMsg`. |

---

## 2. Bindings, Mutability & Control Flow

- **No semicolons:** statements end at newlines.
- **Immutability by default:** `let x = 10` cannot be reassigned; use `let mut x = 10`.
- **Wildcard discard:** `let _ = expr` discards non-linear values; discarding a `unique` linear handle is a compile-time error (`NK1203`).
- **Conditionals & loops:** `if cond { ... } else if ... { ... } else { ... }` (expression or statement), `while cond { ... }` with `break` and `continue`.
- **Pipeline operator (`|>`):** `x |> f(y)` desugars to `f(x, y)`.

---

## 3. Functions, Closures, Contracts & Refinement Types

- **Refinement types:** `type Port = Int where value >= 1 and value <= 65535` (implicit variable `value`).
- **Pre/postconditions:** `requires <bool_expr>` and `ensures <bool_expr>` (implicit `result`). Verified as runtime IR assertions (not SMT proofs).
- **First-class closures:** `(x: Int) => x * 2` with typed signatures `Fn(Int) -> Int`. Capturing a `borrow` in an escaping closure or `spawn` is rejected statically.
- **Visibility & imports:** `pub fn ...`, `import "path.nk"`, `import "std/http_router.nk" as router` (`router::route_match`). Imports are confined to the project root, `std/`, and `nokyma.policy.json` dependencies (`NK0203` on violation, `NK0202` on circular imports).

---

## 4. Structs, Generic ADTs, `match`, `?` & Interfaces

- **Generic structs & sum types (ADTs):**
  ```nokyma
  struct Page[T] { items: List[T], total: Int }
  type Res[T] = Ok(T) | Err(String)
  ```
- **Exhaustive `match`:** every variant of an ADT (or `true`/`false` for `Bool`, or `_` wildcard) must be covered at compile time.
- **Error propagation (`?`):** extracts the single payload of the success variant and early-returns the error payload through the enclosing function's resolved error variant. Supported protocols are predeclared generic `Result[T, E]`, user-defined ADTs with exactly `Ok(T) | Err(E)`, legacy `StdResult`, `PgCommitResult`, and `JsonParseResult` (`JsonOk(JsonDoc) | JsonInvalid(String)`). The operand is evaluated once and generic error payload compatibility is checked statically. `HttpResult` remains match-only because `HttpOk` carries two payloads.
- **Recoverable driver errors:** `Result[T, E]` is the generic result ADT; the standard driver error is `DriverError = Failure(ErrorKind, String)`, where `ErrorKind` is a closed stable category enum. `Result[T, DriverError]` is the recommended reusable driver signature. The shared Rust adapter helper can bound and redact the detail string; individual drivers are being migrated to it and must never place secrets in the detail.
- **Interfaces (`interface` / `impl`):** methods use `borrow self: Self` or `unique self: Self` and automatically inherit all `requires`/`ensures` contracts from the interface (Liskov substitution).

---

## 5. Linear Ownership (`unique` / `borrow`) & Concurrency (`task` / `spawn` / `sync`)

- `unique` enforces single consumption (use-after-move is `NK1201`; outer consumption in `while` is `NK1204`).
- `borrow` is a temporary read-only view that cannot be promoted to `unique` (`NK1202`) or sent across threads.
- `sync { spawn worker(ch) }` joins all spawned OS threads before exiting the `sync` block and propagates task errors deterministically (both in Bytecode VM and C11 AOT `pthreads` via `setjmp`).

---

## 6. Native Tests (`test "..." { ... }`) & Doc-Comments (`///`)

- Top-level `test "description" { ... }` blocks are discovered and run in isolation by `nokymac test [--json] [--junit]`.
- `///` doc-comments attach to declarations and are extracted by `nokymac doc` into the API Portal, OpenAPI 3.1 spec, and `llms.txt` corpus.
