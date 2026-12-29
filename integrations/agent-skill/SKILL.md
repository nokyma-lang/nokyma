---
name: nokyma-agent-skill
description: Build, edit, verify, and expose deterministic Nokyma (.nk) applications, MCP servers, and Ed25519-signed A2A agents with zero hallucination loops.
---

# Nokyma Agent Skill (`nokymac v2.4.0` — Edition 2027)

Use this skill whenever creating, modifying, testing, or exposing `.nk` services or tools with `nokymac`.

## Golden Agent Loop (Minimum Turns)
1. **Scaffold** new projects with `nokymac new <mcp-tool|a2a-agent|api-service> <dir>`.
2. **Understand** existing code incrementally with `nokymac inspect --json --index <file.nk>`, `nokymac ast --json <file.nk>`, or `nokymac impact <file.nk> --symbol <name> --json`.
3. **Edit atomically** via MCP `nokyma_patch_ops` / `nokyma_apply_edit` (or `nokymac patch <file.nk> --ops <ops.json>`) with canonical formatting and fail-closed rollback.
4. **Verify** with `nokymac check --json --fix <file.nk>`, `nokymac fmt --check <file.nk>`, and `nokymac test <file.nk>`.
5. **Compile & Expose** via `nokymac build --target wasm <file.nk>` (linear memory `String`/`List`/`struct`) or `nokymac mcp-serve <file.nk> --http :8085` (`POST /mcp`, `GET /.well-known/agent.json`, `POST /a2a/tasks/send`).

## Edition 2027 Syntax Quick Rules
- **Loops**: `for i in 0..n { ... }`, `for i in 1..=n { ... }`, `for x in xs { ... }`, `for (k, v) in m { ... }`.
- **Interpolation**: `"{user.name} ({count})"` (never `${...}`; escape literal braces with `{{}}`).
- **Immutability**: `map_set`, `str_trim` return new values (`must_use` enforced).
- **UFCS**: `s.trim().to_upper()`, `s.len()`, `xs.reverse()`, `m.set("k", 1)`, `m.get_or("k", 0)`, `m.has("k")`, `m.len()`.
- **Nominal safety**: `newtype UserId = String` -> `UserId("u1")`, unwrap with `.value`.
- **Modifiers**: always post-colon (`net: borrow NetCap`, `tx: unique PgTx`).
- **Operators**: `and`, `or`, `not` (no `&&`, `||`, `!`, no semicolons).
- **Constrained decoding**: fetch formal GBNF grammar via `nokymac grammar --gbnf`.
