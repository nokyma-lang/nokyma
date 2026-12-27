# Nokyma Compatibility & Stability Policy

Nokyma (`nokymac`) follows [Semantic Versioning 2.0.0](https://semver.org/) across the `1.x` release line.

## 1. Stability Guarantees (`1.x`)

### Guaranteed Stable
- **Core Language Syntax & Semantics**: Declarations (`fn`, `struct`, `type`, `interface`, `impl`, `task`, `test`, `import`), Perceus linearity qualifiers (`unique`, `borrow`, `borrow mut`), pattern matching, `where` refinements, `?` propagation, and `json_decode[T]` call-site type arguments.
- **Stable Diagnostic Codes (`NKxxxx`)**: Existing error codes (`NK0001`–`NK2602`) retain their meaning and are localized uniformly across all 8 supported languages (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`). New error conditions receive new codes (e.g., `NK1211` in `v1.2.0`).
- **Capability-Gated Stdlib Signatures**: Existing fixed and polymorphic stdlib primitives (`nokymac manifest`) will not remove parameters or change return types in `1.x`. Additive fallible variants (`*_try`) and new helpers may be introduced in minor releases (`1.y.0`).
- **CLI & Machine-Readable Formats**: `--json` output schemas for `nokymac check`, `nokymac inspect`, `nokymac manifest`, `nokymac backends`, and `nokymac test` are additive-only in `1.x`.

### Experimental / Opt-In
- **Backend Coverage**: The Bytecode VM (`nokymac run`) and Reference IR VM (`nokymac run --ir`) support 100% of the language and stdlib. Native ISO C11 AOT (`--native`) and Shared-IR Rust (`--emit-rust`) enforce compile-time compatibility checks (`NK2601`/`NK2602`) documented in [backend_compatibility_matrix.md](../ai_ready/backend_compatibility_matrix.md).
- **Self-Hosted Native Drivers (Phase 29+)**: Planned pure-`.nk` protocol drivers will be introduced alongside existing Rust-kernel drivers with parity tests before any migration.

## 2. Deprecation Process

1. A feature or primitive is marked deprecated in release notes (`CHANGELOG.md`) and `nokymac doc` for at least **two minor releases** (e.g., deprecated in `1.3.0`, eligible for removal no earlier than `2.0.0`).
2. Whenever a direct replacement exists, `nokymac check` provides a `MachineApplicable` `suggested_fix`.

## 3. Release Verification Gates

Every `1.x` release must pass:
- `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace` and `nokymac test std`
- 8-language diagnostic uniformity gate (`p30_02_mcp_a2a_and_uniform_diagnostics`)
- Stdlib documentation & compilable example parity (`p3_04_stdlib_catalog_rustdoc_and_jsonl`)
- Zero docs drift (`scripts/check_docs_drift.py`)
- Multi-architecture release checksums (`x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`) with `libnokyma_rt_cabi.a`.
