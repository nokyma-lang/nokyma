> 🇬🇧 **English** | [🇪🇸 Español](roadmap_and_contributing.es.md)

# Strategic Roadmap & Contributing Guide (`v0.10.0-alpha.2`)

Nokyma has completed **Phases 1–23 and 25** across `nokyma-lang/nokyma`, `nokyma-lang/nokyma-examples`, and `nokyma-lang/nokyma-playground` (full historical traceability in [`ROADMAP.md`](../../ROADMAP.md) and [GitHub Milestones](https://github.com/nokyma-lang/nokyma/milestones?state=closed)).

---

## 1. Completed Milestones Summary (Phases 1–23 & 25)

| Phases | Scope | Status |
| :--- | :--- | :---: |
| **Phases 1–12 (`v1.0.0`)** | Core compiler, Perceus linear ownership, Bytecode VM + Reference IR VM, C11 AOT + SIMD `Matrix` + `pthreads`, 212 stdlib primitives, 10 embedded `std/*.nk` modules, `fmt`/`lsp`/`test`/`migrate`/`mcp`, 8-language diagnostics, Versioned API Portal. | ✅ Closed |
| **Phases 13–16 (`v1.0.1`–`v1.1.0`)** | Import confinement (`NK0203`), audited `ed25519-dalek` & `rustls 0.23`, PostgreSQL/MongoDB TLS, `PgCommitResult`, namespaced imports (`as`), multi-file LSP, `--emit-rust`, 60-task eval harness, reproducible benchmarks, Playground kernel isolation. | ✅ Closed |
| **Phase 17** | Opt-in zero-dep Ed25519 & TLS 1.3 (`EXPERIMENTAL / UNAUDITED` feature-gated) + hardened Playground HTTP/1.1 engine (chunked encoding, anti-smuggling, rate limiter, 100k fuzz). | ✅ Closed |
| **Phases 18–19** | Bytecode VM 1.24 GB RSS leak fixed (`4.10 MB`), `Arc<BTreeMap>` COW maps (>480× faster), single-thread AOT RC, immortal string literals, `FxHash64`, `NkEnum` slab pool, native zero-copy C11 JSON AOT (`16.5 ms / 0.62 MB` — #1), provably-safe strength reduction. | ✅ Closed |
| **Phase 20** | CI `rustfmt` + `clippy -D warnings` gates, true `/usr/bin/time -f '%M'` isolated RSS, real `setjmp` task isolation in AOT `pthreads`, MongoDB `SCRAM-SHA-256`, user-defined generic ADTs (`type Res[T]`), `NK0203` + `suggested_fix`, `--emit-rust` match fix, PetShop fail-closed `prod` + lock-free outbox relay, Playground `RLIMIT_NPROC` + strict `seccomp-bpf` allowlist. | ✅ Closed |
| **Phase 21** | Migrated compiler integration tests & CI off root `demo/` into minimal `tests/fixtures/`, deleted root `demo/`, and established `nokyma-examples` as the single source of truth for user examples. | ✅ Closed |
| **Phase 22 (Gate A)** | Fixed Playground `RLIMIT_NPROC` CI failure + async-signal-safe `pre_exec` + streaming/pgid tests, pinned `nokymac v1.1.0` + SHA-256 across Dockerfiles/CI/READMEs, added single-source-of-truth `nokymac manifest` (`docs/manifest.json`) + `scripts/check_docs_drift.py` CI gate, and reframed `security_checklist_v1_1*.md` as internal engineering evidence. | ✅ Closed |
| **Phase 23 (Gate B)** | Uniform OS sandbox isolation (`IsolationProfile::UntrustedJob`) for Playground VM & AOT jobs, Linux namespaces (`pivot_root`) + Landlock LSM + `execveat` FD hardening, per-read HTTP `REQUEST_DEADLINE`, RFC 9112 TE/trailers, LRU+TTL rate limiter & red-team suite. | ✅ Closed |
| **Phase 25 (Gate C)** | Neutral multi-language LLM Benchmark v2 (`evals/v2/`): 24 realistic tasks with hidden external oracles across Nokyma, TypeScript, Python & Rust (96/96 CI-verified), real strict verifiers, 3 fair context arms (±5% Arm B parity), exact API token/USD telemetry (`Cost-to-Green`, `Time-to-Green`, `pass@k` vs `repair-success@3`), and blind review Defect Escape Rate rubric (`evals/v2/RESULTS.md`). | ✅ Closed |

---

## 2. Mandatory Pre-PR Verification Gates

Before opening any pull request against `nokyma-lang/nokyma`, run the exact CI gates locally:

```bash
# 1. Formatting & lints (0 warnings allowed)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# 2. Full test suite (with live PostgreSQL 16 + MongoDB 7)
REQUIRE_DB_TESTS=1 cargo test --workspace --locked

# 3. Rustdoc, API docs determinism & manifest/docs drift gate
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo run --locked -- doc --out docs/api std
python3 scripts/check_docs_drift.py --nokymac target/debug/nokymac

# 4. ASan/UBSan & TSan AOT checks
NOKYMA_AOT_CFLAGS="-fsanitize=address,undefined -fno-omit-frame-pointer" cargo test --test p14_06_differential_vm_vs_aot
NOKYMA_AOT_CFLAGS="-fsanitize=thread -fno-omit-frame-pointer" cargo test --test p12_01_multithreading_aot_and_timeouts

# 5. Neutral LLM Benchmark v2 (Gate C) verification
python3 evals/v2/harness/runner.py verify-arm-budgets
python3 evals/v2/harness/runner.py verify-reference --langs nokyma,typescript,python,rust
pytest -v evals/v2/tests/test_harness.py
```

---

## 3. Documentation Language Convention

- **Primary documentation (`*.md`)**: Always written in **English**.
- **Secondary human documentation (`*.es.md`)**: Maintained in **Spanish** for `README.es.md`, `ROADMAP.es.md`, `docs/README.es.md`, and every file under `docs/human_ready/`.
- **AI-ready specs (`docs/ai_ready/`)**: English only (minimal token overhead for LLMs).
