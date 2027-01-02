# Security Model & Honest Boundaries (`v0.10.0-beta.4`)

> [!CAUTION]
> **Active Pre-1.0 Advisory (NOT Production-Ready):**
> [Current P0 work](https://github.com/nokyma-lang/nokyma/milestone/70). Phases 61–62 (`v0.9.0-alpha.2`–`v0.10.0-beta.4`) closed all reproduced critical defects (**P0-1**–**P0-4** and **P1-5**) and verified them in the permanent adversarial suite `tests/redteam_soundness.rs` (13 tests in CI). Do **not** deploy Nokyma in production until Gate 1 exit (live multi-model benchmark) and an independent external security audit (Gate 2, [#268](https://github.com/nokyma-lang/nokyma/issues/268)) are completed.

---

## Gate 1 Critical Defects Tracker (All P0s Closed ✅)

| ID | Issue | Status | Verified Fix |
| :--- | :---: | :---: | :--- |
| **P0-1** | [#253](https://github.com/nokyma-lang/nokyma/issues/253) | ✅ **Closed (`v0.9.0-alpha.2`)** | Eliminated ambient capability constructors (`fs_sandbox`, `net_sandbox`, `env_sandbox`, `clock_system`, `rand_system`, `stdio_cap`); root capabilities enter **only** via `fn main(...)` host flags (`--allow-*`); `run --sandbox` rejects `--allow-*` and clears host env vars; `nokyma_run` is fail-closed pure-only; empty `allow_caps = []` in signed packages is fail-closed; `inspect` attributes capabilities per-function & transitively. |
| **P0-2** | [#254](https://github.com/nokyma-lang/nokyma/issues/254) | ✅ **Closed (`v0.9.0-alpha.2`)** | Enforced definite-return analysis across all control-flow paths for non-`Unit` functions in `TypeChecker`, verified with 160-case deterministic return-soundness fuzzing in `tests/redteam_soundness.rs`. |
| **P0-3** | [#257](https://github.com/nokyma-lang/nokyma/issues/257) | ✅ **Closed (`v0.10.0-beta.4`)** | MCP `tools/list` emits complete transitive `$defs` (with field `where` constraints and refined type aliases) and omits defaulted parameters from `required` while applying default values at runtime in `tools/call`. |
| **P0-4** | [#258](https://github.com/nokyma-lang/nokyma/issues/258) | ✅ **Closed (`v0.10.0-beta.4`)** | Consolidated `nokymac mcp` and `nokymac mcp-serve` onto a single MCP `2026-07-28` engine (`src/mcp/protocol.rs`, `server/discover`, stateless mode + version negotiation); upgraded A2A to `1.0` (`/.well-known/agent-card.json`, `POST /a2a` `SendMessage`/`GetTask`/`CancelTask`). |
| **P1-5** | [#259](https://github.com/nokyma-lang/nokyma/issues/259) | ✅ **Closed (`v0.10.0-beta.4`)** | `--http :PORT` binds `127.0.0.1` by default; non-loopback binds fail closed without `--allow-public-bind` + `--auth-key`; removed `Access-Control-Allow-Origin: *`; enforced fail-closed `Origin` allowlist validation (`403 origin_not_allowed` before tool execution). |

---

## Target Security Architecture (Compile-Time vs. Runtime)

| Property | Target Enforcement | Current Status (`v0.10.0-beta.4`) |
| :--- | :--- | :--- |
| **Root-only capabilities** | Compile time (`TypeChecker`, `nokymac perms`) + CLI host flags | ✅ **Enforced (`v0.9.0-alpha.2`, red-teamed in CI); pending external audit** |
| **Return-path soundness** | Compile time (`TypeChecker`) | ✅ **Enforced (`v0.9.0-alpha.2`, fuzzed in CI); pending external audit** |
| **MCP `2026-07-28` / A2A `1.0` + Closed HTTP** | Unified protocol engine + loopback bind + `Origin` guard | ✅ **Enforced (`v0.10.0-beta.4`, red-teamed in CI); pending external audit** |
| **Linear resource ownership (`unique`)** | Compile time + Runtime (`PERCEUS_DROP`) | Implemented internally; pending external audit |
| **Import path confinement (`NK0203`)** | Compile time (`frontend::loader`) | Implemented internally; pending external audit |
| **Refinements & contracts (`where`, `requires`, `ensures`)** | Runtime assertions + JSON Schema `$defs` | Validated at runtime (not SMT-proved); full `$defs` emitted in `v0.10.0-beta.4` |
| **WASM untrusted plugins (`nokyma.wasm_policy.v1`)** | Compile time + Runtime (`wasm-policy run`) | Policy & budgets implemented; full Gate 2 executor + external audit tracked in [#265](https://github.com/nokyma-lang/nokyma/issues/265) & [#268](https://github.com/nokyma-lang/nokyma/issues/268) |
| **Aggregate VM resource budgets (`--max-memory`)** | Runtime (`ResourceBudget` + RAII leases, [#296](https://github.com/nokyma-lang/nokyma/issues/296)) | Enforces live structural reservations across lists, maps, JSON buffers, and child tasks with redacted `NK2202` errors; not OS RSS — see [Resource Budgets](Resource-Budgets) |

---

## Independent External Audit Plan (Gate 2)

Tracked in [#268](https://github.com/nokyma-lang/nokyma/issues/268) and scoped in [External Security Audit Scope Brief](https://github.com/nokyma-lang/nokyma/blob/main/docs/spec/external-security-audit-scope.md). Until closed, all security claims remain internal engineering evidence only.
