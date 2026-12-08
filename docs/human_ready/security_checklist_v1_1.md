# Nokyma `v1.1.0` — External Security Checklist & Verified Release Gate

This checklist records the verified engineering and security gates satisfied for the **`v1.1.0`** release across `nokyma-lang/nokyma`, `nokyma-lang/nokyma-examples`, and `nokyma-lang/nokyma-playground`.

## 1. Issue Triage & Severity Gate
- **Zero open Critical (`P0`) or High (`P1`) issues** across all 3 repositories (`nokyma`, `nokyma-examples`, `nokyma-playground`).
- All 24 issues across Phases 13, 14, 15, and 16 are closed and verified by CI.

## 2. Cryptographic & Transport Security Gate
- **TLS 1.3 / 1.2 (`nokyma-http`, `nokyma-postgres`, `nokyma-mongodb`)**: In-process audited `rustls 0.23` (`ring`) + `webpki-roots` + `rustls-pemfile` with strict RFC 6125 hostname verification and explicit connect/read/write timeouts (zero `openssl s_client` shell-outs).
- **Ed25519 & Zeroization (`nokyma-sec`)**: Audited constant-time `ed25519-dalek` (`verify_strict`), `zeroize` key wiping, CSPRNG via `getrandom`.
- **JWT & Password Hashing (`nokyma-sec` / `std/auth.nk`)**: Fail-closed HS256/EdDSA verification requiring exact `alg` match and numeric `exp > 0`; PBKDF2-HMAC-SHA256 defaulting to OWASP ≥600,000 iterations with DoS cap.
- **HTTP Header Injection Prevention**: Centralized CRLF/NUL-rejecting HTTP/1.1 request builder (`tests/p14_02_rustls_and_crlf.rs`).

## 3. Compiler, Type Soundness & Native AOT Hardening Gate
- **Type & Linearity Soundness (`tests/p14_01_typed_fn_and_soundness.rs`)**: First-class `Fn(T1, ...) -> R` signatures, zero `Unknown` wildcard hole on closure calls, `unique` capture ban in multi-call closures, `borrow` ban across `spawn`.
- **Import Sandbox (`13.1`)**: Relative `import` paths strictly confined to project root / policy dependencies; embedded `std/*.nk` fallback inside standalone binaries.
- **C11 AOT Memory & UB Hardening (`tests/p14_04_aot_hardening_and_hashmap.rs`, `tests/p14_06_differential_vm_vs_aot.rs`)**:
  - Zero signed `i64` overflow UB or `INT64_MIN / -1` SIGFPE (`__builtin_*_overflow` + ISO C11 `_Generic`).
  - `O(1)` FNV-1a open-addressing `NkMap` + atomic `ACQUIRE` COW.
  - Portable security flags: `-fstack-protector-strong -D_FORTIFY_SOURCE=2 -fPIE` (opt-in `NOKYMA_NATIVE_CPU=1`).
  - Verified under **ASan/UBSan** and **TSan** in CI + VM-vs-Bytecode-vs-AOT differential testing + deterministic lexer/parser fuzzing.
- **Task-Scoped Contract Isolation (`tests/p14_05_http_worker_contract_isolation.rs`)**: HTTP worker tasks isolate contract failures so Perceus `Drop` runs `ROLLBACK` + auto-500 without crashing the server loop.

## 4. Playground & Supply-Chain Isolation Gate
- **Kernel-Level Sandbox (`nokyma-playground`, `src/isolation.rs` + `sandbox/nsjail.cfg`)**: Linux `setrlimit` (`RLIMIT_CPU`, `RLIMIT_AS`, `RLIMIT_FSIZE`, `RLIMIT_NOFILE`), `PR_SET_NO_NEW_PRIVS`, and `x86_64` `seccomp-bpf` filter blocking network egress, fork bombs, and privileged syscalls with `EPERM`, verified by red-team kernel tests.
- **Supply-Chain Pinning (`nokyma-examples`, `nokyma-playground`)**: All Dockerfiles and CI workflows download version-pinned `nokymac` release tarballs verified with `sha256sum -c`.

## 5. Empirical Evidence & Enterprise Escape-Hatch Gate
- **60-Task Enterprise LLM Evaluation Suite**: [`evals/RESULTS.md`](../../evals/RESULTS.md) + `evals/run_eval.py` (60/60 reference tasks verified in CI; failure-first [`llms.txt`](../../llms.txt) + [`system_prompt_compact.md`](../ai_ready/system_prompt_compact.md) verified by `tests/p16_03_failure_first_llms_txt.rs`).
- **Reproducible Multi-Language Benchmarks**: [`docs/human_ready/benchmarks.md`](benchmarks.md) comparing Nokyma AOT & VM against C, Rust, Go, and Python with exact hardware specs and RSS.
- **Zero-Lock-In Escape-Hatch**: `nokymac build --emit-rust` (`tests/p16_05_emit_rust.rs`) emitting standalone zero-dependency Cargo projects verified with `cargo build`, `cargo clippy --all-targets -- -D warnings`, and `cargo run`.
