# Nokyma CLI, AOT Build, `--emit-rust`, Signed Packages, LSP & MCP (`v0.10.0-alpha.1` — AI-Ready)

This specification defines the CLI commands, diagnostic JSON schema (`NK0001`–`NK2900` in 8 languages), native AOT vs. Bytecode VM boundaries, Ed25519 package policies, LSP, and **Model Context Protocol (MCP)** JSON-RPC 2.0 interface built into `nokymac`.

---

## 1. CLI Commands

| Command | Purpose |
| :--- | :--- |
| `nokymac [--lang <en\|es\|fr\|de\|pt\|it\|ja\|zh>] check [--json] <file.nk>` | Validate imports (confinement `NK0203`, circularity `NK0202`, `nokyma.policy.json` Ed25519/AST/capability audit), interfaces, types, generic ADTs, linearity, Share-Nothing |
| `nokymac explain [--list] [--json] [<NKxxxx>]` | Explain any stable diagnostic code with localized help and compilable examples |
| `nokymac fmt [--check] <path>` | Canonical, idempotent `.nk` formatter (`fmt(fmt(x)) == fmt(x)`) |
| `nokymac test [--json] [--junit] [--filter <pat>] <path>` | Discover and execute isolated `test "..." { ... }` blocks |
| `nokymac lsp` | Start multi-file Language Server Protocol server over `stdio` (diagnostics, hover, cross-file go-to-definition, formatting, quick-fixes) |
| `nokymac build --native [--emit-c] [-o <out>] <file.nk>` | Compile compute, `Map`, zero-copy JSON, SIMD `Matrix`, and `pthreads` concurrency (with `setjmp` task isolation) to hardened C11 `-O3` ELF (~50 KB, ~0.5 MB RSS) |
| `nokymac build --emit-rust [-o <dir>] <file.nk>` | Transpile `.nk` into a standalone, zero-dependency Cargo Rust project (enterprise escape hatch) |
| `nokymac pkg keygen [--seed <hex>]` | Generate an **Ed25519 (RFC 8032)** keypair JSON (`public_key`, `secret_key`) via `ed25519-dalek` |
| `nokymac pkg sign <entry.nk> --name <n> --version <v> --key <sk>` | Compute canonical AST SHA-256 + capability profile and write Ed25519-signed `nokyma.pkg.json` |
| `nokymac pkg verify <entry.nk> [--pubkey <pk>] [--allow-caps ...]` | Verify Ed25519 signature, live AST SHA-256 integrity, and declarative capability ceiling |
| `nokymac migrate <up\|status\|verify> [--json] [--url URL] <dir>` | Deterministic SQL migrations over `nokyma-postgres` (`PgTx` RAII rollback + SHA-256 drift detection) |
| `nokymac check-config [--json] <dir> <stage>` | Validate hierarchical CI/CD JSON config (`default.json` + `<stage>.json`) |
| `nokymac inspect [--json] [--with-docs] <file.nk>` | Emit AI-First contract manifest (0 body/comment noise by default; `--with-docs` includes `///`) |
| `nokymac run [--ir] [--profile] [--json] [--max-steps N] [--max-alloc N] <file.nk>` | Execute on `BytecodeVm` (all 344 enterprise I/O primitives) or `--ir` with optional quotas and Perceus profiler |
| `nokymac disasm <file.nk>` | Deterministic bytecode & Perceus (`LOAD_LOCAL`/`MOVE_LOCAL`/`PERCEUS_DUP`/`DROP`) listing |
| `nokymac doc [--out <dir>] [--lang en\|es] [<path>]` | Compile-check all `///` `.nk` doctests and generate Versioned HTML API Portal, OpenAPI 3.1, Markdown, `llms-full.txt`, and `.jsonl` |
| `nokymac mcp` | Start official **MCP JSON-RPC 2.0 server** over `stdio` |
| `nokymac version [--json]` | Print compiler version and supported diagnostic languages |

---

## 2. Diagnostic JSON Schema & `suggested_fix`

`nokymac check --json` returns structured JSON with stable `NKxxxx` codes, localized + English messages, source location, and machine-applicable `suggested_fix` patches when inferable:

```json
{
  "ok": false,
  "phase": "typecheck",
  "code": "NK1001",
  "lang": "en",
  "file": "app.nk",
  "message": "Type mismatch: expected 'String', found 'Int'.",
  "message_en": "Type mismatch: expected 'String', found 'Int'.",
  "help": "...",
  "line": 2,
  "column": 21,
  "snippet": "...",
  "suggested_fix": { "start": 35, "end": 37, "replacement": "to_string(42)" }
}
```

Key import & linearity codes for AI self-repair:
- `NK0202`: Circular `import` dependency.
- `NK0203`: Import path confinement or `nokyma.policy.json` violation (e.g. `../` escaping project root, absolute path, or disallowed capability).
- `NK1201`: Use-after-move of a `unique` linear resource (or immutable reassignment → `suggested_fix` inserts `mut `).
- `NK1203`: Discarding a `unique` linear resource with `let _ = ...`.

---

## 3. Zero-Trust Supply-Chain Policy (`nokyma.policy.json`)

When `nokyma.policy.json` is present next to an entry `.nk` file, `nokymac` (`check`, `run`, `build`, `inspect`, `mcp`) **automatically verifies every external `import` before compilation**:

```json
{
  "default_allow_caps": ["PURE_COMPUTATION"],
  "dependencies": {
    "../vendor/pure_pricing": {
      "pubkey": "c853ad0f0cd2b619aea92ceec4fd56a24d6499d584ce79257e45cfd8139b60a7",
      "allow_caps": ["PURE_COMPUTATION"]
    }
  }
}
```
1. Verifies the package's **Ed25519 signature** (`ed25519-dalek`) in `nokyma.pkg.json` against `pubkey`.
2. Recomputes the **comment-invariant canonical AST SHA-256** of the `.nk` source and rejects post-signing tampering.
3. Enforces `allow_caps` (`["PURE_COMPUTATION"]` rejects any `FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`).

---

## 4. Native MCP Server (`nokymac mcp` — JSON-RPC 2.0 `stdio`)

Exposes `nokyma_check`, `nokyma_inspect`, `nokyma_run` (with mandatory `max_steps` / `max_alloc` quotas), and `nokyma_disasm` over `stdio`.
