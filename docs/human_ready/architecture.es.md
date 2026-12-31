> [🇬🇧 English](architecture.md) | 🇪🇸 **Español**

# Arquitectura del Compilador, Cargo Workspace, Backend AOT y Registro Firmado (`v0.10.0-alpha.2`)

`nokymac` está organizado como un **Cargo Workspace de 13 miembros** (compilador raíz `nokymac` + **doce crates de soporte modulares** bajo [`crates/`](../../crates/README.md)), con dependencias auditadas de producción para criptografía (`ed25519-dalek` + `zeroize`) y TLS (`rustls 0.23` + `ring` + `webpki-roots`).

---

## 1. Pipeline Completo de Compilación y Ejecución

```mermaid
flowchart LR
    A["Código .nk + std/*.nk"] --> B["frontend (lexer, parser, loader confinado NK0203)"]
    B --> C["semantic (TypeChecker, ADTs Genéricos, Linealidad, Capturas, Contratos)"]
    C --> D["ir (Lowering + Pase Perceus Dup/Drop/Move)"]
    D --> E1["BytecodeVm (run: 344 primitivas enterprise I/O, ~4 MB RSS)"]
    D --> E2["AOT C11 (--native: -O3, FxHash64, JSON Zero-Copy, pthreads + setjmp, ~0.5 MB RSS)"]
    B --> E3["Transpilador Rust (--emit-rust: proyecto Cargo sin dependencias)"]
    B --> F["Herramientas (fmt, lsp, test, inspect, doc/OpenAPI/Portal, mcp)"]
```

---

## 2. Crates del Cargo Workspace (13 Miembros)

| Crate | Responsabilidad |
| :--- | :--- |
| **`nokymac`** *(raíz)* | CLI, frontend (`lexer`/`parser`/`loader` con `std/*.nk` embebidos), `semantic`, `ir` + Perceus, `BytecodeVm` + `VirtualMachine` de referencia, AOT C11 (`c_emit`/`c_runtime`), `--emit-rust`, `fmt`, `lsp`, `migrate`, `pkg`, `docgen`, `i18n` (8 idiomas) y `mcp`. |
| **`nokyma-sec`** | `FsCap`/`NetCap`/`EnvCap`/`ConfigCap`, SHA-256, HMAC-SHA256, PBKDF2-HMAC-SHA256, JWT (HS256 + EdDSA) y firma/verificación Ed25519 auditada con `ed25519-dalek`. *(El módulo opcional `ed25519_ct` es `EXPERIMENTAL/UNAUDITED` solo opt-in.)* |
| **`nokyma-json`** | Parser JSON RFC 8259 canónico (`JsonVal`), escáner rápido sin escapes y cinta zero-copy `JsonTape<'a>`. |
| **`nokyma-http`** | Servidor y cliente HTTP/1.1 confinados por `NetCap`, `TCP_NODELAY`, `HttpKeepAliveClient`, cliente HTTPS `rustls` y `HttpReplyHandle` lineal (HTTP 500 automático en `Drop`). *(El módulo opcional `tls13_zerodep` es `EXPERIMENTAL/UNAUDITED` solo opt-in.)* |
| **`nokyma-postgres`** | Driver PostgreSQL v3.0 con TLS `SSLRequest` (`rustls`), `SCRAM-SHA-256`, pool de conexiones y `PgTxHandle` lineal (`ROLLBACK` automático en `Drop`). |
| **`nokyma-mongodb`** | Driver MongoDB 7 `OP_MSG` + `BSON` con TLS (`rustls`), `SCRAM-SHA-256` (`saslStart`/`saslContinue`) y pool de sockets. |
| **`nokyma-i18n`** | Tipo monetario exacto `Money` ISO 4217, plurales/números/fechas CLDR y negociación RFC 4647 `Accept-Language`. |
| **`nokyma-tensor`** | `Matrix` 2D contigua (`f64`) con reutilización *in-place* Perceus (`Arc::try_unwrap`) y kernels por bloques. |
| **`nokyma-kv`** | Almacén clave-valor transaccional lineal (`KvStore` / `unique KvTx` con rollback automático + snapshots). |
| **`nokyma-queue`** | Cola transaccional en memoria (`QueueCap` / `unique QueueMsg` con reencolado automático + DLQ). |
| **`nokyma-sftp`** | Abstracción de cliente SFTP confinada por `NetCap` + `FsCap`. |
| **`nokyma-email`** | Sandbox de correo transaccional confinado por `NetCap` + `FsCap`. |
| **`nokyma-rt-cabi`** | Puente estático C ABI (`libnokyma_rt_cabi.a`) que enlaza `Money`, `i18n`, `Clock` y helpers HTTP AOT en binarios C11 cuando se requieren. |

---

## 3. Fronteras Honestas de Ejecución

- **Bytecode VM (`nokymac run`)**: Ejecuta las **344 primitivas stdlib** (HTTP/TLS, PostgreSQL 16, MongoDB 7, SFTP, Email, KV, Queue, closures) con slots locales indexados, mapas COW `Arc<BTreeMap>`, trazado Perceus acotado y cuotas deterministas (`--max-steps`, `--max-alloc`). Intérprete sin JIT (`~4.1 MB` RSS).
- **AOT C11 (`nokymac build --native`)**: Compila cómputo escalar (con *strength reduction* probada y trampas de overflow por defecto), `NkMap` (FxHash64 + splitmix64), JSON zero-copy RFC 8259 nativo, `Matrix` SIMD y concurrencia `pthreads` (con aislamiento `setjmp` por tarea y pool slab `NkEnum`) a ELFs endurecidos de `~50 KB` (`0.50–0.75 MB` RSS). Emite automáticamente RC no-atómico (`NK_SINGLE_THREADED`) y literales inmortales en `.rodata` en módulos single-thread. **No** ejecuta la E/S enterprise completa (`pg_*`, `mongo_*`, `http_respond`, closures).
- **Vía de Escape a Rust (`nokymac build --emit-rust`)**: Genera proyectos Cargo Rust limpios sin dependencias externas que superan `cargo clippy -- -D warnings`.

---

## 4. Repositorios de la Organización

- [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) — Compilador y doce crates de soporte (13 miembros del workspace), 14 módulos embebidos `std/*.nk`, plugins IDE (VS Code e IntelliJ), benchmarks, evals y Portal API Versionado.
- [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) — PetShop CQRS (PostgreSQL 16 + Outbox + MongoDB 7 + JWT/RBAC) y ejemplos Golden-Path.
- [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) — Playground Web endurecido en 8 idiomas con `RLIMIT_*` (`RLIMIT_NPROC`, `RLIMIT_AS`, `RLIMIT_CPU`, `RLIMIT_FSIZE`), lista blanca estricta `seccomp-bpf` (default-deny `EPERM`) y motor HTTP/1.1 con rate limiting.
