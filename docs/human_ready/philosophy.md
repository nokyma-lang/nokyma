> 🇬🇧 **English** | [🇪🇸 Español](philosophy.es.md)

# Nokyma Philosophy (AI-First, Vertical Scaffolding & Radical Honesty)

Nokyma is designed for an era where **human engineers and autonomous AI agents co-author production software**. Traditional ecosystems optimize for implicit frameworks, reflection, dependency-injection magic, and runtime exceptions — all of which inflate LLM context windows, hide side effects, and allow silent resource leaks.

Nokyma takes the opposite stance: **make every effect, contract, ownership transfer, and error explicit in the type signature**, while keeping the syntax minimal, deterministic, and free of lifetime-annotation noise.

---

## 1. Core Design Principles

1. **Zero Ambient Authority (Object Capabilities):**
   A function cannot touch the filesystem, open a TCP socket, read an environment variable, or query a database unless it receives an explicit capability parameter (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`, `ClockCap`). Static introspection (`nokymac inspect --json`) reveals a module's exact capability surface without reading its implementation body.
2. **Linear Ownership Without Lifetime Annotations (Perceus):**
   Resources like `unique PgTx`, `unique KvTx`, `unique HttpReply`, and `unique QueueMsg` are statically tracked for use-after-move (`NK1201`) and illegal discard (`NK1203`). If a function returns early before committing a transaction or replying to an HTTP client, Perceus deterministically emits `PERCEUS_DROP` — triggering automatic SQL `ROLLBACK`, HTTP `500`, or queue requeue without a tracing GC.
3. **Explicit Errors & Executable Contracts:**
   No `try/catch/throw`, no `null`, and no silent floats for money. Recoverable failures use exhaustive sum types (`PgCommitResult`, `JsonParseResult`, `HttpResult`, user-defined generic ADTs `type Res[T] = Ok(T) | Err(String)`) and `?` propagation. Preconditions, postconditions, and domain invariants (`requires`, `ensures`, `where`) are first-class syntax.
4. **Structured LLM-to-LLM Tooling:**
   `nokymac check --json`, `nokymac explain --json`, `nokymac inspect --json`, `nokymac lsp`, and `nokymac mcp` emit structured diagnostics with stable `NKxxxx` codes in 8 languages and machine-applicable `suggested_fix` patches.
5. **Radical Honesty About Boundaries:**
   Nokyma explicitly distinguishes **compile-time checks** from **runtime assertions** (contracts are runtime checks, not SMT proofs), **audited production crypto/TLS** (`ed25519-dalek` + `rustls`) from opt-in experimental zero-dep modules, and **C11 AOT (`--native`)** (compute, `Map`, zero-copy JSON, SIMD `Matrix`, `pthreads` in `~0.5 MB` RSS) from **Bytecode VM (`run`)** (full 212-primitive enterprise I/O runtime) and **`--emit-rust`** (native Rust escape hatch).

---

## 2. Vertical Scaffolding Over Horizontal Layers

Instead of scattering a single business operation across 8 boilerplate files (controllers, DTOs, mappers, ORM entities, repositories, services, validators, middlewares), Nokyma encourages **vertical feature slices** using pipelines (`|>`), single-pass `JsonDoc` parsing, exact integer minor-unit `Money`, and explicit `PgTx` + Transactional Outbox handlers.
