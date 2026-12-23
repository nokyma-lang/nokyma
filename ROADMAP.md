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
    P1_25["Phases 1–25 ✅ COMPLETED<br/>Compiler, VM, AOT, --emit-rust,<br/>Perceus, MCP, LSP, i18n, CQRS,<br/>Gate A, Gate B OS Sandbox,<br/>PetShop Browser UI & Gate C Evals v2"]
    S0["Step 0 · Immediate Stabilization<br/>Sync AI docs, ownership NK codes,<br/>LSP fix, Playground & Examples fixes"]
    P28["Step 1 · Finish Phase 28<br/>Driver Result[T,DriverError],<br/>Conformance, Diagnostics & rust_emit IR"]
    P26["Step 2 · Phase 26 · Agent UX<br/>Full-Cycle MCP, Incremental Inspect,<br/>Fix-Its & Evals v2 Delta"]
    P27["Step 3 · Phase 27 · Gate D/E<br/>Backend Parity Matrix, Ergonomics<br/>& Workload SLOs"]
    V12["Milestone · Solid Base v1.2<br/>Build real apps in Nokyma<br/>end-to-end with AI agents"]
    P29["Phase 29 · DEFERRED / Post-v1.2<br/>Native .nk Drivers (#115)<br/>(after v1.2 field validation)"]

    P1_25 --> S0
    S0 --> P28
    P28 --> P26
    P26 --> P27
    P27 --> V12
    V12 -.-> P29
```

---

## Active Roadmap (Sequential Execution Order 🚧)

| Order / Phase | Repository | Milestone & Issues | Exit Criterion |
| :--- | :--- | :--- | :--- |
| **Step 0** — Immediate Stabilization | `nokyma`, `nokyma-examples`, `nokyma-playground` | `nokyma`: [#160](https://github.com/nokyma-lang/nokyma/issues/160), [#161](https://github.com/nokyma-lang/nokyma/issues/161)<br/>`examples`: [#14](https://github.com/nokyma-lang/nokyma-examples/issues/14), [#15](https://github.com/nokyma-lang/nokyma-examples/issues/15), [#16](https://github.com/nokyma-lang/nokyma-examples/issues/16)<br/>`playground`: [#16](https://github.com/nokyma-lang/nokyma-playground/issues/16), [#18](https://github.com/nokyma-lang/nokyma-playground/issues/18), [#19](https://github.com/nokyma-lang/nokyma-playground/issues/19) | AI entry-point docs (`llms.txt`, `system_prompt_compact.md`, `grammar.ebnf`) synced with `Result[T,E]`/`Option[T]`/`borrow mut`; ownership errors classified with `NKxxxx` codes and LSP `NK0000` bug fixed; Playground read-only Web UI, proxy limits, dead code, snippets & `nightly_compat.yml` fixed; PetShop security/env/cents hygiene and Examples docs/CI cleaned up. |
| **Step 1 — Phase 28** — Semantic Core & Failure Guarantees | `nokyma` | [Milestone #24](https://github.com/nokyma-lang/nokyma/milestone/24): [#108](https://github.com/nokyma-lang/nokyma/issues/108) (tracking), [#109](https://github.com/nokyma-lang/nokyma/issues/109) ✅, [#110](https://github.com/nokyma-lang/nokyma/issues/110) ✅, [#111](https://github.com/nokyma-lang/nokyma/issues/111) ✅, [#156](https://github.com/nokyma-lang/nokyma/issues/156) ✅, [#112](https://github.com/nokyma-lang/nokyma/issues/112), [#113](https://github.com/nokyma-lang/nokyma/issues/113), [#114](https://github.com/nokyma-lang/nokyma/issues/114), [#150](https://github.com/nokyma-lang/nokyma/issues/150), [#162](https://github.com/nokyma-lang/nokyma/issues/162) | Audits, normative error/concurrency specs, `Option[T]` (`#148`), linear ADT ownership (`#149`), internal driver-error/PG foundations (`#151`–`#155`), and sound `borrow`/`borrow mut` (`#156`–`#159`) are landed; complete external driver `Result[T, DriverError]` wiring (`#112`), implementation-independent conformance suite (`#113`), actionable diagnostics (`#114`), shared ownership-aware IR for `--emit-rust` (`#150`), and `Option[T]` `?` / `std/option.nk` / unified `Result` ergonomics (`#162`). |
| **Step 2 — Phase 26** — Full-Cycle Agent Experience | `nokyma` | [Milestone #22](https://github.com/nokyma-lang/nokyma/milestone/22): [#90](https://github.com/nokyma-lang/nokyma/issues/90), [#91](https://github.com/nokyma-lang/nokyma/issues/91), [#92](https://github.com/nokyma-lang/nokyma/issues/92), [#93](https://github.com/nokyma-lang/nokyma/issues/93), [#163](https://github.com/nokyma-lang/nokyma/issues/163) | Fix MCP inline `std/` imports & remove `Tensor(100)` hack while adding `nokyma_test`, `nokyma_fmt` and `nokyma_stdlib` (`#163`); incremental MCP symbol/contract inspection (`#90`), machine-applicable `suggested_fix` patches (`#91`), `nokymac test --filter` + reproduction bundles (`#92`), compact architecture map (`Next.md`), and measured `Cost-to-Green` / `repair-success@3` improvement over Phase 25 baseline (`#93`). |
| **Step 3 — Phase 27 (Gate D/E)** — Backend Parity, Workload SLOs & `v1.2.0` | `nokyma`, `nokyma-playground` | [Milestone #23](https://github.com/nokyma-lang/nokyma/milestone/23): [#94](https://github.com/nokyma-lang/nokyma/issues/94), [#95](https://github.com/nokyma-lang/nokyma/issues/95), [#96](https://github.com/nokyma-lang/nokyma/issues/96), [#97](https://github.com/nokyma-lang/nokyma/issues/97)<br/>`playground`: [#17](https://github.com/nokyma-lang/nokyma-playground/issues/17) | Auto-generated `VM`/`IR`/`AOT`/`--emit-rust` matrix with explicit compile-time rejection, expanded differential suite, data-driven ergonomics polish, multi-run statistical benchmark SLOs per workload, and Linux `aarch64` seccomp-bpf isolation (`playground#17`, unblocking PR `#14`) aligned on `v1.2.0`. |
| **Phase 29 (Deferred — Post-`v1.2`)** — Native Driver Conformance & Migration | `nokyma` | [Milestone #25](https://github.com/nokyma-lang/nokyma/milestone/25): [#115](https://github.com/nokyma-lang/nokyma/issues/115) (tracking) | **Intentionally paused until `v1.2` is complete and validated with real-world applications.** Progressive migration of external Rust drivers to native `.nk` implementations passing the Phase 28 conformance suite without breaking public contracts. |

---

## Completed Milestones (Phases 1–25 ✅)

| Phase / Milestone | Verified Deliverables |
| :--- | :--- |
| **Phases 1–4** | Perceus linear memory, Liskov `interface`/`impl`, Zero-Trust capabilities, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, OpenAPI 3.1 schemas, `ConfigCap`, `JsonDoc`, 11 decoupled crates, Native AOT `-O3` SIMD, Ed25519 signed packages. |
| **Phase 5 (`#9`–`#11`)** | Machine CLI (`--lang`, `run --json`, `version --json`) and extracted standalone 8-language [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground). |
| **Phase 6 (`#12`–`#15`)** | 44 stable diagnostic codes `NK0001`–`NK2900` in 8 languages, `nokymac explain`, zero-dependency `nokyma-i18n` (13 CLDR locales, exact ISO 4217 `Money`, 22 IANA TZs with DST, plurals, ICU messages, `Accept-Language`), `ClockCap`, and bilingual EN/ES docs. |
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
