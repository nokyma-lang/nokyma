# Strategic Objectives & Gated Roadmap (2027–2028)

Nokyma reset its versioning to **`v0.9.0-alpha.1`** (retiring premature LTS claims) and organized all upcoming work behind **three measurable Gates**. We do not advance to the next Gate until the current Gate's exit criterion is met.

```mermaid
flowchart LR
    G1["Gate 1 · v0.9.0 (Jan–Mar 2027)<br/>Make Promises True<br/>0 P0s + Benchmark"] --> G2["Gate 2 · v0.10.0 (Apr–Sep 2027)<br/>Agent MCP Executor<br/>Measured Win or Pivot"]
    G2 --> G3["Gate 3 · v1.0.0 (Oct 2027–Dec 2028)<br/>Enterprise & True 1.0<br/>3 Prod Users + 2 Audits"]
```

---

## Gate 1 — Short Term (Jan–Mar 2027): *"Make What We Promise True"* (`v0.9.0`)

Feature freeze on non-core surface. Close all reproduced P0/P1 defects:

1. **Phase 60 (Done — `v0.9.0-alpha.1`)**: Publish P0 security advisory in READMEs, reset versioning to `0.9.0-alpha.1`, retire premature LTS, and deploy auto-synced Docs-as-Code Wikis across all 3 repos.
2. **Phase 61 (Done — `v0.9.0-alpha.2`, [Milestone #57](https://github.com/nokyma-lang/nokyma/milestone/57))**:
   - ✅ **P0-1 ([#253](https://github.com/nokyma-lang/nokyma/issues/253))**: Eliminated ambient capability constructors; root capabilities enter only via `main`.
   - ✅ **P0-2 ([#254](https://github.com/nokyma-lang/nokyma/issues/254))**: Definite-return analysis across all paths + typechecker fuzzing.
   - ✅ **[#255](https://github.com/nokyma-lang/nokyma/issues/255)**: `nokymac perms <file> --json` static permission manifest & CI escalation check.
   - ✅ **[#256](https://github.com/nokyma-lang/nokyma/issues/256)**: Permanent adversarial `tests/redteam_soundness.rs` suite in `cargo test`.
3. **Phase 62 (Done — `v0.9.0-alpha.3`, [Milestone #58](https://github.com/nokyma-lang/nokyma/milestone/58))**:
   - ✅ **P0-3 ([#257](https://github.com/nokyma-lang/nokyma/issues/257))**: Complete `$defs` for MCP struct schemas and optional defaulted parameters.
   - ✅ **P0-4 ([#258](https://github.com/nokyma-lang/nokyma/issues/258))**: Unified `mcp` + `mcp-serve` onto MCP `2026-07-28` (`server/discover` + stateless) and upgraded A2A to `1.0` (`/.well-known/agent-card.json`, `SendMessage`/`GetTask`/`CancelTask`).
   - ✅ **P1-5 ([#259](https://github.com/nokyma-lang/nokyma/issues/259))**: HTTP bound to `127.0.0.1` by default, strict `Origin` allowlist validation, wildcard CORS removed.
4. **Phase 63 (Engineering Done — `v0.9.0-rc.1`, [Milestone #59](https://github.com/nokyma-lang/nokyma/milestone/59) closed; live `#196` pending for final `v0.9.0`)**:
   - ✅ **P1-6 ([#260](https://github.com/nokyma-lang/nokyma/issues/260))**: Exact token-level spans, clean struct immutability diagnostic (no Rust AST dump), zero `--lang en` Spanish leaks, compound assignments (`+=`, `-=`, `*=`, `/=`), and generic `Map[K, V]` keys.
   - ✅ **[#261](https://github.com/nokyma-lang/nokyma/issues/261)**: Executable docs CI gate (`scripts/test_doc_snippets.py`) compiling doc/prompt snippets in CI.
   - ✅ **[#262](https://github.com/nokyma-lang/nokyma/issues/262)**: Non-core surface explicitly frozen (`rust_emit`, SFTP, Email, MongoDB, Tensor, and 6 extra locales—EN+ES active until post-Gate 2).
   - ✅ **P1-7 ([#263](https://github.com/nokyma-lang/nokyma/issues/263))**: Sanitized `evals/v2` v2.1 (26 tasks / 104 suites, explicit expected filenames in every prompt, new MCP/security multi-module tasks `t25` & `t26`, plus single-token Hugging Face `HF_TOKEN` provider).
   - ⏳ **Live Sweep ([#196](https://github.com/nokyma-lang/nokyma/issues/196), [#197](https://github.com/nokyma-lang/nokyma/issues/197))**: Execute live 3-family × 5-rep comparative benchmark vs TypeScript & Python once external API keys (or `HF_TOKEN`) are configured.

> **Gate 1 Exit Criterion:** Zero open P0s + raw comparative benchmark published (whatever the outcome).

---

## Gate 2 — Medium Term (Apr–Sep 2027): *"The Best Place to Run Agent Code"* (`v0.10.0-beta.2` → `v0.10.0`)

Tracked in [Milestone #60](https://github.com/nokyma-lang/nokyma/milestone/60):
- ✅ `nokymac mcp import <server|tools.json>` generating typed `.nk` tool bindings with `$defs` structs, refinement types, and explicit capabilities ([#264](https://github.com/nokyma-lang/nokyma/issues/264)).
- ✅ 2-tool MCP Executor (`nokymac mcp-executor`: `search` + `execute`) with human-readable pre-execution permission manifest, WASM eligibility, fail-closed capability ceiling, and JSONL audit log ([#265](https://github.com/nokyma-lang/nokyma/issues/265)).
- ✅ Embeddable zero-dependency TypeScript (`@nokyma/executor`) & Python (`nokyma-executor`) SDKs ([#266](https://github.com/nokyma-lang/nokyma/issues/266)).
- ✅ Side-by-side prompt-injection demo (`examples/prompt_injection_demo/`, post P0-1, [#267](https://github.com/nokyma-lang/nokyma/issues/267)).
- ✅ **Phase 64b (`v0.10.0-alpha.2`)**: 100% green CI across all 3 repositories + complete P0-1 root-only capability migration in benchmarks & live-DB tests ([Milestone #62](https://github.com/nokyma-lang/nokyma/milestone/62)).
- ✅ **Phase 64c (`v0.10.0-alpha.3`)**: Zero-shot LLM ergonomics — functional struct update (`s with { field: val }`), canonical `not` + deterministic 0-turn `nokymac check --fix` for `!`, single quotes, `module::Type`/`module::fn`, and `s.field = val`, plus calibrated LLM prompts & Arm B ([Milestone #63](https://github.com/nokyma-lang/nokyma/milestone/63)).
- ✅ **Phase 64d (`v0.10.0-beta.1`)**: Performance & test hardening — Swiss-style H2 `NkMap` + inline scalar Perceus RC (`compute_collatz` AOT `84.0 ms` ≈ Go `83.8 ms`, `json_parse` `11.3 ms` = `5.2×` Go), 3-way VM/AOT/WASM differential fuzzing, 32 adversarial red-team exploits, and Python/TS SDKs + prompt-injection demo automated in CI ([Milestone #64](https://github.com/nokyma-lang/nokyma/milestone/64)).
- ✅ **Phase 64e (`v0.10.0-beta.2`)**: **PetShop Reference App & File-by-File Wiki** — P0-1 root-only capabilities across `pet_shop/` and `golden_*`, CI `nokymac perms --fail-on-escalation` gate, modular `mcp_tools.nk` (`MCP 2026-07-28`), dedicated `<75ms` `petshop_test.nk` (6 tests), and complete [File-by-File Wiki Guide](https://github.com/nokyma-lang/nokyma-examples/wiki/PetShop-Architecture-and-File-by-File-Guide) ([Milestone #65](https://github.com/nokyma-lang/nokyma/milestone/65)).
- ✅ **Phase 64f (Part 1) & Wave 0 (Phases 71–72)**: Zero-friction executable Wiki How-Tos ([#280](https://github.com/nokyma-lang/nokyma/issues/280)), 4 Guided Playground Tracks (`playground#35`), and full AI-entry-point / Playground API portal synchronization (`SKILL.md`, `system_prompt.md`, `web/docs.html`, [#283](https://github.com/nokyma-lang/nokyma/issues/283), `playground#36`). Community Launch Kit ([#281](https://github.com/nokyma-lang/nokyma/issues/281)) remains parked until Waves 1–4 harden application reliability.
- 🚧 **Waves 1–4 (Phases 65–70, 73–74, 76 · `v0.10.0-beta.3` → `v0.10.0-beta.5`)**: Uniform recoverable `*_try` driver boundary ([#282](https://github.com/nokyma-lang/nokyma/issues/282), `examples#38`), single-source migrations (`examples#39`), crash-safe ordered outbox (`examples#40`), recoverable photo saga (`examples#41`), strict REST/MCP contracts & O(1) `/metrics` (`examples#42`), deployment parity (`examples#43`), typed HTTP middleware ([#285](https://github.com/nokyma-lang/nokyma/issues/285)), and concurrency-safe PetShop adoption workflow (`examples#44`).
- ⏸️ **Stand-By Backlog (Phases 75, 77, 78)**: Schema-aware SQL ([#284](https://github.com/nokyma-lang/nokyma/issues/284)), semantic LSP ([#286](https://github.com/nokyma-lang/nokyma/issues/286)), and VM debugger prototype ([#287](https://github.com/nokyma-lang/nokyma/issues/287)) — deferred until Waves 1–4 and `#196` complete.
- ⏳ Independent external security audit + 2nd maintainer + 3 external users ([#268](https://github.com/nokyma-lang/nokyma/issues/268)).

> **Gate 2 Exit Criterion:** Measurable advantage vs TypeScript in MCP orchestration (lower cost-to-green OR fewer escaped defects) and zero privilege escalations. If not achieved, pivot to offering the capability model + executor for a TypeScript subset.

---

## Gate 3 — Long Term (Oct 2027–Dec 2028): *"Enterprise & True `1.0.0`"* (`v1.0.0`)

Tracked in [Milestone #61](https://github.com/nokyma-lang/nokyma/milestone/61) ([#269](https://github.com/nokyma-lang/nokyma/issues/269)):
- Enterprise integrations (OIDC, OpenTelemetry, queues, managed secrets, Kubernetes), signed package registry with mandatory capability ceilings, durable workflows, and true `1.0.0` stable release.

> **Gate 3 Exit Criterion:** >= 3 external production deployments and >= 2 closed independent security audits.
