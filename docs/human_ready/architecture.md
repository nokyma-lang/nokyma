> 🇬🇧 **English** | [🇪🇸 Español](architecture.es.md)

# Compiler, Cargo Workspace, AOT Backend & Signed Registry Architecture (`v0.10.0-alpha.1`)

`nokymac` is organized as a **13-member Cargo Workspace** (the root `nokymac` compiler + **12 modular internal crates** under [`crates/`](../../crates/README.md)), with audited production dependencies for cryptography (`ed25519-dalek` + `zeroize`) and TLS (`rustls 0.23` + `ring` + `webpki-roots`).

---

## 1. End-to-End Compilation & Execution Pipeline

```mermaid
flowchart LR
    A[".nk Source + std/*.nk"] --> B["frontend (lexer, parser, confined loader NK0203)"]
    B --> C["semantic (TypeChecker, Generic ADTs, Linearity, Captures, Contracts)"]
    C --> D["ir (Lowering + Perceus Dup/Drop/Move Pass)"]
    D --> E1["BytecodeVm (run: 344 enterprise I/O primitives, ~4 MB RSS)"]
    D --> E2["C11 AOT (--native: -O3, FxHash64, Zero-Copy JSON, pthreads + setjmp, ~0.5 MB RSS)"]
    B --> E3["Rust Transpiler (--emit-rust: zero-dep Cargo project)"]
    B --> F["Tooling (fmt, lsp, test, inspect, doc/OpenAPI/Portal, mcp)"]
```

---

## 2. Cargo Workspace Crates (13 Members)

| Crate | Responsibility |
| :--- | :--- |
| **`nokymac`** *(root)* | CLI, frontend (`lexer`/`parser`/`loader` with embedded `std/*.nk`), `semantic`, `ir` + Perceus, `BytecodeVm` + reference `VirtualMachine`, C11 AOT (`c_emit`/`c_runtime`), `--emit-rust`, `fmt`, `lsp`, `migrate`, `pkg`, `docgen`, `i18n` (8 languages), and `mcp`. |
| **`nokyma-sec`** | `FsCap`/`NetCap`/`EnvCap`/`ConfigCap`, SHA-256, HMAC-SHA256, PBKDF2-HMAC-SHA256, JWT (HS256 + EdDSA), and audited `ed25519-dalek` signing/verification. *(Optional `ed25519_ct` is `EXPERIMENTAL/UNAUDITED` opt-in only.)* |
| **`nokyma-json`** | Canonical RFC 8259 JSON parser (`JsonVal`), fast unescaped slice scanner, and zero-copy `JsonTape<'a>`. |
| **`nokyma-http`** | `NetCap`-confined HTTP/1.1 server & client, `TCP_NODELAY`, `HttpKeepAliveClient`, `rustls` HTTPS client, and linear `HttpReplyHandle` (auto-500 on `Drop`). *(Optional `tls13_zerodep` is `EXPERIMENTAL/UNAUDITED` opt-in only.)* |
| **`nokyma-postgres`** | PostgreSQL v3.0 wire driver with `SSLRequest` TLS (`rustls`), `SCRAM-SHA-256`, connection pooling, and linear `PgTxHandle` (auto-`ROLLBACK` on `Drop`). |
| **`nokyma-mongodb`** | MongoDB 7 `OP_MSG` + `BSON` driver with TLS (`rustls`), `SCRAM-SHA-256` (`saslStart`/`saslContinue`), and socket pooling. |
| **`nokyma-i18n`** | Exact ISO 4217 minor-unit `Money`, CLDR plurals/numbers/dates, and RFC 4647 `Accept-Language` negotiation. |
| **`nokyma-tensor`** | Contiguous 2D `Matrix` (`f64`) with Perceus in-place reuse (`Arc::try_unwrap`) and blocked kernels. |
| **`nokyma-kv`** | Linear transactional key-value store (`KvStore` / `unique KvTx` with auto-rollback + snapshots). |
| **`nokyma-queue`** | In-memory transactional queue (`QueueCap` / `unique QueueMsg` with auto-requeue + DLQ). |
| **`nokyma-sftp`** | `NetCap` + `FsCap` confined SFTP client abstraction. |
| **`nokyma-email`** | `NetCap` + `FsCap` confined transactional email sandbox. |
| **`nokyma-rt-cabi`** | Static C ABI bridge (`libnokyma_rt_cabi.a`) linking `Money`, `i18n`, `Clock`, and AOT HTTP helpers into C11 AOT binaries when needed. |

---

## 3. Runtime Execution Boundaries (Honest Matrix)

- **Bytecode VM (`nokymac run`)**: Executes all **344 stdlib primitives** (HTTP/TLS, PostgreSQL 16, MongoDB 7, SFTP, Email, KV, Queue, closures) with indexed local slots, `Arc<BTreeMap>` COW maps, bounded Perceus trace, and optional CPU/memory quotas (`--max-steps`, `--max-alloc`). Non-JIT interpreter (`~4.1 MB` RSS).
- **C11 AOT (`nokymac build --native`)**: Compiles scalar compute (with provably-safe strength reduction and default overflow traps), `NkMap` (FxHash64 + splitmix64), native zero-copy RFC 8259 JSON, SIMD `Matrix`, and `pthreads` concurrency (with `setjmp` task isolation and `NkEnum` slab pool) into `~50 KB` hardened ELF binaries (`0.50–0.75 MB` RSS). Automatically emits non-atomic RC (`NK_SINGLE_THREADED`) and immortal `.rodata` string literals for single-threaded modules. Does **not** execute full enterprise I/O (`pg_*`, `mongo_*`, `http_respond`, closures).
- **Rust Escape Hatch (`nokymac build --emit-rust`)**: Generates clean, zero-dependency Cargo Rust projects that compile with `cargo clippy -- -D warnings`.

---

## 4. Organization Repositories

- [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) — Compiler, 12 crates, 14 embedded `std/*.nk` modules, IDE plugins (VS Code & IntelliJ), benchmarks, evals, and Versioned API Portal.
- [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) — PetShop CQRS (PostgreSQL 16 + Outbox + MongoDB 7 + JWT/RBAC) and Golden-Path showcase apps.
- [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) — Hardened 8-language Web Playground with `RLIMIT_*` (`RLIMIT_NPROC`, `RLIMIT_AS`, `RLIMIT_CPU`, `RLIMIT_FSIZE`), strict default-deny `seccomp-bpf` allowlist, and rate-limited HTTP/1.1 engine.
