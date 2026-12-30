# External Security Audit Scope & Readiness Brief (`v3.0.0`)

- **Target Release**: Nokyma `v3.0.0` (Edition 2027)
- **Audit Status**: **Pre-Audit (Ready for Independent External Review)** — No independent third-party audit has been completed yet. This document defines the exact scope, threat model, trusted computing base (TCB), and reproducible verification harness for external auditors.

---

## 1. Audit Scope (In-Scope TCB)

### 1.1 Cryptography & Supply-Chain Provenance
- **Ed25519 Package & A2A Signing**: `crates/nokyma-sec/` (backed by audited `ed25519-dalek` + `zeroize`) and `src/pkg/policy.rs` (`nokyma.policy.json` canonical AST hashing and signature verification).
- **HMAC-SHA256 Macaroons (`v2`)**: `std/a2a.nk` (`a2a_mint_macaroon`, `a2a_attenuate_caveat`, `a2a_verify_macaroon`) and `src/mcp/http_server.rs` (`verify_macaroon_json`, `--require-macaroon`, constant-time comparison).
- **TLS & Database Auth**: `crates/nokyma-http/`, `crates/nokyma-postgres/`, `crates/nokyma-mongodb/` using `rustls 0.23` (`ring`) + `webpki-roots` and `SCRAM-SHA-256`.

### 1.2 Memory Safety & Perceus Reference Counting
- **Perceus Pass**: `src/ir/perceus.rs` (linear drop placement, reuse analysis, cycle/aliasing invariants).
- **C11 AOT Runtime**: `src/codegen/c_runtime.rs` and `src/codegen/c_emit.rs` (manual `NkVal` refcounting, `NkMap` open-addressing, zero-copy JSON slice lifetime, `pthreads` channel ownership transfer).
- **WASM Linear Memory**: `src/codegen/wasm_emit.rs` (`__nk_alloc` bump allocator, `GLOBAL_MAX_MEMORY_BYTES` trap guard, `SEC_MEMORY` page ceiling).

### 1.3 Sandbox & Capability Isolation
- **Compile-Time Capability Graph**: `src/semantic/typecheck/` (ensuring zero ambient I/O without explicit capability parameters).
- **Import Path Confinement (`NK0203`)**: `src/frontend/loader.rs` (blocking absolute paths, `..` traversal, symlink escapes, and non-`.nk` imports).
- **Untrusted WASM Host Policy (`nokyma.wasm_policy.v1`)**: `src/wasm_policy.rs` (fail-closed `default_action: "deny"`, wildcard restrictions, per-op `max_calls` / `max_arg_bytes`, structured JSONL audit log).
- **Network / SSRF Guards**: `crates/nokyma-http/` (host allowlist, private IP / metadata endpoint blocking, redirect confinement).

---

## 2. Explicit Out-of-Scope Items

- Opt-in experimental Cargo features `--features zero-dep-crypto` and `--features zero-dep-tls` (disabled by default in all release binaries; explicitly marked unaudited).
- Live third-party LLM model behavior in external API evaluations (`Milestone #35`).

---

## 3. Reproducible Audit Verification Harness

External auditors can reproduce every internal security gate locally in a clean environment:

```bash
# 1. Supply-chain vulnerability scan (RustSec)
cargo audit

# 2. Full compiler, runtime, WASM policy & Edition 2027 conformance suite
cargo test --workspace --locked

# 3. 104-task Nokyma Gym (includes 20 adversarial security oracles)
cargo run --locked -- eval evals/gym/tasks.jsonl

# 4. GBNF grammar & constrained decoding adapter verification
python3 scripts/validate_gbnf.py

# 5. Documentation & manifest single-source-of-truth verification
python3 scripts/check_docs_drift.py
```

---

## 4. Security Disclosure

Until a dedicated security contact is published on the organization profile, report suspected vulnerabilities privately via GitHub Security Advisories on `nokyma-lang/nokyma`.
