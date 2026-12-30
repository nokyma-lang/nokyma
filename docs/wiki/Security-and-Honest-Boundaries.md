# Security Model & Honest Boundaries

> [!WARNING]
> **Pre-External Audit Notice (`v3.0.0`):** Nokyma `v3.0.0` includes extensive internal engineering verification (conformance tests, ASan/UBSan/TSan differential tests, fuzzing, and 20 adversarial security oracles in Nokyma Gym). However, it has **not** yet completed an independent third-party security or cryptographic audit. Passing internal tests is not a substitute for external review.

---

## Compile-Time vs. Runtime Guarantees

Nokyma separates what is statically proven by the compiler from what is enforced dynamically at runtime:

| Property | Enforced At | Honest Boundaries |
| :--- | :--- | :--- |
| **Capability typing (`FsCap`, `NetCap`, `PgCap`, `MongoCap`, `EnvCap`, `ClockCap`)** | **Compile time** (`TypeChecker`, `inspect`) | Functions cannot invoke I/O primitives without receiving the capability parameter. Zero ambient authority by default. |
| **Linear resource ownership (`unique` + Perceus)** | **Compile time** (use-after-move) + **Runtime** (`PERCEUS_DROP`) | Prevents use-after-move on `PgTx`, `KvTx`, `HttpReply`, `QueueMsg`. Unconsumed handles trigger automatic `ROLLBACK` / HTTP `500` / requeue on scope exit. |
| **Import path confinement (`NK0203`)** | **Compile time** (`frontend::loader`) | Confines `import` to project root, `std/`, and declared `nokyma.policy.json` dependencies (blocks `/abs`, `..`, non-`.nk`). |
| **Refinements & contracts (`where`, `requires`, `ensures`)** | **Runtime** (IR assertions, `json_decode[T]`, MCP/A2A) + **Static** JSON Schema/OpenAPI | Validated on entry/exit, struct construction, and protocol boundaries—**not** statically proved by an SMT solver. |
| **Package provenance (`Ed25519`)** | **Compile time** (`pkg verify`) | AST-anchored signatures using audited `ed25519-dalek` + `zeroize` by default. *(Opt-in `--features zero-dep-crypto` is unaudited.)* |
| **TLS, PostgreSQL & MongoDB Auth** | **Runtime** (`nokymac run`) | Audited `rustls 0.23` (`ring`) + `webpki-roots`, PG `SSLRequest` + `SCRAM-SHA-256`, MongoDB TLS + `SCRAM-SHA-256`. *(Opt-in `--features zero-dep-tls` is unaudited.)* |
| **WASM untrusted plugins (`nokyma.wasm_policy.v1`)** | **Compile time** (`build --wasm-policy`) + **Runtime** (`wasm-policy run`) | Fail-closed capability approval, structured JSONL audit log, unified `max_steps` + `max_memory_bytes` budgets, zero `W^X` runtime JIT surface. |

---

## Planned Independent Security Audit Scope

Our highest enterprise-trust priority is completing an independent external audit covering:
1. **Perceus memory management & linear ownership** (VM & C11 AOT runtime).
2. **Object-capability enforcement & import confinement**.
3. **Cryptography, TLS & Macaroon authentication**.
4. **MCP & A2A protocol boundaries** (replay protection, SSRF guards, payload decoding).
5. **WebAssembly sandbox isolation & resource budgets**.
6. **Package supply-chain verification (`Ed25519` provenance)**.

Full audit scope document:
- [External Security Audit Scope Brief](https://github.com/nokyma-lang/nokyma/blob/main/docs/spec/external-security-audit-scope.md)
- [Internal Engineering Security Evidence Checklist](https://github.com/nokyma-lang/nokyma/blob/main/docs/human_ready/security_checklist_v1_1.md)
