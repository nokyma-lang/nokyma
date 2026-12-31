# Security Model & Honest Boundaries (`v0.9.0-alpha.1`)

> [!CAUTION]
> **Active Security Advisory (Pre-1.0 · NOT Production-Ready):**
> Do **not** rely on Nokyma to isolate untrusted or agent-generated code until **Gate 1 (`v0.9.0`)** closes the reproduced P0 defects below and an independent external security audit is completed.

---

## Open Critical Defects Being Fixed in Gate 1

| ID | Issue | Reproduced Behavior | Target Fix |
| :--- | :---: | :--- | :--- |
| **P0-1** | [#253](https://github.com/nokyma-lang/nokyma/issues/253) | Any function can currently mint ambient capabilities (`fs_sandbox("/")`, `env_sandbox([...])`), bypassing zero-ambient-authority; `run --sandbox` still permits env reads; empty `allow_caps` in signed packages enforces no ceiling. | Eliminate ambient constructors; root capabilities enter **only** via `main` parameters granted by host policy; fail-closed empty `allow_caps`; add adversarial test per capability in `tests/redteam_soundness.rs` ([#256](https://github.com/nokyma-lang/nokyma/issues/256)). |
| **P0-2** | [#254](https://github.com/nokyma-lang/nokyma/issues/254) | `fn f(x: Int) -> String { if x > 0 { return "pos" } }` passes `check` and returns `()` where `String` is promised (VM & AOT). | Enforce definite-return analysis across all control-flow paths + typechecker fuzzing. |
| **P0-3** | [#257](https://github.com/nokyma-lang/nokyma/issues/257) | MCP `tools/list` emits `$ref` for structs without `$defs` and marks default parameters as `required`. | Emit complete `$defs` and treat defaulted parameters as optional. |
| **P0-4** | [#258](https://github.com/nokyma-lang/nokyma/issues/258) | MCP (`2025-03-26` / `2024-11-05`) and A2A (`0.2.1`) lag behind MCP `2026-07-28` and A2A `1.0`. | Unify MCP stack (`mcp` + `mcp-serve`) to `2026-07-28` and upgrade A2A to `1.0`. |
| **P1-5** | [#259](https://github.com/nokyma-lang/nokyma/issues/259) | `--http :8088` binds `0.0.0.0` by default with `Access-Control-Allow-Origin: *`. | Bind `127.0.0.1` by default, validate `Origin`, remove wildcard CORS, require auth for external bind. |

---

## Target Security Architecture (Compile-Time vs. Runtime)

| Property | Target Enforcement | Current Status (`v0.9.0-alpha.1`) |
| :--- | :--- | :--- |
| **Root-only capabilities** | Compile time (`TypeChecker`, `nokymac perms`) | ⚠️ **Blocked by P0-1 ([#253](https://github.com/nokyma-lang/nokyma/issues/253))** |
| **Return-path soundness** | Compile time (`TypeChecker`) | ⚠️ **Blocked by P0-2 ([#254](https://github.com/nokyma-lang/nokyma/issues/254))** |
| **Linear resource ownership (`unique`)** | Compile time + Runtime (`PERCEUS_DROP`) | Implemented internally; pending external audit |
| **Import path confinement (`NK0203`)** | Compile time (`frontend::loader`) | Implemented internally; pending external audit |
| **Refinements & contracts (`where`, `requires`, `ensures`)** | Runtime assertions + JSON Schema | Validated at runtime (not SMT-proved); MCP struct `$defs` tracked in [#257](https://github.com/nokyma-lang/nokyma/issues/257) |
| **WASM untrusted plugins (`nokyma.wasm_policy.v1`)** | Compile time + Runtime (`wasm-policy run`) | Policy & budgets implemented; full Gate 2 executor + external audit tracked in [#265](https://github.com/nokyma-lang/nokyma/issues/265) & [#268](https://github.com/nokyma-lang/nokyma/issues/268) |

---

## Independent External Audit Plan (Gate 2)

Tracked in [#268](https://github.com/nokyma-lang/nokyma/issues/268) and scoped in [External Security Audit Scope Brief](https://github.com/nokyma-lang/nokyma/blob/main/docs/spec/external-security-audit-scope.md). Until closed, all security claims remain internal engineering evidence only.
