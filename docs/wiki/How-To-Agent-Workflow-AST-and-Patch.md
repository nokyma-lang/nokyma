# How-To: Agent Workflow with Deep AST & Atomic Patching

> Bare `check --fix` may leave partial changes. See [Atomic fixes](Atomic-Fixes) for preview and guarded writes in beta source builds.

One of Nokyma's strongest differentiators for AI coding agents is moving beyond fragile raw-text search-and-replace diffs to **structured semantic inspection, atomic AST patching, and deterministic verification**.

```mermaid
flowchart LR
    A["1. inspect --index --json"] --> B["2. impact / ast --json --full"]
    B --> C["3. patch --check"]
    C --> D["4. check --fix + fmt"]
    D --> E["5. test --json"]
```

---

## 1. Index Symbols & Capabilities Without Reading Whole Files

Agents save context tokens by querying the compiler's structured symbol and capability index first:

```bash
# Lightweight symbol & capability index
nokymac inspect --index --json src/main.nk

# Full AST v3 representation with spans and node IDs
nokymac ast --json --full src/main.nk
```

---

## 2. Check Impact Before Editing

Before modifying a function signature, contract, or type refinement, check downstream impact and directional contract compatibility:

```bash
# Analyze call-graph / dependency impact
nokymac impact --json src/main.nk

# Check directional compatibility of contract/refinement changes
nokymac contract diff old_service.nk new_service.nk
```

---

## 3. Apply Atomic Statement-Level Patches (`nokymac patch`)

Instead of rewriting an entire file (where an LLM might accidentally drop comments, imports, or unrelated functions), apply a targeted structural patch and dry-run it with `--check`:

```bash
# Dry-run structural patch validation
nokymac patch src/main.nk patch.json --check

# Apply atomically once validated
nokymac patch src/main.nk patch.json
```

---

## 4. Close the Loop: Auto-Fix, Format & Targeted Tests

```bash
# Type-check with structured NKxxxx diagnostics and machine-applicable fixes
nokymac check --fix src/main.nk

# Canonical formatting (zero style ambiguity)
nokymac fmt --check src/main.nk

# Run filtered tests with machine-readable JSON or JUnit output
nokymac test --filter pricing --json src/
```

If a test fails, pass `--repro-dir /tmp/repro` to generate a deterministic reproduction bundle for the agent to diagnose without guessing.

---

## Live Demo & Reference
- Interactive AST `v3` & Patch script: [`nokyma-examples/agent_mcp_a2a/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/agent_mcp_a2a) (`demo_ast_patch.sh`)
- CLI & `NKxxxx` diagnostic JSON schema: [`docs/ai_ready/diagnostics_and_cli.md`](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/diagnostics_and_cli.md)
- Compiler architecture map for agents: [`docs/ai_ready/compiler_architecture_map.md`](https://github.com/nokyma-lang/nokyma/blob/main/docs/ai_ready/compiler_architecture_map.md)
