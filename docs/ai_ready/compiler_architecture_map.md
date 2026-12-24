# Nokyma Compiler Architecture Map (AI-First Contributor Reference)

> **Purpose:** Smallest authoritative map for an unfamiliar AI agent or contributor extending `nokymac`. Every invariant links directly to the source module enforcing it and the test suite protecting it.

---

## 1. Compilation & Execution Pipeline

```text
.nk source
  └─> src/frontend/lexer.rs      (tokens + byte spans)
  └─> src/frontend/parser.rs     (AST: Program, TopLevelDecl, Expr, Statement)
  └─> src/frontend/loader.rs     (multi-file imports, std/* roots & EMBEDDED_STD_MODULES, load_program_from_source)
  └─> src/semantic/try_protocol.rs (? protocol: Result[T,E] & Option[T])
  └─> src/semantic/typecheck/    (types, contracts, interfaces, ownership/linearity, borrow mut)
  └─> src/ir/lower/mod.rs        (AST -> IrModule)
  └─> src/ir/perceus.rs          (ownership/refcount pass: DUP, DROP, MOVE, reuse, rollback)
        ├─> src/runtime/vm/            (Reference IR VM — `--ir`)
        ├─> src/runtime/bytecode/      (Production Bytecode VM — default `run`, `test`, `mcp`)
        ├─> src/codegen/c_emit.rs      (Native C AOT + `crates/nokyma-rt-cabi` — `build --native`)
        └─> src/codegen/rust_emit.rs   (Shared-IR Rust project emitter — `build --emit-rust`)
```

### Tooling & Agent Surfaces
| Surface | Module | Primary Role |
| :--- | :--- | :--- |
| Diagnostics & Fix-Its | `src/diagnostics.rs`, `src/i18n/mod.rs` | Stable `NK0001`–`NK2900` codes in 8 languages, secret redaction, `SuggestedFix` + `apply_suggested_fix` |
| MCP Server (10 tools) | `src/mcp/server.rs`, `src/mcp/introspect.rs` | `nokyma_check`, `nokyma_inspect` (`full`/`index`/`contracts`/`symbol`), `nokyma_run`, `nokyma_test`, `nokyma_fmt`, `nokyma_stdlib`, `nokyma_apply_fix`, `nokyma_repro`, `nokyma_disasm`, `nokyma_explain` |
| Test Runner & Repro | `src/test_runner/mod.rs`, `src/repro.rs` | Isolated Bytecode VM test runner (`--filter`, `--max-steps`, `--max-alloc`) & deterministic 4-file repro bundles |
| Formatter & LSP | `src/fmt/mod.rs`, `src/lsp/mod.rs` | Canonical `.nk` formatting, multi-file hover/definition/quickfix |
| Stdlib & Docs Catalog | `src/stdlib/mod.rs`, `src/stdlib/docs_catalog.rs` | 264 primitives, `*_try` recoverable contracts, 100% documented examples |
| CLI Entry Point | `src/main.rs` | Machine (`--json`, `--lang`) and human CLI routing |

---

## 2. Core Invariants & Protecting Tests

| Invariant | Enforced In | Protected By |
| :--- | :--- | :--- |
| **Generic `Result[T,E]`, `Option[T]` & `?` protocol** | `src/semantic/try_protocol.rs`, `src/semantic/typecheck/expr.rs` | `tests/p28_01_generic_try_contract.rs`, `tests/p28_02_generic_option.rs`, `tests/p28_06_option_result_ergonomics.rs` |
| **Exclusive mutable loans & call-scoped reborrows (`borrow mut`)** | `src/semantic/typecheck/stmt.rs`, `src/semantic/typecheck/expr.rs` | `tests/p28_03_driver_conformance.rs`, `tests/step0_ownership_i18n_and_lsp.rs` |
| **Recoverable `*_try` drivers & `AmbiguousWrite` on uncertain commit** | `src/stdlib/failure.rs`, `src/stdlib/postgres.rs`, `src/stdlib/mongodb.rs` | `tests/p28_03_driver_conformance.rs`, `tests/p13_05_pg_commit_result.rs` |
| **Redacted `NK25xx` runtime diagnostics & `category`/`help`** | `src/i18n/mod.rs`, `src/stdlib/failure.rs` | `tests/p28_04_actionable_diagnostics.rs` |
| **AOT cooperative cancellation & task cleanup** | `src/codegen/c_emit.rs`, `crates/nokyma-rt-cabi/` | `tests/p28_03_aot_cooperative_cancellation.rs`, `tests/p28_04_cancelable_channel_waiters.rs` |
| **4-backend parity (`VM`, `IR`, `C AOT`, `--emit-rust`) & matrix (`NK2601`/`NK2602`)** | `src/codegen/compat.rs`, `src/codegen/rust_emit.rs`, `src/codegen/c_emit.rs` | `tests/p27_01_backend_compat_matrix.rs`, `tests/p27_02_differential_backend_parity.rs`, `tests/p28_05_rust_emit_ownership_parity.rs` |
| **Import confinement (`NK0203`) & inline `std/*` loading** | `src/frontend/loader.rs` | `tests/p13_01_import_confinement.rs`, `tests/p26_01_mcp_full_cycle_and_incremental_inspect.rs` |
| **100% stdlib docs catalog coverage & compilable examples** | `src/stdlib/docs_catalog.rs` | `tests/p3_04_stdlib_catalog_rustdoc_and_jsonl.rs` |
| **Machine-applicable `suggested_fix` & full-cycle MCP repair** | `src/diagnostics.rs`, `src/mcp/server.rs`, `src/repro.rs` | `tests/p26_02_machine_applicable_fixits.rs`, `tests/p26_03_test_filter_repro_and_repair_loop.rs`, `tests/p15_03_lsp_multifile_and_quickfix.rs` |
| **AI docs, manifest & `std/*.nk` formatting drift gate** | `scripts/check_docs_drift.py`, `std/` | `tests/p9_03_concurrency_and_selfhosted_std.rs` |

---

## 3. Agent Failure Classification & Validation Workflow

Run **cheap deterministic checks first**, classify any failure immediately, and only escalate to expensive stages after cheap gates pass:

1. **Formatting / Lint (seconds):** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `nokymac fmt --check std`. Treat formatter failures strictly as formatting defects — apply the formatter directly.
2. **Targeted Contract / Unit Tests:** `cargo test --locked --test <target>` (e.g. `p26_01`, `p26_02`, `p26_03`, `p27_01`, `p27_02`, `p28_03`). Use `nokymac test --filter <pat> --repro-dir <dir>` for `.nk` failures.
3. **Docs & Manifest Drift:** `nokymac manifest > docs/manifest.json`, `nokymac backends --markdown > docs/ai_ready/backend_compatibility_matrix.md`, `nokymac doc --out docs/api std`, `python3 scripts/check_docs_drift.py`.
4. **Full CI Gate:** `cargo test --workspace --locked`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `python3 evals/v2/harness/runner.py verify-phase26-delta`.
5. **Completion Rule:** Always report evidence from the latest commit (and green GitHub Actions checks) before claiming a fix is complete.

---

## 4. Authoritative Sources of Truth

- Active order & milestones: `ROADMAP.md` / `ROADMAP.es.md`
- Machine manifest (counts & version): `docs/manifest.json` (generated by `nokymac manifest`)
- Backend compatibility matrix: `docs/ai_ready/backend_compatibility_matrix.md` (generated by `nokymac backends --markdown`)
- Diagnostic codes (8 languages): `src/i18n/catalog/*.json`
- Recoverable failure contract: `docs/architecture/recoverable_failure_semantics_v1.1.2.md`
- Benchmark methodology & results: `evals/v2/RESULTS.md` and `benchmarks/slos.json`
