<p align="right"><strong>English</strong> | <a href="ROADMAP.es.md">Español</a></p>

# Nokyma (`nokymac`) — Master Engineering Roadmap

> **Single strategic and technical source of truth**, synchronized with official GitHub [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) and [**Issues**](https://github.com/nokyma-lang/nokyma/issues) across `nokyma`, [`nokyma-examples`](https://github.com/nokyma-lang/nokyma-examples/milestones), and [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground/milestones).

---

## North-Star Question (Phases 21–29)

> **Can an agent deliver correct, maintainable software with lower total cost and fewer defects using Nokyma than using TypeScript, Python, or Rust?**

Every phase from **Phase 21 onward** is governed by explicit **Continuity Gates (`Gate A` – `Gate E`)** and targets the complete agent development lifecycle:

`understand → design → generate → compile → diagnose → fix → test → maintain`

```mermaid
flowchart LR
    P1_27["Phases 1–28 & Step 0 ✅ COMPLETED<br/>Compiler, VM, AOT, IR-backed --emit-rust,<br/>Option/Result ?, *_try Contracts, NK25xx/26xx,<br/>10-Tool MCP, Backend Matrix & Gate E SLOs"]
    V12["Milestone · Base Solid v1.2 ✅<br/>Build real apps in Nokyma<br/>end-to-end with AI agents"]
    P29["Phase 29 · DEFERRED / Post-v1.2<br/>Native .nk Drivers (#115)<br/>(after v1.2 field validation)"]

    P1_27 --> V12
    V12 -.-> P29
```

---

## Active Roadmap (Sequential Execution Order 🚧)

| Order / Phase | Repository | Milestone & Issues | Exit Criterion |
| :--- | :--- | :--- | :--- |
| **Phase 30 (`v1.2.0`)** — AI-First Stable Foundation & Pet Shop Showcase | `nokyma` + `nokyma-examples` | [Milestone #26](https://github.com/nokyma-lang/nokyma/milestone/26): `#169`–`#174` · [`nokyma-examples` #6](https://github.com/nokyma-lang/nokyma-examples/milestone/6): `#18` | Typed `json_decode[T]` with non-aborting `where` refinements, Zero-Training LLM Core Stdlib + `NK1003` synonyms, `std/mcp.nk`, `std/a2a.nk` (Ed25519 + replay guard), `std/observability.nk`, uniform 8-language diagnostics (`NK1211`/`NK1401`), Prometheus v3 + binary `FsCap`/`HttpReply`, `compatibility_policy.md`, and live Pet Shop showcase with photos + Grafana. |
| **Post-`v1.2` (`v1.3`)** — Zero-Training LLM & Agent UX | `nokyma` | [Milestone #27](https://github.com/nokyma-lang/nokyma/milestone/27): `#175`–`#177` | Full multi-language comparative benchmark re-run (`evals/v2`), deeper MCP/LSP workflows, and expanded stdlib ergonomics. |
| **Post-`v1.2` (`v1.4`)** — Backend Parity & Multi-Target AOT | `nokyma` | [Milestone #28](https://github.com/nokyma-lang/nokyma/milestone/28): `#178`–`#180` | Expanded C11 AOT and `--emit-rust` coverage, macOS/Windows prebuilt release targets, and native packaging. |
| **Post-`v1.2` (`v1.5`)** — Ecosystem & Governance | `nokyma` | [Milestone #29](https://github.com/nokyma-lang/nokyma/milestone/29): `#181`–`#183` | Package registry ergonomics, production operations playbooks, and long-term LTS planning. |
| **Phase 29 (Deferred — Post-`v1.2`)** — Native Driver Conformance & Migration | `nokyma` | [Milestone #25](https://github.com/nokyma-lang/nokyma/milestone/25): [#115](https://github.com/nokyma-lang/nokyma/issues/115) (tracking) | **Intentionally paused until `v1.2` is complete and validated with real-world applications.** Progressive migration of external Rust drivers to native `.nk` implementations passing the Phase 28 conformance suite without breaking public contracts. |

---

## Completed Milestones (Phases 1–28 & Step 0 ✅)

| Phase / Milestone | Verified Deliverables |
| :--- | :--- |
| **Phases 1–4** | Perceus linear memory, Liskov `interface`/`impl`, Zero-Trust capabilities, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, OpenAPI 3.1 schemas, `ConfigCap`, `JsonDoc`, 11 decoupled crates, Native AOT `-O3` SIMD, Ed25519 signed packages. |
| **Phase 5 (`#9`–`#11`)** | Machine CLI (`--lang`, `run --json`, `version --json`) and extracted standalone 8-language [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground). |
| **Phase 6 (`#12`–`#15`)** | 56 stable diagnostic codes `NK0001`–`NK2900` in 8 languages, `nokymac explain`, zero-dependency `nokyma-i18n` (13 CLDR locales, exact ISO 4217 `Money`, 22 IANA TZs with DST, plurals, ICU messages, `Accept-Language`), `ClockCap`, and bilingual EN/ES docs. |
| **Phase 7 (`#16`–`#20`)** | Official brand identity (`assets/logo.jpeg`), navigable **`nokymac doc` Portal v2.1**, **`nokymac fmt`**, native **`nokymac lsp`**, **`test "..."` + `assert` + `nokymac test`**, and **`nokyma.toml` / `nokyma.lock` + HTTP Ed25519 Registry**. |
| **Phase 8 (`#21`–`#24`)** | Native ordered **`Map[String, V]`**, **`?` early-propagation operator**, **TLS 1.3 `https://`** + **`ConcurrentHttpAcceptor`** + AOT `assert`, official **VS Code / Cursor** & **IntelliJ IDEA** plugins, and initial Multi-LLM Eval Harness. |
| **Phase 9 (`#25`–`#29`)** | **Versioned GitHub Pages Docs**, **Full-Stack Native AOT Runtime** (`crates/nokyma-rt-cabi`), **Enterprise Observability** (`log_json`, `metrics_prometheus`), **`GracefulShutdown` RAII**, **`PgPoolConfig`**, **`err_context`**, self-hosted `std/result.nk` & `std/collections.nk`, and Distroless `Dockerfile.aot`. |
| **Phase 10 (`#30`–`#33`)** | **Core Docs Decoupled (`std/` only)**, Minimal `NetCap` TCP Kernel + **`import "std/..."`** + native `std/http_client.nk` & `std/resp.nk`, Zero-Reflection inline `where` validation (`std/validation.nk`), and Live Native AOT HTTP Server. |
| **Phases 11–12 (`v1.0.0`)** | Enterprise AuthN/AuthZ (`std/auth.nk` HS256 JWT + RBAC, `RequestContext`), generics & closures, AOT multithreading (`pthreads`), SQL migrations (`nokymac migrate`), stack traces & profiler, `v1.0.0` GA. |
| **Phases 13–15** | Sandbox containment & radical honesty, type/Perceus soundness & audited crypto/TLS defaults (`ed25519-dalek`, `zeroize`, `rustls`), LLM ergonomics, module namespaces, multi-file LSP & golden paths. |
| **Phases 16–17** | `--emit-rust` enterprise escape hatch, `llms.txt` failure-first corpus, Wycheproof Ed25519 test vectors & optional experimental zero-dep crypto/TLS isolation. |
| **Phases 18–19** | VM memory optimization, `Map` hash table optimization, zero-copy JSON AOT, isolated `/usr/bin/time` RSS measurement, and performance regression gates. |
| **Phase 20 (`v1.1.0`)** | Engineering hygiene (`rustfmt` + `clippy -D warnings` in CI), user generic ADTs & `Result[T, E]`, AOT per-task `setjmp` isolation, MongoDB SCRAM-SHA-256 auth, `NK0203` out-of-root import diagnostics, `suggested_fix` improvements, PetShop fail-closed `NOKYMA_STAGE=prod` + decoupled Outbox relay, and bilingual EN/ES `docs/` standardization. |
| **Phase 21 (`#81`–`#83`)** | Migrated all compiler integration tests & CI off root `demo/` into minimal `tests/fixtures/`, deleted root `demo/`, and established `nokyma-examples` as the single source of truth for user examples. |
| **Phase 22 — Gate A (`#84`–`#85`, `playground#6`–`#7`, `examples#5`)** | Restored green Playground CI (`RLIMIT_NPROC` per-UID fix, async-signal-safe `pre_exec`, simultaneous stdout/stderr & `-pgid` kill tests), pinned `nokymac v1.1.0` + SHA-256 across all Dockerfiles/CI/READMEs, added single-source-of-truth `nokymac manifest` (`docs/manifest.json`) + automated CI drift detector (`scripts/check_docs_drift.py`), and reframed `security_checklist_v1_1*.md` as internal engineering evidence with accurately scoped experimental timing smoke test. |
| **Phase 23 — Gate B (`playground#8`–`#11`)** | Published `nokyma-playground/THREAT_MODEL.md` separating static capability audit from OS kernel isolation; enforced fail-closed `setrlimit`/`seccomp` and uniform `IsolationProfile::UntrustedJob` across both VM (`run`) and AOT (`native`); closed post-startup `execve` (`execveat` on `O_CLOEXEC` FD 250 > `RLIMIT_NOFILE=64`) and `openat` host-escape via unprivileged Linux namespaces (`pivot_root` minimal RO rootfs) + Landlock LSM + optional cgroup v2 `pids.max`; hardened HTTP/1.1 with true per-read `REQUEST_DEADLINE` (`408`), strict RFC 9112 TE/trailers, hard-bounded LRU+TTL `IpRateLimiter`, and automated red-team verification suite (`tests/redteam_phase23.rs`). |
| **Phase 24 (`examples#6`–`#8`)** | Interactive browser PetShop Web UI at `http://localhost:8080` via `docker compose up` with `POST /auth/login` HS256 JWT issuance, `USER` (pet seeker) vs `ADMIN` (space manager) RBAC, live CQRS dashboard, and full E2E coverage (`401`/`403`/`200`/`201`). |
| **Phase 25 — Gate C (`#86`–`#89`)** | Built neutral multi-language LLM Benchmark v2 (`evals/v2/`): 24 realistic tasks (multi-file, bugfix, refactor, error handling, validation, concurrency & security) with hidden external oracles across Nokyma, TypeScript, Python & Rust (96/96 CI-verified); real strict verifiers (`nokymac`, `tsc --strict` + `node --test`, `mypy --strict` + `pytest`, `cargo test`); 3 fair experimental arms (zero-prompt Arm A, ±5% token-budget-matched Arm B, comparable repair-loop Arm C); exact provider API token/USD JSONL telemetry separating unbiased `pass@1`/`pass@3` from `repair-success@3`, `Cost-to-Green`, `Time-to-Green` & `Context Overhead`; blind quality review workflow & Defect Escape Rate rubric (`evals/v2/RUBRIC.md`) with honest Gate C status report in [`evals/v2/RESULTS.md`](evals/v2/RESULTS.md). |
| **Step 0 — Immediate Stabilization (`#160`–`#161`, `examples#14`–`#16`, `playground#16`, `#18`–`#19`)** | Synced AI-first docs (`llms.txt`, `system_prompt_compact.md`, `grammar.ebnf`), classified ownership errors with `NK1206`–`NK1210` across 8 catalogs, fixed LSP `NK0000`, added `check_ai_docs_coherence()` in CI, hardened PetShop/Examples, aligned Playground read-only Web UI, proxy limits, and snippets. |
| **Phase 28 — Semantic Core & Failure Guarantees (`#108`–`#114`, `#148`–`#159`, `#162`)** | Predeclared `Option[T]`/`Result[T,E]`/`DriverError`, `Option[T]` `?` propagation + `std/option.nk` + unified `std/result.nk` + `Result`-based `std/auth.nk` (`#162`), additive `*_try` recoverable `Result[T, DriverError]` and `borrow mut PgTx` contracts across all 8 external drivers (`#112`), implementation-independent driver conformance suite (`tests/p28_03_driver_conformance.rs`, `#113`), actionable redacted `NK2501`–`NK2509` runtime/driver diagnostics with `category` & `help` in 8 languages (`#114`), and migrated `--emit-rust` to shared Perceus ownership-aware IR removing the `#149` fail-closed gate with 4-backend parity (`tests/p28_05_rust_emit_ownership_parity.rs`, `#150`). |
| **Phase 26 — Full-Cycle Agent Experience (`#90`–`#93`, `#163`)** | Routed inline MCP sources through `loader::load_program_from_source`, removed `Value::Tensor(100)` hack, captured `stdout`, and expanded MCP to 10 tools (`nokyma_test`, `nokyma_fmt`, `nokyma_stdlib`, `nokyma_apply_fix`, `nokyma_repro`, `#163`/`#92`); incremental `inspect` (`index`/`contracts`/`symbol`, `#90`); machine-applicable `suggested_fix` patches with `title` & `applicability` (`NK1205`, `NK1001`, `NK1002`, `NK1003`, `#91`); `nokymac check --fix` & deterministic `--repro-dir` bundles (`#92`); compact [`compiler_architecture_map.md`](docs/ai_ready/compiler_architecture_map.md) (`Next.md`); deterministic `verify-phase26-delta` (-61.5% evals / -79.6% std Context Overhead, 6/6 single-step fix-it repair, `#93`); CI hardened with MCP/inspect/filter smoke checks, `RUSTDOCFLAGS="-D warnings"`, and architecture map path checks. |
| **Step 3 — Phase 27 — Gate D/E (`#94`–`#97`, `#108`, `playground#17`)** | Auto-generated 4-backend compatibility matrix (`nokymac backends [--json|--markdown]`, `nokymac check --target`) with `main`-reachability compile-time rejection `NK2601`/`NK2602` in 8 languages (`#94`); 12-scenario 4-backend differential parity suite (`tests/p27_02_differential_backend_parity.rs`) under ASan/UBSan + Rust `self`/money-style fixes (`#95`); `Option`/`Result`/`List` combinators in `std/` + synced `system_prompt.md`, `llms.txt`, and `arm_b_nokyma.md` (`#96`); multi-run statistical benchmark harness (`p50`/`p95`/`p99`/`stddev`/`ci95`, separated `compile_ms`) + `benchmarks/slos.json` Gate E CI enforcement on `amd64`/`arm64` (`#97`); and Linux `aarch64` `SYS_EXECVE` fix + Dockerfile pin verification in `nokyma-playground#21` (`playground#17`). |
