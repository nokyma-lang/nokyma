# Next

Deferred follow-up work. This is a parking note, not a commitment to start these tasks immediately.

## LLM-first developer experience

Nokyma should be understandable and diagnosable by an LLM that has no prior project-specific knowledge. This is part of the language's LLM-first design, not merely a documentation improvement.

### Problem observed

Recent AOT ownership and cleanup work exposed two related sources of friction:

- Understanding a real runtime/ownership defect required project-specific knowledge of the compiler pipeline, generated C, Perceus, task scopes, cleanup frames, and `longjmp` behavior.
- Repeated CI failures caused by Rust formatting were diagnosed inefficiently. A formatting failure should be classified immediately and corrected from the exact formatter output, rather than treated as a Nokyma semantic or runtime defect.

The lesson is not that Rust is inherently too difficult for an LLM. The process must distinguish language/tooling failures from Nokyma defects, while making Nokyma's architecture and invariants discoverable.

### Candidate work

1. **LLM-oriented architecture map**
   - Explain the compiler pipeline: lexer, parser, type checker, IR, Perceus, code generation, runtimes, and backends.
   - Show component boundaries, data flow, and backend capability differences.
   - Identify authoritative documents and the source of truth for each area.

2. **Explicit contracts and invariants**
   - Document ownership and lifetime rules, temporary values, cleanup, task scopes, failure propagation, cancellation, and resource release.
   - State what each subsystem guarantees, what it does not guarantee, and where those guarantees are enforced.
   - Include focused examples and links to the tests that protect each invariant.

3. **Structured, actionable diagnostics**
   - Where practical, expose the failing phase, error category, source location, relevant context, and likely next diagnostic step.
   - Keep compiler, runtime, backend, and external-tool failures distinguishable.

4. **Agent-oriented validation workflow**
   - Classify failures as formatting/lint, build, unit test, integration test, runtime, semantic, or architectural.
   - Make the recommended next action explicit and preserve the original diagnostic.
   - Run cheap deterministic checks early (including formatter and linter checks) before expensive CI stages.
   - Require evidence from the latest commit before declaring a fix complete.

### Guiding principle

Do not solve this by indiscriminately adding more documentation. Make the smallest authoritative set of architecture, contract, and diagnostic information easy for an unfamiliar agent to discover and trust.

### Status (Phase 26)

Initial authoritative deliverables shipped:
- Compact LLM-oriented compiler architecture & invariants map: [`docs/ai_ready/compiler_architecture_map.md`](docs/ai_ready/compiler_architecture_map.md) (paths verified in CI by `scripts/check_docs_drift.py`).
- Structured, machine-applicable diagnostics (`NK25xx` runtime categories + `NK1205`/`NK1001`/`NK1002`/`NK1003` `suggested_fix` patches with `title` & `applicability`), `nokymac check --fix`, deterministic `--repro-dir` bundles, and 10-tool MCP repair loop (`nokyma_apply_fix`, `nokyma_repro`, `nokyma_test`, `nokyma_fmt`, `nokyma_stdlib`, incremental `nokyma_inspect`).
- Revisit in Phase 27 only if live multi-model `evals/v2` telemetry exposes additional architectural friction.
