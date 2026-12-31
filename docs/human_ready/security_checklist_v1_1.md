> 🇬🇧 **English** | [🇪🇸 Español](security_checklist_v1_1.es.md)

# Nokyma `v0.10.0-alpha.2` — Internal Security & Engineering Evidence Checklist

> [!IMPORTANT]
> **Status: Internal Engineering Evidence (No External Audit Yet).**
> No independent third-party cryptographic, memory-safety, or penetration-testing audit has been performed yet. This document records self-managed internal engineering controls, exact covered dependencies/functions, and automated CI verification gates across `nokyma-lang/nokyma`, `nokyma-lang/nokyma-examples`, and `nokyma-lang/nokyma-playground` (updated through Phase 22 / Gate A).

## 1. Issue Triage, Hygiene & CI Gates
- **Zero open Critical (`P0`) or High (`P1`) issues** across `nokyma`, `nokyma-examples`, and `nokyma-playground`.
- **Enforced CI Hygiene & Drift Gates** (`.github/workflows/ci_and_apidocs.yml`):
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `REQUIRE_DB_TESTS=1 cargo test --workspace --locked`
  - `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`
  - Deterministic `docs/api` verification (`nokymac doc --out docs/api std`)
  - Single-source-of-truth manifest & documentation drift gate (`python3 scripts/check_docs_drift.py` against [`docs/manifest.json`](../manifest.json))

## 2. Cryptographic & Transport Controls (Covered Dependencies & Functions)
- **TLS 1.3 / 1.2 (`nokyma-http`, `nokyma-postgres`, `nokyma-mongodb`)**:
  - **Covered dependencies**: `rustls 0.23.48` (`ring 0.17.14`), `rustls-webpki 0.103.17`, `webpki-roots 0.26.11`, `rustls-pemfile 2.2.0`.
  - **Covered functions**: HTTPS client TLS handshake & RFC 6125 hostname verification (`nokyma-http`), PostgreSQL `SSLRequest` + TLS upgrade (`nokyma-postgres`), MongoDB TLS transport (`nokyma-mongodb`), all with explicit connect/read/write timeouts.
- **Database Authentication**:
  - **Covered functions**: `SCRAM-SHA-256` handshake (`saslStart` / `saslContinue` + server signature verification) in `nokyma-postgres` and `nokyma-mongodb`.
- **Ed25519 Signatures, Hashing & Zeroization (`nokyma-sec`)**:
  - **Covered dependencies**: `ed25519-dalek 2.2.0` (`verify_strict`), `zeroize 1.9.2`, `getrandom 0.2.17`.
  - **Covered functions**: `ed25519_public_from_seed`, `ed25519_sign_bytes`, `ed25519_verify_bytes`, `sha256_bytes`, `hmac_sha256_bytes`, `constant_time_eq_bytes`, `seal_envelope`, `verify_envelope`.
  - **Experimental opt-in boundary**: Optional `--features zero-dep-crypto` and `--features zero-dep-tls` modules are strictly `EXPERIMENTAL / UNAUDITED` opt-in only and are **not** enabled in default/release builds. The `tests/p17_01_ct_ed25519_wycheproof_and_dudect.rs` timing test is an informal CI smoke check for the experimental module and is **not** a formal constant-time verification or replacement for bare-metal `dudect`/`ctgrind` analysis.
- **JWT & Password Hashing (`nokyma-sec` / `std/auth.nk`)**:
  - **Covered functions**: `jwt_sign_hs256`, `jwt_verify_hs256`, `jwt_sign_eddsa`, `jwt_verify_eddsa` (fail-closed exact `alg` match and numeric `exp > 0`), `pbkdf2_hash_password`, `pbkdf2_verify_password` (PBKDF2-HMAC-SHA256 defaulting to OWASP ≥600,000 iterations with DoS cap).
- **HTTP Header Injection Prevention**:
  - **Covered functions**: Centralized CRLF/NUL-rejecting HTTP/1.1 request builder in `nokyma-http` (`tests/p14_02_rustls_and_crlf.rs`).

## 3. Compiler, Type Soundness & Native AOT Hardening (Internal Evidence)
- **Type & Linearity Soundness (`tests/p14_01_typed_fn_and_soundness.rs`, `tests/p20_hygiene_gaps_and_parity.rs`)**: First-class `Fn(T1, ...) -> R` signatures, user-defined generic ADTs (`type Res[T] = Ok(T) | Err(String)`), `unique` capture ban in multi-call closures, `borrow` ban across `spawn`.
- **Import Sandbox (`NK0203`, `src/frontend/loader.rs`)**: Relative `import` paths strictly confined to project root / policy dependencies; 14 embedded `std/*.nk` modules compiled into standalone binaries.
- **C11 AOT Memory, Task Isolation & UB Hardening (`tests/p14_04_*`, `tests/p14_06_*`, `tests/p20_*`)**:
  - Zero signed `i64` overflow UB or `INT64_MIN / -1` SIGFPE (`__builtin_*_overflow` enabled by default).
  - Real `setjmp(nk_task_jmp)` task isolation activated in AOT `pthread` trampolines, propagating contract and arithmetic traps cleanly to `sync`.
  - Portable hardening flags: `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE`.
  - Verified under **ASan/UBSan** and **TSan** in CI + VM-vs-Bytecode-vs-AOT differential testing.
- **VM HTTP Worker Contract Isolation (`tests/p14_05_http_worker_contract_isolation.rs`)**: HTTP worker tasks isolate contract failures so Perceus `Drop` runs `ROLLBACK` + auto-500 without crashing the server loop.

## 4. Playground & Supply-Chain Controls
- **Kernel-Level Sandbox & HTTP Hardening (`nokyma-playground`, `THREAT_MODEL.md`, `src/isolation.rs`, `src/sandbox.rs`, `src/http.rs`)**:
  - **Covered functions**: Uniform `IsolationProfile::UntrustedJob` applied to **both** VM (`run`) and AOT (`native`) jobs; fail-closed `apply_kernel_rlimits` (`RLIMIT_CPU`, `RLIMIT_AS`, `RLIMIT_FSIZE`, `RLIMIT_NOFILE=64`) and platform refusal on non-Linux-x86_64; post-startup `execve` closed via trusted `execveat(EXEC_FD=250, AT_EMPTY_PATH)` + `O_CLOEXEC` + `apply_seccomp_untrusted_filter` (default-deny `EPERM`); `openat` host-escape closed via unprivileged Linux namespaces (`CLONE_NEWUSER|NEWNS|NEWNET|NEWPID`) with minimal read-only `pivot_root` rootfs and/or Landlock LSM (fail-closed if neither succeeds) plus optional per-job cgroup v2 `pids.max`; true per-read remaining `REQUEST_DEADLINE` (`408`), strict RFC 9112 `Transfer-Encoding`/trailers, and hard-bounded LRU+TTL `IpRateLimiter`, verified by automated red-team tests (`tests/redteam_phase23.rs`; `native` disabled by default).
- **Supply-Chain Pinning (`nokyma-examples`, `nokyma-playground`)**: All Dockerfiles and CI workflows download version-pinned `nokymac v1.1.0` release tarballs verified with `sha256sum -c`; PetShop defaults `NOKYMA_STAGE` fail-closed to `prod` and commits PostgreSQL outbox claims before remote MongoDB I/O.

## 5. Empirical Evidence & Enterprise Escape-Hatch
- **60-Task Enterprise LLM Evaluation Harness**: [`evals/RESULTS.md`](../../evals/RESULTS.md) + `evals/run_eval.py` (60/60 reference baselines verified in CI; explicitly distinguished from live multi-LLM `pass@1` runs, which are expanded in Phase 25 / Gate C).
- **Reproducible Multi-Language Benchmarks**: [`docs/human_ready/benchmarks.md`](benchmarks.md) with isolated `/usr/bin/time -f '%M'` RSS measurements and explicit AOT vs. VM boundaries.
- **Zero-Lock-In Escape-Hatch**: `nokymac build --emit-rust` (`tests/p16_05_emit_rust.rs`, `tests/p20_hygiene_gaps_and_parity.rs`) emitting standalone zero-dependency Cargo projects verified with `cargo clippy --all-targets -- -D warnings`.
