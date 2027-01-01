---
name: nokyma-agent-skill
description: Build, edit, audit permissions, verify, and expose deterministic Nokyma (.nk) applications, MCP 2026-07-28 servers, and A2A 1.0 agents.
---

# Nokyma Agent Skill (`nokymac v0.10.0-beta.4` — Experimental · Pre-1.0)

Use this skill whenever creating, modifying, auditing, testing, or exposing `.nk` services or tools with `nokymac`.

## Golden Agent Loop (Minimum Turns)
1. **Scaffold** new projects with `nokymac new <mcp-tool|a2a-agent|api-service> <dir>`.
2. **Understand** existing code incrementally with `nokymac inspect --json --index <file.nk>`, `nokymac ast --json <file.nk>`, or `nokymac impact <file.nk> --symbol <name> --json`.
3. **Edit atomically** via MCP `nokyma_patch_ops` / `nokyma_apply_edit` (or `nokymac patch <file.nk> --ops <ops.json>`) with canonical formatting and fail-closed rollback.
4. **Verify & Audit Permissions** with `nokymac check --json --fix <file.nk>`, `nokymac perms <file.nk> --json [--fail-on-escalation baseline.json]`, `nokymac fmt --check <file.nk>`, and `nokymac test <file.nk>`.
5. **Compile & Expose** via `nokymac build --target wasm <file.nk>` (linear memory `String`/`List`/`struct`), `nokymac build --native <file.nk>` (C11 AOT `-O3`), or `nokymac mcp-serve <file.nk> --http 127.0.0.1:8085` (MCP `2026-07-28` at `POST /mcp`, A2A `1.0` at `GET /.well-known/agent-card.json` and `POST /a2a` for `SendMessage`/`GetTask`/`CancelTask`; loopback-only by default).

## Canonical Syntax & Safety Rules (`v0.10.0-beta.4`)
- **Zero Ambient Authority (P0-1)**: Ambient capability constructors (`fs_sandbox`, `net_sandbox`, `env_sandbox`, `clock_system`, `rand_system`) are forbidden at compile time. Receive root capabilities in `fn main(root_fs: FsCap, root_net: NetCap, root_env: EnvCap, clk: ClockCap, rng: RandCap)` and narrow via `fs_narrow`/`fs_readonly`/`net_narrow`/`env_narrow`.
- **Recoverable External I/O (`*_try`)**: Always prefer `pg_*_try`, `mongo_*_try`, `fs_*_try`, and `http_*_try` returning `Result[T, DriverError]` (`ErrorKind`, redacted detail) in service code instead of strict legacy calls; never auto-retry `ErrorKind::AmbiguousWrite` without idempotency.
- **Immutable Struct Updates (`with`)**: Structs are immutable values — use `s = s with { field: val }` (never `s.field = val`).
- **Loops & Compound Assignment**: `for i in 0..n { ... }`, `for i in 1..=n { ... }`, `for x in xs { ... }`, `for (k, v) in m { ... }`; `+=`, `-=`, `*=`, `/=`.
- **Interpolation**: `"{user.name} ({count})"` (never `${...}`; escape literal braces with `{{}}`). Double-quoted strings only (`"..."`).
- **Immutability**: `map_set`, `str_trim` return new values (`must_use` enforced).
- **UFCS**: `s.trim().to_upper()`, `s.len()`, `xs.reverse()`, `m.set("k", 1)`, `m.get_or("k", 0)`, `m.has("k")`, `m.len()`.
- **Nominal Safety**: `newtype UserId = String` -> `UserId("u1")`, unwrap with `.value`.
- **Modifiers**: always post-colon (`net: borrow NetCap`, `tx: unique PgTx`).
- **Operators**: `and`, `or`, `not` (no `&&`, `||`, `!`, no semicolons; `nokymac check --fix` auto-fixes common LLM syntax drifts in 0 turns).
- **Constrained Decoding**: fetch formal GBNF grammar via `nokymac grammar --gbnf`.
