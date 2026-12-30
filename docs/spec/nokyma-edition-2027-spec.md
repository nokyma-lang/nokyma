# Nokyma Edition 2027 — Formal Language Specification (`v3.0.0`)

- **Edition**: Edition 2027 (`v3.0.0`)
- **Status**: Normative Specification (Phase 59, Milestone `#56`, Issue `#246`)
- **Conformance Suite**: [`tests/conformance_edition_2027.rs`](../../tests/conformance_edition_2027.rs)
- **Machine-Readable Grammars**: [`docs/ai_ready/grammar.ebnf`](../ai_ready/grammar.ebnf) · [`docs/ai_ready/nokyma.gbnf`](../ai_ready/nokyma.gbnf)

---

## 1. Design Principles & Canonical Form

Nokyma is a statically typed, capability-safe, Perceus-owned programming language engineered for **both human teams and AI coding agents**:

1. **One Canonical Form**: Every construct has one canonical surface syntax enforced by `nokymac fmt` (`and`/`or`/`not`, `.length`, `borrow T`, explicit `return`, no semicolons).
2. **Zero Ambient Authority**: No function may perform filesystem, network, environment, database, clock, randomness, or cryptographic signing I/O without receiving an explicit capability parameter (`FsCap`, `NetCap`, `EnvCap`, `PgCap`, `MongoCap`, `ClockCap`, `RandCap`, `SignCap`, `QueueCap`, `SftpCap`, `EmailCap`, `KvCap`).
3. **Zero Silent Traps**: No exceptions (`try/catch/throw`), no `null`, no implicit coercions, no unchecked `if`/`match` branch fallbacks, and 100% structured `NK` diagnostic codes (`NK0001`–`NK2900`).
4. **Deterministic Resource Cleanup**: Linear (`unique`) resources are statically checked against use-after-move and deterministically finalized on scope exit (`PERCEUS_DROP`), guaranteeing automatic `ROLLBACK` on `PgTx`/`KvTx`, HTTP `500` on unconsumed `HttpReply`, and requeue/DLQ on `QueueMsg`.

---

## 2. Lexical & Syntactic Grammar

### 2.1 Keywords & Operators
- **Declarations**: `fn`, `struct`, `type`, `newtype`, `interface`, `impl`, `import`, `test`
- **Bindings & Ownership**: `let`, `mut`, `unique`, `borrow`
- **Control Flow**: `if`, `else`, `match`, `for`, `in`, `while`, `break`, `continue`, `return`, `spawn`, `sync`
- **Contracts**: `where`, `requires`, `ensures`
- **Boolean Operators**: `and`, `or`, `not` (symbolic `&&`/`||`/`!` are rejected with `--fix` auto-migration)
- **Pipelines & Error Propagation**: `|>`, `?`
- **Ranges**: `a..b` (exclusive), `a..=b` (inclusive)

### 2.2 Expression String Interpolation
Double-quoted strings support arbitrary embedded expressions delimited by `{expr}` (e.g., `"line {i + 1}: {xs[0]}"`), compiled to typed string concatenation with `to_string(...)`. Literal braces are escaped as `{{` and `}}`.

### 2.3 Tuples & Index Assignment
- **Tuple literals & types**: `(Int, String)`, `(a, b, c)`
- **Tuple destructuring**: `let (a, b) = pair`, `let (x, _, z) = triple`
- **Positional field access**: `pair.0`, `pair.1`
- **Index assignment**: `m[k] = v` (`Map[K, V]`) and `xs[i] = v` (`List[T]`, mutable bindings only; out-of-bounds list writes fail closed at runtime).

---

## 3. Static Type System

### 3.1 Primitive & Composite Types
- Scalars: `Int` (signed 64-bit), `Float` (IEEE-754 `f64`), `Bool`, `String` (UTF-8), `Unit`
- Collections: `List[T]`, `Map[K, V]`, `Matrix` (SIMD-accelerated)
- Algebraic Data Types: `Option[T] = Some(T) | None`, `Result[T, E] = Ok(T) | Err(E)`, user-defined generic sum types `type Outcome[T] = Success(T) | Failure(String)`
- Nominal Newtypes: `newtype UserId = String` (distinct from `String` and other newtypes; unwrapped via `.value`)
- Structural Records: `struct Order { id: OrderId, qty: Int where value >= 1 }`
- Interfaces & Liskov Dispatch: `interface Measurable { fn size(self: Self) -> Int }` + `impl Measurable for Boxed { ... }`

### 3.2 Refinement Types & Contracts
- `type Port = Int where value >= 1 and value <= 65535`
- Function preconditions (`requires expr`) and postconditions (`ensures expr`, binding `result`)
- Refinement predicates are enforced at runtime on function entry/exit, struct construction, `json_decode[T]`, and MCP/A2A tool argument validation, and emitted as exact JSON Schema / OpenAPI 3.1 constraints (`minimum`, `maximum`, `minLength`, `maxLength`).
- **Directional Contract Diff (`nokymac contract diff`)**: Relaxing a `requires` precondition or strengthening an `ensures` postcondition is backwards-compatible; tightening `requires` or weakening `ensures` is flagged as a breaking change.

### 3.3 Branch Unification & Exhaustiveness
- `if`/`else` and `match` expressions unify branch types statically; incompatible branch types or unknown receivers on `.method()` calls are compile-time errors.
- All `match` expressions over ADTs (`Option`, `Result`, custom sum types) MUST be exhaustive.

---

## 4. Linear Ownership & Perceus Memory Management

- Values qualified with `unique` obey affine/linear move semantics: moving a `unique` handle invalidates the source binding at compile time.
- Borrowing (`borrow T`) grants scoped read/use access without transferring ownership; returning a borrowed reference beyond its owner's lifetime is rejected statically.
- `PerceusPass` inserts deterministic `PERCEUS_DUP` and `PERCEUS_DROP` instructions in the IR before lowering to `BytecodeVm`, C11 AOT, or WASM.

---

## 5. Capability Security & Import Confinement

- **Static Capability Checking**: Calling any I/O builtin without a capability value of the required type is a compile-time error.
- **Import Confinement (`NK0203`)**: `import` targets are confined to the project root, `std/`, and declared `nokyma.policy.json` dependencies. Absolute paths, `..` traversal, NUL bytes, and non-`.nk` extensions are unconditionally rejected.
- **Package Provenance (`nokyma.policy.json`)**: External packages are verified via Ed25519 signatures over canonical AST hashes and bounded by `allow_caps` capability ceilings.

---

## 6. Execution Backends & Unified Budgets

All three backends lower from the same type-checked IR (see [`ADR-001`](../architecture/ADR-001-aot-vs-vm-jit-fast-io.md)):

| Backend | Primary Role | Resource Budgets |
| :--- | :--- | :--- |
| **`BytecodeVm`** (`nokymac run`) | Full-stack services, HTTP/PG/Mongo/KV, MCP & A2A servers (`0.79x Go` p50 on HTTP+TX) | `VmLimits { max_steps, max_collection_items, max_memory_bytes }` |
| **C11 AOT** (`nokymac build --native`) | Compute kernels, `Map`, zero-copy JSON, SIMD `Matrix`, `pthreads` (`1.01x Go` compute, `0.19x Go` JSON) | Native OS limits + Perceus RC |
| **Deterministic WASM** (`nokymac build --target wasm`) | Untrusted agent-generated plugins (`--wasm-host` + `nokyma.wasm_policy.v1`) | Unified `max_steps` (`__nokyma_steps`) + `max_memory_bytes` (`__nk_alloc` trap + `SEC_MEMORY`) + JSONL audit log |

---

## 7. AI-Native Tooling & Wire Protocols

- **Deep AST `v3` & Structural Patching**: `nokymac ast --json --full` emits `nokyma.ast.v3` with complete expression trees and resolved types; `nokymac ast --from-json` reconstructs canonical `.nk` source; `nokymac patch` applies atomic function- and statement-level edits (`insert_stmt`, `replace_expr`, `wrap_try`).
- **MCP Server (`nokymac mcp-serve`)**: Exposes `/// @mcp` functions over stdio and HTTP/SSE (`--http`), enforcing unified `json_decode[T]` refinements, optional `--auth-key`, and `--require-macaroon`.
- **A2A Protocol (`std/a2a.nk`)**: Signed `AgentCard` (`/.well-known/agent.json`), HMAC-SHA256 attenuated `MacaroonToken` (`Caveat` ADT: `Host`, `Method`, `PathPrefix`, `Capability`, `ExpiresAt`), replay protection (`KvStore`/`PgCap`), and `nokymac new --template a2a-agent`.
- **Constrained Decoding & Benchmarks**: CI-validated `docs/ai_ready/nokyma.gbnf` (58 rules) with adapters for `llama.cpp`, `Ollama`, and `vLLM`, and the 104-task **Nokyma Gym** (`nokymac eval`).

---

## 8. Normative Diagnostic Codes

Diagnostics use stable `NKxxxx` identifiers localized into 8 languages (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`) and inspectable via `nokymac explain <CODE> --json`.
