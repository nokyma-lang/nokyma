<p align="right"><strong>English</strong> | <a href="ROADMAP.es.md">Español</a></p>

# Nokyma (`nokymac`) — Master Engineering Roadmap

> **Single strategic and technical source of truth**, synchronized with official GitHub [**Milestones**](https://github.com/nokyma-lang/nokyma/milestones) and [**Issues**](https://github.com/nokyma-lang/nokyma/issues) across `nokyma`, [`nokyma-examples`](https://github.com/nokyma-lang/nokyma-examples/milestones), and [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground/milestones).

---

## North-Star Question (Phases 21–27)

> **Can an agent deliver correct, maintainable software with lower total cost and fewer defects using Nokyma than using TypeScript, Python, or Rust?**

Every phase from **Phase 21 onward** is governed by explicit **Continuity Gates (`Gate A` – `Gate E`)** and targets the complete agent development lifecycle:

`understand → design → generate → compile → diagnose → fix → test → maintain`

```mermaid
flowchart LR
    P1_20["Phases 1–20 ✅ COMPLETED<br/>Compiler, VM, AOT, --emit-rust,<br/>Perceus, MCP, LSP, i18n, CQRS,<br/>Audited Crypto, Perf & Hygiene"]
    P21["Phase 21 · Cleanup<br/>Remove root demo/<br/>(tests/fixtures/)"]
    P22["Phase 22 · Gate A<br/>Green Playground CI,<br/>Version Pins & Crypto Precision"]
    P23["Phase 23 · Gate B<br/>OS Sandbox Isolation<br/>& HTTP Hardening"]
    P24["Phase 24 · Demo UX<br/>Interactive Browser PetShop<br/>(USER & ADMIN RBAC)"]
    P25["Phase 25 · Gate C<br/>Neutral LLM Benchmark v2<br/>(Hidden Oracles & Cost-to-Green)"]
    P26["Phase 26 · Agent UX<br/>Full-Cycle MCP, Incremental<br/>Inspect & Actionable Fix-Its"]
    P27["Phase 27 · Gate D/E<br/>Backend Parity Matrix<br/>& Workload SLOs"]

    P1_20 --> P21
    P21 --> P22
    P22 --> P23
    P22 --> P24
    P23 --> P25
    P25 --> P26
    P26 --> P27
```

---

## Active Roadmap (Phases 21–27 🚧)

| Phase / Gate | Repository | Milestone & Issues | Exit Criterion |
| :--- | :--- | :--- | :--- |
| **Phase 21** — Remove Root `demo/` | `nokyma` | [Milestone #19](https://github.com/nokyma-lang/nokyma/milestone/19): [#81](https://github.com/nokyma-lang/nokyma/issues/81), [#82](https://github.com/nokyma-lang/nokyma/issues/82), [#83](https://github.com/nokyma-lang/nokyma/issues/83) | All 11 integration tests and CI use minimal `tests/fixtures/`; root `demo/` deleted; `nokyma-examples` is the single source of truth for user examples. |
| **Phase 22 (Gate A)** — Integrity & Alignment | `nokyma`, `nokyma-playground`, `nokyma-examples` | `nokyma` [M#20](https://github.com/nokyma-lang/nokyma/milestone/20) ([#84](https://github.com/nokyma-lang/nokyma/issues/84), [#85](https://github.com/nokyma-lang/nokyma/issues/85)); `playground` [M#5](https://github.com/nokyma-lang/nokyma-playground/milestone/5) ([#6](https://github.com/nokyma-lang/nokyma-playground/issues/6), [#7](https://github.com/nokyma-lang/nokyma-playground/issues/7)); `examples` [M#4](https://github.com/nokyma-lang/nokyma-examples/milestone/4) ([#5](https://github.com/nokyma-lang/nokyma-examples/issues/5)) | Playground streaming test fixed & all 3 CIs 100% green; exact `nokymac` release + SHA256 pinned across Dockerfiles; zero version/primitive/doc drift; internal-evidence security framing. |
| **Phase 23 (Gate B)** — OS Sandbox & HTTP Hardening | `nokyma-playground` | [Milestone #6](https://github.com/nokyma-lang/nokyma-playground/milestone/6): [#8](https://github.com/nokyma-lang/nokyma-playground/issues/8), [#9](https://github.com/nokyma-lang/nokyma-playground/issues/9), [#10](https://github.com/nokyma-lang/nokyma-playground/issues/10), [#11](https://github.com/nokyma-lang/nokyma-playground/issues/11) | Uniform fail-closed OS isolation for VM and AOT; `execve`/`openat` closed via namespaces/rootfs/Landlock + per-job `pids.max`; true Slowloris deadline, strict RFC 9112 TE/trailers, bounded LRU limiter & red-team suite. |
| **Phase 24** — Browser PetShop (`USER` & `ADMIN`) | `nokyma-examples` | [Milestone #5](https://github.com/nokyma-lang/nokyma-examples/milestone/5): [#6](https://github.com/nokyma-lang/nokyma-examples/issues/6), [#7](https://github.com/nokyma-lang/nokyma-examples/issues/7), [#8](https://github.com/nokyma-lang/nokyma-examples/issues/8) | `docker compose up` serves an interactive browser UI at `http://localhost:8080` with `POST /auth/login`, `USER` (pet seeker) vs `ADMIN` (space manager) RBAC, live CQRS dashboard & full E2E coverage (`401`/`403`/`200`). |
| **Phase 25 (Gate C)** — Neutral LLM Benchmark v2 | `nokyma` | [Milestone #21](https://github.com/nokyma-lang/nokyma/milestone/21): [#86](https://github.com/nokyma-lang/nokyma/issues/86), [#87](https://github.com/nokyma-lang/nokyma/issues/87), [#88](https://github.com/nokyma-lang/nokyma/issues/88), [#89](https://github.com/nokyma-lang/nokyma/issues/89) | 24–30 realistic tasks, hidden external oracles, `tsc --strict`/`pytest`+`mypy`/`cargo test`/`nokymac`, 3 fair context arms, exact provider tokens/USD (**Cost-to-Green**), `pass@k` vs `repair-success@N`, and blind quality review across 3+ model families × 5 reps. |
| **Phase 26** — Full-Cycle Agent Experience | `nokyma` | [Milestone #22](https://github.com/nokyma-lang/nokyma/milestone/22): [#90](https://github.com/nokyma-lang/nokyma/issues/90), [#91](https://github.com/nokyma-lang/nokyma/issues/91), [#92](https://github.com/nokyma-lang/nokyma/issues/92), [#93](https://github.com/nokyma-lang/nokyma/issues/93) | Incremental MCP symbol/contract inspection, machine-applicable `suggested_fix` patches, `nokymac test --filter` + reproduction bundles, and measured `Cost-to-Green` / `repair-success@3` improvement over Phase 25 baseline. |
| **Phase 27 (Gate D/E)** — Backend Parity & Workload SLOs | `nokyma` | [Milestone #23](https://github.com/nokyma-lang/nokyma/milestone/23): [#94](https://github.com/nokyma-lang/nokyma/issues/94), [#95](https://github.com/nokyma-lang/nokyma/issues/95), [#96](https://github.com/nokyma-lang/nokyma/issues/96), [#97](https://github.com/nokyma-lang/nokyma/issues/97) | Auto-generated `VM`/`IR`/`AOT`/`--emit-rust` matrix with explicit compile-time rejection, expanded differential suite, data-driven ergonomics polish, and multi-run statistical benchmark SLOs per workload. |

---

## Completed Milestones (Phases 1–20 ✅)

| Phase / Milestone | Verified Deliverables |
| :--- | :--- |
| **Phases 1–4** | Perceus linear memory, Liskov `interface`/`impl`, Zero-Trust capabilities, PostgreSQL v3 + Outbox + MongoDB 7 CQRS, OpenAPI 3.1 schemas, `ConfigCap`, `JsonDoc`, 11 decoupled crates, Native AOT `-O3` SIMD, Ed25519 signed packages. |
| **Phase 5 (`#9`–`#11`)** | Machine CLI (`--lang`, `run --json`, `version --json`) and extracted standalone 8-language [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground). |
| **Phase 6 (`#12`–`#15`)** | 39 stable diagnostic codes `NK0001`–`NK2900` in 8 languages, `nokymac explain`, zero-dependency `nokyma-i18n` (13 CLDR locales, exact ISO 4217 `Money`, 22 IANA TZs with DST, plurals, ICU messages, `Accept-Language`), `ClockCap`, and bilingual EN/ES docs. |
| **Phase 7 (`#16`–`#20`)** | Official brand identity (`assets/logo.jpeg`), navigable **`nokymac doc` Portal v2.1**, **`nokymac fmt`**, native **`nokymac lsp`**, **`test "..."` + `assert` + `nokymac test`**, and **`nokyma.toml` / `nokyma.lock` + HTTP Ed25519 Registry**. |
| **Phase 8 (`#21`–`#24`)** | Native ordered **`Map[String, V]`**, **`?` early-propagation operator**, **TLS 1.3 `https://`** + **`ConcurrentHttpAcceptor`** + AOT `assert`, official **VS Code / Cursor** & **IntelliJ IDEA** plugins, and initial Multi-LLM Eval Harness. |
| **Phase 9 (`#25`–`#29`)** | **Versioned GitHub Pages Docs**, **Full-Stack Native AOT Runtime** (`crates/nokyma-rt-cabi`), **Enterprise Observability** (`log_json`, `metrics_prometheus`), **`GracefulShutdown` RAII**, **`PgPoolConfig`**, **`err_context`**, self-hosted `std/result.nk` & `std/collections.nk`, and Distroless `Dockerfile.aot`. |
| **Phase 10 (`#30`–`#33`)** | **Core Docs Decoupled (`std/` only)**, Minimal `NetCap` TCP Kernel + **`import "std/..."`** + native `std/http_client.nk` & `std/resp.nk`, Zero-Reflection inline `where` validation (`std/validation.nk`), and Live Native AOT HTTP Server. |
| **Phases 11–12 (`v1.0.0`)** | Enterprise AuthN/AuthZ (`std/auth.nk` HS256 JWT + RBAC, `RequestContext`), generics & closures, AOT multithreading (`pthreads`), SQL migrations (`nokymac migrate`), stack traces & profiler, `v1.0.0` GA. |
| **Phases 13–15** | Sandbox containment & radical honesty, type/Perceus soundness & audited crypto/TLS defaults (`ed25519-dalek`, `zeroize`, `rustls`), LLM ergonomics, module namespaces, multi-file LSP & golden paths. |
| **Phases 16–17** | `--emit-rust` enterprise escape hatch, `llms.txt` failure-first corpus, Wycheproof Ed25519 test vectors & optional experimental zero-dep crypto/TLS isolation. |
| **Phases 18–19** | VM memory optimization, `Map` hash table optimization, zero-copy JSON AOT, isolated `/usr/bin/time` RSS measurement, and performance regression gates. |
| **Phase 20 (`v1.1.0+`)** | Engineering hygiene (`rustfmt` + `clippy -D warnings` in CI), user generic ADTs & `Result[T, E]`, AOT per-task `setjmp` isolation, MongoDB SCRAM-SHA-256 auth, `NK0203` out-of-root import diagnostics, `suggested_fix` improvements, PetShop fail-closed `NOKYMA_STAGE=prod` + decoupled Outbox relay, and bilingual EN/ES `docs/` standardization. |
