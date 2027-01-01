# Nokyma — Programming Readiness & PetShop Reliability Map

**Date:** 2027-01-01  
**Baseline reviewed:** `nokymac v0.10.0-beta.2`  
**Repositories:** `nokyma`, `nokyma-examples`, `nokyma-playground`  
**Purpose:** Turn the latest programming-ergonomics and PetShop code review into an ordered, test-driven implementation plan.

> This roadmap deliberately excludes the already-tracked comparative LLM benchmark (#196), independent security audit (#268), and native-driver migration tracker (#115). It does not replace those workstreams.

---

## 1. Executive objective

Make Nokyma a language and runtime that an AI coding agent can use to build and evolve a real application over time without repeatedly discovering hidden traps in error handling, persistence, concurrency, protocol contracts, deployment instructions or developer tooling.

The plan starts with the existing architecture. It does **not** call for a rewrite of PetShop, a new framework with unnecessary layers, or a broad replacement of Rust drivers. It prioritises the places where the current application fails to use guarantees that Nokyma already provides, and then fills the gaps exposed by that exercise.

The target outcome is:

1. Expected external failures are represented as recoverable values and do not unexpectedly terminate the service.
2. PetShop's PostgreSQL schema, MongoDB projections, outbox, photos and API/MCP contracts remain correct through restarts, retries and concurrent operations.
3. Human and AI documentation always describes the actual compiler and protocol surface.
4. The Playground presents the current release rather than an archived runtime.
5. The next language/tooling improvements are justified by real application work: schema-aware SQL, middleware composition, semantic LSP operations and VM debugging.

## 2. Current baseline and evidence

The review was a static inspection of the three repositories on 2027-01-01. It did not execute Docker Compose, the compiler test suite or the PetShop E2E test. The observations below are code-level findings and must be confirmed or refined by the regression tests added under the relevant issues.

### Core compiler/runtime

- Recoverable driver operations already exist (for example PostgreSQL, MongoDB, HTTP and filesystem `*_try` APIs), as does a typed failure boundary in `src/stdlib/failure.rs` and the shared `nokyma-driver-error` crate.
- Several PetShop paths still use strict/legacy driver calls rather than the recoverable variants.
- The backend support matrix is intentionally asymmetric: Bytecode VM currently carries the full enterprise I/O surface; C AOT, Rust Emit and WASM support subsets. Application guidance must not imply backend parity where it does not exist.
- The agent-facing knowledge is not fully aligned: `integrations/agent-skill/SKILL.md` still carries an older version/protocol description, and `docs/ai_ready/system_prompt.md` contains older A2A endpoints while the compact prompt is newer.
- The existing LSP has diagnostics, hover, cross-file go-to-definition, formatting and quick-fixes; semantic completion, references/rename and a useful interactive debugger remain candidate productivity improvements.

### PetShop application

- `outbox_relay.nk` claims `PENDING` rows as `PROCESSING` and later acknowledges them. A process interrupted after the claim commit can strand an event because future claims select `PENDING` rows. The in-memory failed-aggregate guard does not coordinate separate relay processes.
- The current outbox design needs an explicit cross-worker ordering/claim contract, especially when two relay instances process events for the same aggregate.
- Photo upload/delete currently changes filesystem state and PostgreSQL metadata in separate steps. Failure between these steps can leave a stale reference or remove the last valid image.
- A runtime DDL bootstrap in `create_pet.nk` duplicates the schema in `pet_shop/migrations/001_petshop_schema.sql`. The two definitions are not equivalent, and the startup path ignores the boolean result of `init_pg_schema`.
- `petshop_list_catalog` advertises a category filter but the dispatcher returns the unfiltered catalogue.
- Unsupported currency codes currently have a fallback rate of `1.0`; this can produce a valid-looking but false quote.
- `PetQuote` mixes source minor units and target currency metadata, so consumers can associate an amount with the wrong currency.
- Public MCP `petshop_system_status` exposes operational counts while REST admin statistics require authorization. This is a policy decision that needs to be explicit and tested, not an accidental difference.
- Deployment material includes archived version references and paths that need reconciliation with the current tree.

### Playground

- The README and CI use `nokymac v0.10.0-beta.2`, but `web/docs.html` still advertises `v3.0.0`, Edition 2027 LTS and an older stdlib count/feature surface. The UI can therefore teach users an incompatible version of the language.
- The Playground CI already downloads a checksum-pinned compiler and compiles/runs snippets, so it is a natural place to automate a docs/runtime compatibility contract.

---

## 3. Phase plan and GitHub issues

Issues have been created in the owning repository. Phase numbers are recorded in the issue titles and bodies, and existing repository labels were applied. Dependencies are expressed below so work can be sequenced across repositories.

### P0 — Foundation: error semantics and persistence correctness

| Phase | Issue | Repository | Goal | Dependencies |
|---|---|---|---|---|
| 65 | [#282 — Uniform recoverable driver API](https://github.com/nokyma-lang/nokyma/issues/282) | `nokyma` | Make expected driver failures a consistent, conformance-tested `Result[_, DriverError]` contract; redact secrets; prove task/server isolation and deterministic cleanup. | None |
| 66 | [#38 — PetShop uses recoverable drivers](https://github.com/nokyma-lang/nokyma-examples/issues/38) | `nokyma-examples` | Convert PetShop external I/O to recoverable APIs; controlled readiness and HTTP errors; survive dependency failures and recover. | Phase 65 |
| 67 | [#39 — Migrations become the only schema source](https://github.com/nokyma-lang/nokyma-examples/issues/39) | `nokyma-examples` | Remove duplicate runtime DDL; use versioned migrations for fresh install, upgrade, startup verification and E2E. | None; do before schema changes in Phases 68–69 |
| 68 | [#40 — Recoverable, ordered CQRS outbox](https://github.com/nokyma-lang/nokyma-examples/issues/40) | `nokyma-examples` | Add expiring claims, recovery after crashes, cross-worker aggregate ordering, idempotency and observable DLQ replay. | Phases 65–67 |
| 69 | [#41 — Recoverable photo lifecycle](https://github.com/nokyma-lang/nokyma-examples/issues/41) | `nokyma-examples` | Make photo storage immutable/versioned and reconcile filesystem/DB failures without losing the last valid photo. | Phases 65–67 |
| 70 | [#42 — Enforce REST/MCP business contracts](https://github.com/nokyma-lang/nokyma-examples/issues/42) | `nokyma-examples` | Implement catalogue filtering, reject unsupported currencies, disambiguate quote amounts and make operational status visibility explicit. | Phases 65–66 |

**Recommended sequence:** #282 → #38 → #39 → #40 and #41 (can proceed in parallel once migration/driver foundations exist) → #42.

### P1 — Documentation and executable product coherence

| Phase | Issue | Repository | Goal | Dependencies |
|---|---|---|---|---|
| 71 | [#36 — Align Playground API portal with beta.2](https://github.com/nokyma-lang/nokyma-playground/issues/36) | `nokyma-playground` | Reconcile in-app version/feature claims and snippets with the pinned compiler; fail CI on drift. | None |
| 72 | [#283 — Synchronize agent skill and system prompts](https://github.com/nokyma-lang/nokyma/issues/283) | `nokyma` | Align Skill, full/compact prompts, `llms.txt`, API docs and wiki with one current version/protocol contract. | None |
| 73 | [#43 — Align deployment guides and config](https://github.com/nokyma-lang/nokyma-examples/issues/43) | `nokyma-examples` | Correct Cloud Run commands, version pins, dashboard paths, environment names and production assumptions in both languages. | Phase 67 for migration instructions |

**Recommended sequence:** #36, #283 and #43 can be handled independently, but changes must agree on the same release metadata and protocol source.

### P2 — Capabilities that make Nokyma easier to use for the next application

| Phase | Issue | Repository | Goal | Dependencies |
|---|---|---|---|---|
| 74 | [#44 — Bounded catalogue and adoption workflow](https://github.com/nokyma-lang/nokyma-examples/issues/44) | `nokyma-examples` | Introduce typed IDs/category/status, server-side cursor pagination and concurrency-safe, idempotent adoption. | Phases 67 and 70 |
| 75 | [#284 — Schema-aware SQL checking](https://github.com/nokyma-lang/nokyma/issues/284) | `nokyma` | RFC plus vertical slice for checking SQL table/column/parameter/result shapes against versioned migrations. | Phase 67 provides the example schema; no full ORM |
| 76 | [#285 — Typed HTTP middleware composition](https://github.com/nokyma-lang/nokyma/issues/285) | `nokyma` | Small, explicit middleware composition for context, auth, errors and tracing without ambient authority or framework ceremony. | Phase 65 error contract |
| 77 | [#286 — Semantic LSP navigation/refactors](https://github.com/nokyma-lang/nokyma/issues/286) | `nokyma` | Completion, references, rename, symbols and safe code actions with multi-file protocol tests. | None |
| 78 | [#287 — Inspectable VM debugger prototype](https://github.com/nokyma-lang/nokyma/issues/287) | `nokyma` | RFC and bounded prototype for deterministic stepping/traces, stack frames, selected locals, task identity and ownership visibility. | Phase 65 error/task semantics |

These are capability-building phases, not blockers for the PetShop reliability work. Phase 75 starts with an RFC and constrained prototype; Phase 78 is explicitly not a commitment to a complete graphical debugger.

---

## 4. Issue-by-issue quality bar

Every newly created issue includes the following requirements in its own description:

1. **Objective first:** a plain statement of the user-visible or developer-visible outcome.
2. **Evidence and scope:** current code paths and the intended change, with out-of-scope boundaries.
3. **Acceptance criteria:** observable outcomes, not just implementation tasks.
4. **Regression tests:** explicit failure cases that must be reproduced and then prevented.
5. **GitHub Actions automation:** workflow changes are part of the issue, not optional follow-up work.
6. **Artifacts and dispatch:** slower tests can expose `workflow_dispatch`; failing CI should retain relevant structured reports/logs/traces as artifacts.
7. **No external secrets in ordinary CI:** use local service containers, deterministic fault injection and local fixtures wherever possible.
8. **Cross-repository dependencies:** link the required issue and complete the prerequisite before claiming the dependent phase is done.

A linked PR should use `Closes #NN` for its owning issue. Passing an existing generic CI workflow is not enough if the issue specifically requires new regression coverage or a new automation gate.

## 5. Shared Definition of Done

A phase is complete only when all of the following are true:

- The original failure or missing behaviour has a reproducer.
- The reproducer fails before the fix and passes after it.
- Regression tests cover the failure and relevant adjacent cases.
- The required GitHub Action runs on pull requests and pushes and is green.
- Any slower/manual matrix has a documented `workflow_dispatch` path and produces retained artifacts on failure.
- `nokymac check`, `fmt`, `test`, `perms` and relevant backend checks are run where applicable.
- PetShop's E2E suite uses real PostgreSQL/MongoDB services for persistence/concurrency assertions; mocks do not replace the required integration coverage.
- Documentation, generated API data, agent prompts and examples are updated where behaviour or syntax changes.
- No undocumented capability escalation, unchecked external I/O failure or secret leakage is introduced.
- The PR describes evidence and remaining limitations honestly.

## 6. Cross-repository automation expectations

### Core repository (`nokyma`)

- Driver error conformance and task isolation tests become required CI jobs.
- Documentation drift checks validate active prompts, skill and published protocol/version metadata.
- SQL/LSP/middleware/debugger work adds deterministic compiler/runtime fixtures to the existing CI matrix.
- Slower performance or trace collection is available through `workflow_dispatch`, not made flaky in every PR.

### Examples repository (`nokyma-examples`)

- PostgreSQL 16 and MongoDB 7 remain pinned integration services.
- Migration-from-empty and migration-upgrade paths are tested.
- Outbox crash/restart/concurrency and photo failpoint/reconciliation matrices run automatically.
- REST/MCP contract tests validate actual calls, not only tool catalogue length.
- Documentation/config checks verify compiler version pins, environment-variable parity and referenced paths.

### Playground repository (`nokyma-playground`)

- Continue using the checksum-verified compiler binary pinned by CI.
- Validate the in-app docs and snippet index against that same binary.
- Keep the proxy allowlist and OS isolation/red-team tests intact.
- Ensure documentation never implies that compiler capabilities alone provide the Playground's OS process isolation.

## 7. Suggested execution waves

| Wave | Phases | Expected result |
|---|---|---|
| 1 — Recoverable boundary | 65–66 | Driver failures can be handled as values, and PetShop no longer relies on strict external I/O in service paths. |
| 2 — Data correctness | 67–69 | One schema source; outbox survives crash/concurrency; photo metadata and blobs recover consistently. |
| 3 — Contract correctness | 70 | MCP and REST contracts match implementation and expose only intended information. |
| 4 — Trustworthy developer guidance | 71–73 | Playground UI, agent instructions and deployment guides describe the same current release. |
| 5 — Application growth | 74 | PetShop demonstrates typed domain and concurrent business workflows at realistic query scale. |
| 6 — Language/tooling evolution | 75–78 | Evidence-led SQL safety, HTTP composition, LSP and debugger improvements. |

The work should proceed wave by wave. Do not start a later phase merely because an issue exists; start it when its dependencies are satisfied and the current PR queue is integrated.

## 8. Deliberately excluded existing work

The following existing issues remain separate and are not duplicated by this map:

- [nokyma#196 — Live multi-model benchmark](https://github.com/nokyma-lang/nokyma/issues/196)
- [nokyma#268 — Independent external security audit and external maintainer/user gate](https://github.com/nokyma-lang/nokyma/issues/268)
- [nokyma#115 — Native driver conformance/migration tracking](https://github.com/nokyma-lang/nokyma/issues/115)

Phase 65 improves the error contract of the current driver boundary; it does not initiate a driver rewrite. The PetShop phases are application correctness work; they do not claim independent security assurance or comparative model results.

---

## 9. Created issue index

### `nokyma`

- [#282](https://github.com/nokyma-lang/nokyma/issues/282) — Phase 65: recoverable driver failure contract.
- [#283](https://github.com/nokyma-lang/nokyma/issues/283) — Phase 72: agent skill/system prompt/docs synchronisation.
- [#284](https://github.com/nokyma-lang/nokyma/issues/284) — Phase 75: schema-aware SQL RFC/prototype.
- [#285](https://github.com/nokyma-lang/nokyma/issues/285) — Phase 76: typed HTTP middleware.
- [#286](https://github.com/nokyma-lang/nokyma/issues/286) — Phase 77: semantic LSP operations.
- [#287](https://github.com/nokyma-lang/nokyma/issues/287) — Phase 78: inspectable VM debugger prototype.

### `nokyma-examples`

- [#38](https://github.com/nokyma-lang/nokyma-examples/issues/38) — Phase 66: recoverable PetShop drivers.
- [#39](https://github.com/nokyma-lang/nokyma-examples/issues/39) — Phase 67: migrations as schema source of truth.
- [#40](https://github.com/nokyma-lang/nokyma-examples/issues/40) — Phase 68: recoverable ordered outbox.
- [#41](https://github.com/nokyma-lang/nokyma-examples/issues/41) — Phase 69: recoverable photo lifecycle.
- [#42](https://github.com/nokyma-lang/nokyma-examples/issues/42) — Phase 70: REST/MCP contract correctness.
- [#43](https://github.com/nokyma-lang/nokyma-examples/issues/43) — Phase 73: deployment docs/config parity.
- [#44](https://github.com/nokyma-lang/nokyma-examples/issues/44) — Phase 74: pagination and adoption workflow.

### `nokyma-playground`

- [#36](https://github.com/nokyma-lang/nokyma-playground/issues/36) — Phase 71: in-app docs/runtime compatibility.

---

**Review rule:** if implementation reveals a compiler/runtime defect not covered here, add a narrowly scoped issue to the owning repository, link it to the phase that exposed it, and add the reproducer to CI before proceeding.