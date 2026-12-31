# Security Model & Honest Boundaries (`v0.9.0-alpha.2`)

> [!CAUTION]
> **Active Security Advisory (Pre-1.0 · NOT Production-Ready):**
> Phase 61 (`v0.9.0-alpha.2`) closed **P0-1** ([#253](https://github.com/nokyma-lang/nokyma/issues/253)) and **P0-2** ([#254](https://github.com/nokyma-lang/nokyma/issues/254)), shipped `nokymac perms` ([#255](https://github.com/nokyma-lang/nokyma/issues/255)), and added the permanent adversarial suite `tests/redteam_soundness.rs` ([#256](https://github.com/nokyma-lang/nokyma/issues/256)). Do **not** deploy Nokyma in production until **Gate 1 (`v0.9.0`)** closes the remaining protocol/HTTP blockers below and an independent external security audit is completed.

---

## Gate 1 Critical Defects Tracker

| ID | Issue | Status | Summary / Target Fix |
| :--- | :---: | :---: | :--- |
| **P0-1** | [#253](https://github.com/nokyma-lang/nokyma/issues/253) | ✅ **Closed (`v0.9.0-alpha.2`)** | Eliminated ambient capability constructors (`fs_sandbox`, `net_sandbox`, `env_sandbox`, `clock_system`, `rand_system`, `stdio_cap`); root capabilities enter **only** via `fn main(...)` host flags (`--allow-*`); `run --sandbox` rejects `--allow-*` and clears host env vars; `nokyma_run` is fail-closed pure-only; empty `allow_caps = []` in signed packages is fail-closed; `inspect` attributes capabilities per-function & transitively. Verified by `tests/redteam_soundness.rs` ([#256](https://github.com/nokyma-lang/nokyma/issues/256)). |
| **P0-2** | [#254](https://github.com/nokyma-lang/nokyma/issues/254) | ✅ **Closed (`v0.9.0-alpha.2`)** | Enforced definite-return analysis across all control-flow paths for non-`Unit` functions in `TypeChecker`, verified with 160-case deterministic return-soundness fuzzing in `tests/redteam_soundness.rs`. |
| **P0-3** | [#257](https://github.com/nokyma-lang/nokyma/issues/257) | 🚧 **Open (Phase 62)** | MCP `tools/list` emits `$ref` for structs without `$defs` and marks default parameters as `required`. Target: emit complete `$defs` and treat defaulted parameters as optional. |
| **P0-4** | [#258](https://github.com/nokyma-lang/nokyma/issues/258) | 🚧 **Open (Phase 62)** | MCP (`2025-03-26` / `2024-11-05`) and A2A (`0.2.1`) lag behind MCP `2026-07-28` and A2A `1.0`. Target: unify `mcp` + `mcp-serve` to `2026-07-28` and upgrade A2A to `1.0`. |
| **P1-5** | [#259](https://github.com/nokyma-lang/nokyma/issues/259) | 🚧 **Open (Phase 62)** | `--http :8088` binds `0.0.0.0` by default with `Access-Control-Allow-Origin: *`. Target: bind `127.0.0.1` by default, validate `Origin`, remove wildcard CORS, require auth for external bind. |

---

## Target Security Architecture (Compile-Time vs. Runtime)

| Property | Target Enforcement | Current Status (`v0.9.0-alpha.2`) |
| :--- | :--- | :--- |
| **Root-only capabilities** | Compile time (`TypeChecker`, `nokymac perms`) + CLI host flags | ✅ **Enforced (`v0.9.0-alpha.2`, red-teamed in CI); pending external audit** |
| **Return-path soundness** | Compile time (`TypeChecker`) | ✅ **Enforced (`v0.9.0-alpha.2`, fuzzed in CI); pending external audit** |
| **Linear resource ownership (`unique`)** | Compile time + Runtime (`PERCEUS_DROP`) | Implemented internally; pending external audit |
| **Import path confinement (`NK0203`)** | Compile time (`frontend::loader`) | Implemented internally; pending external audit |
| **Refinements & contracts (`where`, `requires`, `ensures`)** | Runtime assertions + JSON Schema | Validated at runtime (not SMT-proved); MCP struct `$defs` tracked in [#257](https://github.com/nokyma-lang/nokyma/issues/257) |
| **WASM untrusted plugins (`nokyma.wasm_policy.v1`)** | Compile time + Runtime (`wasm-policy run`) | Policy & budgets implemented; full Gate 2 executor + external audit tracked in [#265](https://github.com/nokyma-lang/nokyma/issues/265) & [#268](https://github.com/nokyma-lang/nokyma/issues/268) |

---

## Independent External Audit Plan (Gate 2)

Tracked in [#268](https://github.com/nokyma-lang/nokyma/issues/268) and scoped in [External Security Audit Scope Brief](https://github.com/nokyma-lang/nokyma/blob/main/docs/spec/external-security-audit-scope.md). Until closed, all security claims remain internal engineering evidence only.
