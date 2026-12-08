> 🇬🇧 **English** | [🇪🇸 Español](security_checklist_v1_1.es.md)

# Nokyma `v1.1.0+` — External Security Checklist & Verified Release Gate

This checklist records the verified engineering and security gates satisfied across `nokyma-lang/nokyma`, `nokyma-lang/nokyma-examples`, and `nokyma-lang/nokyma-playground` (updated through Phase 20).

## 1. Issue Triage, Hygiene & CI Gate
- **Zero open Critical (`P0`) or High (`P1`) issues** across all 3 repositories (`nokyma`, `nokyma-examples`, `nokyma-playground`).
- **Enforced CI Hygiene Gates** (`.github/workflows/ci_and_apidocs.yml`): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `REQUIRE_DB_TESTS=1 cargo test --workspace --locked`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`, and deterministic `docs/api` verification.

## 2. Cryptographic & Transport Security Gate
- **TLS 1.3 / 1.2 (`nokyma-http`, `nokyma-postgres`, `nokyma-mongodb`)**: In-process audited `rustls 0.23` (`ring`) + `webpki-roots` + `rustls-pemfile` with strict RFC 6125 hostname verification and explicit connect/read/write timeouts.
- **Database Authentication**: `SCRAM-SHA-256` implemented in both `nokyma-postgres` and `nokyma-mongodb` (`saslStart` / `saslContinue` + server signature verification).
- **Ed25519 & Zeroization (`nokyma-sec`)**: Audited constant-time `ed25519-dalek` (`verify_strict`), `zeroize` key wiping, CSPRNG via `getrandom`. *(Optional `--features zero-dep-crypto` / `--features zero-dep-tls` modules are strictly `EXPERIMENTAL / UNAUDITED` opt-in only.)*
- **JWT & Password Hashing (`nokyma-sec` / `std/auth.nk`)**: Fail-closed HS256/EdDSA verification requiring exact `alg` match and numeric `exp > 0`; PBKDF2-HMAC-SHA256 defaulting to OWASP ≥600,000 iterations with DoS cap.
- **HTTP Header Injection Prevention**: Centralized CRLF/NUL-rejecting HTTP/1.1 request builder (`tests/p14_02_rustls_and_crlf.rs`).

## 3. Compiler, Type Soundness & Native AOT Hardening Gate
- **Type & Linearity Soundness (`tests/p14_01_typed_fn_and_soundness.rs`, `tests/p20_hygiene_gaps_and_parity.rs`)**: First-class `Fn(T1, ...) -> R` signatures, user-defined generic ADTs (`type Res[T] = Ok(T) | Err(String)`), `unique` capture ban in multi-call closures, `borrow` ban across `spawn`.
- **Import Sandbox (`NK0203`)**: Relative `import` paths strictly confined to project root / policy dependencies; embedded `std/*.nk` fallback inside standalone binaries.
- **C11 AOT Memory, Task Isolation & UB Hardening (`tests/p14_04_*`, `tests/p14_06_*`, `tests/p20_*`)**:
  - Zero signed `i64` overflow UB or `INT64_MIN / -1` SIGFPE (`__builtin_*_overflow` enabled by default).
  - Real `setjmp(nk_task_jmp)` task isolation activated in AOT `pthread` trampolines, propagating contract and arithmetic traps cleanly to `sync`.
  - Portable security flags: `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE`.
  - Verified under **ASan/UBSan** and **TSan** in CI + VM-vs-Bytecode-vs-AOT differential testing.
- **VM HTTP Worker Contract Isolation (`tests/p14_05_http_worker_contract_isolation.rs`)**: HTTP worker tasks isolate contract failures so Perceus `Drop` runs `ROLLBACK` + auto-500 without crashing the server loop.

## 4. Playground & Supply-Chain Isolation Gate
- **Kernel-Level Sandbox (`nokyma-playground`, `src/isolation.rs`)**: Linux `setrlimit` (`RLIMIT_CPU`, `RLIMIT_AS`, `RLIMIT_FSIZE`, `RLIMIT_NOFILE`, `RLIMIT_NPROC`), `PR_SET_NO_NEW_PRIVS`, and strict **default-deny `EPERM` `seccomp-bpf` allowlist**, verified by red-team kernel tests (`native` disabled by default; dead `nsjail.cfg` removed from image).
- **Supply-Chain Pinning (`nokyma-examples`, `nokyma-playground`)**: All Dockerfiles and CI workflows download version-pinned `nokymac` release tarballs verified with `sha256sum -c`; PetShop defaults `NOKYMA_STAGE` fail-closed to `prod` and commits PostgreSQL outbox claims before remote MongoDB I/O.

## 5. Empirical Evidence & Enterprise Escape-Hatch Gate
- **60-Task Enterprise LLM Evaluation Harness**: [`evals/RESULTS.md`](../../evals/RESULTS.md) + `evals/run_eval.py` (60/60 reference baselines verified in CI; explicitly distinguished from live multi-LLM `pass@1` runs).
- **Reproducible Multi-Language Benchmarks**: [`docs/human_ready/benchmarks.md`](benchmarks.md) with isolated `/usr/bin/time -f '%M'` RSS measurements and honest AOT vs. VM boundaries.
- **Zero-Lock-In Escape-Hatch**: `nokymac build --emit-rust` (`tests/p16_05_emit_rust.rs`, `tests/p20_hygiene_gaps_and_parity.rs`) emitting standalone zero-dependency Cargo projects verified with `cargo clippy --all-targets -- -D warnings`.
