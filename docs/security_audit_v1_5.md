# Nokyma v1.5 — External Security Audit & Verification Dossier (`#182`, `#183`)

> Engineering evidence and attack-surface inventory prepared for independent security review.

## 1. Security Architecture & Trust Boundaries

| Boundary | Mechanism | Enforcement Point |
| :--- | :--- | :--- |
| **Capability Zero-Trust** | No ambient I/O; explicit `FsCap`, `NetCap`, `EnvCap`, `PgCap`, `QueueCap`, `ClockCap`, `RandCap` | Compile-time (`src/semantic/typecheck/`) + runtime (`crates/nokyma-sec/`) |
| **Linear Resource Safety** | `unique` move semantics (`PgTx`, `KvTx`, `HttpReply`, `QueueMsg`) + Perceus automatic `ROLLBACK` / requeue on `Drop` | `src/semantic/typecheck/linearity.rs` + `src/ir/perceus.rs` |
| **Supply Chain & Contracts** | Ed25519-signed `nokyma.pkg.json` & `nokyma.contract.json` anchored to canonical AST SHA-256 + `nokyma.policy.json` key rotation/revocation (`trusted_keys`, `revoked_kids`) | `src/pkg/manifest.rs`, `src/pkg/contract.rs`, `src/pkg/policy.rs` |
| **Inter-Agent Auth & Delegation** | Asymmetric Ed25519 `AgentEnvelope`, Macaroon HMAC-SHA256 caveat chains (`host`, `method`, `path_prefix`, `exp_ms`, `capability`), durable `KvStore` / `PgCap` replay guard | `std/a2a.nk` |
| **OS-Level Process Sandbox** | `nokymac run --sandbox`: POSIX `setrlimit` (`CPU`/`FSIZE`/`CORE=0`/`NOFILE`), `PR_SET_NO_NEW_PRIVS`, `seccomp-BPF` denylist (`x86_64` & `aarch64`), Landlock LSM write confinement, plus mandatory `VmLimits` | `src/sandbox/mod.rs` |
| **Portable Deterministic WASM** | `nokymac build --target wasm`: pure WebAssembly 1.0 MVP binary with zero ambient imports and deterministic `__nokyma_steps` fuel trap (`unreachable`) | `src/codegen/wasm_emit.rs` |

## 2. Cryptographic Inventory

- **Signatures**: `ed25519-dalek` (RFC 8032, Wycheproof test vectors verified in `crates/nokyma-sec`).
- **MAC & Hashing**: `hmac` + `sha2` (SHA-256), constant-time comparison (`subtle` / `constant_time_eq_bytes`), secret zeroization (`zeroize`).
- **TLS**: `rustls` 1.3 default for HTTPS / PostgreSQL TLS.

## 3. Continuous Verification & Fuzzing

- **Differential Backend Parity**: `tests/p27_02_differential_backend_parity.rs` and `tests/p33_sandbox_wasm_fuzz.rs` (`BytecodeVm` vs `VirtualMachine` vs `c_aot` vs `rust_emit` vs `wasm_emit`).
- **Crash-Free Frontend Fuzzing**: Automated randomized lexer/parser/typechecker fuzzing in `tests/p33_sandbox_wasm_fuzz.rs` and weekly CI via `.github/workflows/fuzz.yml`.
- **Gate C Empirical Evaluation**: `evals/v2/` (24 tasks × 4 languages = 96 hidden-oracle suites verified in CI; live 3-model-family × 5-rep sweeps triggered via `.github/workflows/fuzz.yml` `workflow_dispatch` with provider API keys — no fabricated offline numbers).
