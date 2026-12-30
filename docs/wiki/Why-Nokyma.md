# Why Nokyma?

> **The short version:** Nokyma is designed so AI agents can write, modify, and operate backend services and agent tools with **less ambiguity**, **compiler-enforced capability boundaries**, and **faster verification loops**.

---

## The Problem with Traditional Languages for AI-Generated Code

Traditional languages were designed for human authors. When LLMs generate code in those languages, three structural problems show up repeatedly:

1. **High syntactic ambiguity:** Multiple idioms for the same task lead models to mix patterns across frameworks, versions, and paradigms.
2. **Ambient authority by default:** Any generated function can silently open sockets, read environment variables, or touch the filesystem unless wrapped in external sandboxes.
3. **Brittle text-level editing:** Agents modify large codebases via fragile string replacements instead of structured semantic operations.

---

## How Nokyma Addresses This

| Dimension | What Nokyma Does Differently |
| :--- | :--- |
| **Reducing generation errors** | Canonical syntax, static typing with generics, refinement types (`where`), `requires`/`ensures` contracts, explicit `Result`/`Option`/`?` (no `null`, no exceptions), and stable `NKxxxx` diagnostics with machine-applicable `suggested_fix`. |
| **Bounding what generated code can do** | Explicit capabilities (`FsCap`, `NetCap`, `PgCap`, `MongoCap`, `EnvCap`) passed in function signatures—zero ambient authority. Perceus linear ownership ensures resources like `PgTx` and `HttpReply` are deterministically released (`ROLLBACK` / HTTP `500`) on scope exit. |
| **Semantic agent editing** | `nokymac inspect`, `impact`, `ast --json --full`, and atomic `nokymac patch` let agents query symbols and apply structural edits without brittle text diffs. |
| **Native MCP & A2A** | Turn `/// @mcp` functions into JSON-RPC tools with automatic JSON Schema from refinement types, and serve authenticated A2A agents with HMAC-SHA256 attenuated Macaroons and HTTP/SSE streaming. |
| **Hybrid performance without JIT risk** | `BytecodeVm` + memory-safe Rust I/O drivers (`0.79x Go` p50 on HTTP+TX), C11 AOT (`-O3`) for pure compute (`1.01x Go`), and deterministic WASM for untrusted plugins—with zero runtime `W^X` JIT attack surface. |

---

## When to Choose Nokyma Today — and When Not To

We follow a policy of **radical honesty**. Nokyma is not trying to replace Python, TypeScript, Go, or Rust everywhere.

### Strong Fit Today
- **MCP tool servers** where parameter validation (refinement types → JSON Schema) and explicit capabilities matter.
- **A2A autonomous agents** requiring signed discovery (`AgentCard`), attenuated Macaroon authorization, and polyglot Python/TypeScript client interop.
- **Sandboxed execution of untrusted / agent-generated plugins** via capability-gated WebAssembly (`nokyma.wasm_policy.v1`) with deterministic step and memory budgets.
- **Transactional microservices** where linear ownership (`unique PgTx`) prevents leaked transactions and ambient I/O.

### Not the Right Fit Yet (Honest Limitations)
- **Projects needing a massive third-party package ecosystem** (e.g., ML training frameworks, hundreds of SaaS SDKs) — Nokyma's ecosystem is still early.
- **Regulated deployments requiring a completed third-party security certification today** — Nokyma `v3.0.0` is currently **Pre-External Audit** (see [Security & Honest Boundaries](Security-and-Honest-Boundaries)).
- **Teams requiring proven multi-model LLM cost superiority before experimenting** — Our `evals/v2` multi-model benchmark infrastructure is built, and live comparative runs across OpenAI, Anthropic, and Google Gemini are our top short-term priority (see [Benchmarks & LLM Evals](Benchmarks-and-LLM-Evals)).

---

## Next Steps
- Try it in 3 minutes: [Quickstart & LLM IDE Setup](How-To-Quickstart-and-LLM-Setup)
- Build your first tool server: [Build an MCP Server](How-To-Build-an-MCP-Server)
- Read the 2027–2028 strategy: [Strategic Objectives (2027–2028)](Strategic-Objectives-and-Roadmap-2027-2028)
