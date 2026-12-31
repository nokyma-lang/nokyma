# Nokyma AI-Ready Documentation Index (`llms.txt` Protocol — `v0.10.0-alpha.2`)

> **Audience:** Autonomous AI coding agents and LLMs generating `.nk` code, fine-tuning/RAG pipelines, or extending the `nokymac` compiler.
> **Language Policy:** AI-ready specifications are maintained in **English** for minimal token overhead and maximum cross-model accuracy. Human guides are available in **English (primary)** and **Spanish (secondary)** under [`../human_ready/`](../human_ready/).

---

## 1. Fast Context Routing (Read Only What You Need)

| Your Task | Mandatory Reading Order |
| :--- | :--- |
| **Fastest first-shot `.nk` generation (<1.5k tokens)** | 1. [`system_prompt_compact.md`](system_prompt_compact.md) → 2. [`diagnostics_and_cli.md`](diagnostics_and_cli.md) |
| **Full `.nk` language & stdlib reference** | 1. [`system_prompt.md`](system_prompt.md) → 2. [`grammar.ebnf`](grammar.ebnf) → 3. [`diagnostics_and_cli.md`](diagnostics_and_cli.md) |
| **Ingest full single-file RAG / SFT corpus** | 1. [`../api/llms.txt`](../api/llms.txt) → 2. [`../api/llms-full.txt`](../api/llms-full.txt) → 3. [`../api/llm_training_examples.jsonl`](../api/llm_training_examples.jsonl) |
| **Debug memory, linearity, or concurrency errors** | 1. [`memory_rules.md`](memory_rules.md) → 2. [`diagnostics_and_cli.md`](diagnostics_and_cli.md) |
| **Extend the `nokymac` Rust compiler** | 1. [`compiler_architecture_map.md`](compiler_architecture_map.md) → 2. [`../human_ready/architecture.md`](../human_ready/architecture.md) → 3. [`memory_rules.md`](memory_rules.md) → 4. `cargo doc --workspace --no-deps` |
| **Choose execution backend (`VM`/`IR`/`AOT`/`--emit-rust`)** | 1. [`backend_compatibility_matrix.md`](backend_compatibility_matrix.md) → 2. `nokymac check --target <vm|ir|aot|rust> <file.nk>` |

---

## 2. Canonical Verification Commands

```bash
# Machine-readable static check (ALWAYS run this first on generated .nk files)
nokymac check --json <path/to/file.nk>

# Verify backend compatibility matrix and target-specific rejection (NK2601 / NK2602)
nokymac backends --json
nokymac check --target aot --json <path/to/file.nk>

# Explain any NKxxxx diagnostic code in 8 languages (en, es, fr, de, pt, it, ja, zh)
nokymac explain --json NK0203

# Format and run native .nk tests (JSON / JUnit)
nokymac fmt --check <path>
nokymac test --json <path>

# Validate multi-stage CI/CD JSON configurations (default.json + <stage>.json)
nokymac check-config --json <config_dir> prod

# Extract AI-First contract header (0 body/comment noise by default; --with-docs opt-in)
nokymac inspect --json <path/to/file.nk>

# Execute on Bytecode VM (all 344 enterprise I/O primitives, optional CPU/memory budgets & profiler)
nokymac run --profile --max-steps 50000 --max-alloc 16384 <path/to/file.nk>

# Execute on Reference IR VM (verbose Perceus/contract trace, dual-VM parity check)
nokymac run --ir <path/to/file.nk>

# Inspect compiled bytecode (verify local slots, PERCEUS_DUP/DROP, MOVE_LOCAL, ASSERT, SPAWN, SYNC)
nokymac disasm <path/to/file.nk>

# Compile compute/JSON/Map/Matrix/pthreads to native ELF (-O3, ~0.5 MB RSS) or readable Rust project
nokymac build --native -o /tmp/app_bin <path/to/file.nk>
nokymac build --emit-rust -o /tmp/rust_proj <path/to/file.nk>

# Verify Ed25519 signed package + canonical AST SHA-256 + capability policy
nokymac pkg verify <path/to/lib.nk> --allow-caps PURE_COMPUTATION

# Deterministic SQL migrations with SHA-256 tamper detection
nokymac migrate status --json <migrations_dir>

# Verify all /// .nk doctests & regenerate HTML Portal, OpenAPI 3.1, Markdown & LLM JSONL Corpus
nokymac doc --out docs/api std

# Launch official Model Context Protocol (MCP) JSON-RPC 2.0 server or LSP server over stdio
nokymac mcp
nokymac lsp

# Full Cargo Workspace regression & hygiene gate (13 crates, live PG16 + Mongo7, rustfmt, clippy, rustdoc)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
REQUIRE_DB_TESTS=1 cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

---

## 3. Repository Engineering Invariants (When Editing `nokymac`)

1. **CI Hygiene Gates:** Every commit must pass `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `REQUIRE_DB_TESTS=1 cargo test --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`, and ASan/UBSan + TSan checks.
2. **Dual-VM Parity:** Any new IR construct or builtin MUST behave identically in `src/runtime/bytecode/` (default) and `src/runtime/vm/` (`--ir`).
3. **Audited Production Cryptography & TLS:** Production builds use `ed25519-dalek` + `zeroize` and `rustls 0.23` (`ring`) + `webpki-roots`. Optional zero-dep modules (`--features zero-dep-crypto` / `--features zero-dep-tls`) are strictly `EXPERIMENTAL / UNAUDITED` opt-in only.
4. **100% Catalog & Doctest Verification:** Every builtin in `src/stdlib/` MUST have named parameters and a compilable `.nk` example in `src/stdlib/docs_catalog.rs`.
5. **Bilingual Human Docs & API Docs Sync:** Keep `docs/human_ready/*.md` (English) and `docs/human_ready/*.es.md` (Spanish) in sync, keep `docs/ai_ready/` in English, and regenerate `docs/api/` with `nokymac doc --out docs/api std` whenever stdlib or syntax changes.
