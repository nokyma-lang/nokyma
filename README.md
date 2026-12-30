<p align="right"><strong>English</strong> | <a href="README.es.md">Español</a></p>

<p align="center">
  <img src="assets/logo.jpeg" alt="Nokyma — The AI-First Language" width="220" />
</p>

<h1 align="center">Nokyma (<code>nokymac</code> v3.0.0 — Edition 2027 LTS · Pre-Audit)</h1>

<p align="center">
  <strong>Low-Ambiguity Canonical Syntax · Explicit Capabilities · Perceus Linear Ownership · Native MCP &amp; A2A · C11 AOT (<code>-O3</code>) &amp; Sandboxed WASM</strong>
</p>

<p align="center">
  <a href="https://github.com/nokyma-lang/nokyma/wiki"><strong>📖 GitHub Wiki (5-Min How-Tos &amp; 2027–2028 Strategy)</strong></a> ·
  <a href="https://nokyma-lang.github.io/nokyma/">API Portal</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-examples">Examples</a> ·
  <a href="https://github.com/nokyma-lang/nokyma-playground">Playground</a>
</p>

> [!WARNING]
> **Status: Edition 2027 (`v3.0.0`) — Pre-External Audit.** Nokyma `v3.0.0` completes the Edition 2027 roadmap (Phases 1–59, excluding live multi-model API sweep Milestone `#35` and intentionally deferred Phase 29, see [`ROADMAP.md`](ROADMAP.md)). It ships with a [formal Edition 2027 specification](docs/spec/nokyma-edition-2027-spec.md), standalone conformance suite ([`tests/conformance_edition_2027.rs`](tests/conformance_edition_2027.rs)), open RFC & 24-month LTS [`GOVERNANCE.md`](GOVERNANCE.md), and an [external security audit scope brief](docs/spec/external-security-audit-scope.md). It has **not** yet undergone an independent external cryptographic or memory-safety audit; see [`docs/manifest.json`](docs/manifest.json) for the compiler-generated single source of truth.

```bash
# One-line install (Linux x86_64/arm64 with SHA-256 verification)
curl -fsSL https://raw.githubusercontent.com/nokyma-lang/nokyma/main/scripts/install.sh | sh
```

---

## Why Choose Nokyma `v3.0.0`?

Nokyma is built from the ground up so **AI agents and human engineers write safer, faster, zero-ambiguity software together**:

| Use Case | What Nokyma Gives You Out of the Box |
| :--- | :--- |
| **A2A (Agent-to-Agent)** | Signed `AgentCard` discovery (`/.well-known/agent.json`), cryptographic **HMAC-SHA256 attenuated Macaroons** (`Caveat::Host`/`Method`/`PathPrefix`/`Capability`/`ExpiresAt`), replay protection (`KvStore`/`PgCap`), HTTP/SSE streaming, and 1-command scaffolding (`nokymac new --template a2a-agent`). |
| **MCP (Model Context Protocol)** | Turn any `/// @mcp` function into a production MCP tool with **automatic JSON Schema from refinement types** (`type Age = Int where value >= 13 and value <= 120`), unified `json_decode[T]` validation, `nokymac mcp-serve --http --require-macaroon`, **Deep AST `v3` + atomic statement-level `nokymac patch`**, and CI-validated **GBNF constrained decoding** (`llama.cpp`, `Ollama`, `vLLM`). |
| **Full-Stack Applications** | **0.79× Go p50** (`819 req/s`) on HTTP/1.1 + `json_decode` + ACID transactions (`BytecodeVm` + audited Rust drivers, see [`ADR-001`](docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md)), **1.01× Go** on C11 AOT `-O3` compute (`0.19× Go` on zero-copy JSON), **Perceus linear ownership** (automatic `ROLLBACK` / HTTP `500` / no GC pauses), explicit `Result`/`?`, and **zero ambient authority**. |
| **Untrusted Agent Code** | Deterministic WebAssembly plugins (`nokymac build --target wasm --wasm-policy policy.json`) with **fail-closed capability approval** (`nokyma.wasm_policy.v1`), **structured JSONL audit logs**, and **unified `max_steps` + `max_memory_bytes` budgets** shared identically with `BytecodeVm`. |

---

## Verification Matrix: Compile-Time vs Runtime Guarantees

Nokyma separates **static (compile-time)** guarantees from **dynamic (runtime)** checks. This table reflects `nokymac v3.0.0`:

| Property | Enforced At | Implementation & Honest Boundaries |
| :--- | :--- | :--- |
| **Linear resource consumption (`unique`)** | **Compile time** (`TypeChecker`) + **Runtime** (`PERCEUS_DROP`) | Static use-after-move detection on `PgTx`, `KvTx`, `HttpReply`, `QueueMsg`. Unconsumed handles trigger automatic `ROLLBACK` / HTTP `500` / requeue on scope exit. |
| **Capability typing (`FsCap`, `NetCap`, `EnvCap`, …)** | **Compile time** (type signatures & `inspect`) | Functions cannot call I/O primitives without receiving the capability parameter; `nokymac inspect --json` statically extracts required & minted capabilities. |
| **Import path confinement** | **Compile time** (`frontend::loader`, `NK0203`) | `import` paths are confined to the project root, `std/`, and declared `nokyma.policy.json` dependencies (blocks `/abs`, `..`, and non-`.nk`). |
| **Refinements & contracts (`where`, `requires`, `ensures`)** | **Runtime** (IR assertions + `json_decode[T]` + MCP/A2A) + **Static** OpenAPI/JSON Schema | Enforced on function entry/exit, struct construction, and MCP/A2A payloads — **not** statically proved by an SMT solver. `nokymac contract diff` checks directional compatibility. |
| **Exhaustive `match`, Tuples, Generic ADTs & `?`** | **Compile time** (`TypeChecker`) | No `try/catch/throw` or `null`; `if`/`match` branch unification, tuple destructuring, index assignment (`m[k] = v`, `xs[i] = v`), and expression interpolation (`"{i + 1}"`) are statically type-checked. |
| **Package provenance (`Ed25519`) & WASM policy** | **Compile time** (`pkg verify`) + **Runtime** (`wasm-policy run`) | Uses audited `ed25519-dalek` + `zeroize` by default and fail-closed `nokyma.wasm_policy.v1` JSONL audit logging. *(Opt-in `--features zero-dep-crypto` is unaudited.)* |
| **TLS / HTTPS, PostgreSQL & MongoDB Auth** | **Runtime** (`nokymac run`) | Audited `rustls 0.23` (`ring`) + `webpki-roots`, PostgreSQL `SSLRequest` + `SCRAM-SHA-256`, MongoDB TLS + `SCRAM-SHA-256`. *(Opt-in `--features zero-dep-tls` is unaudited.)* |
| **Hybrid Fast-Path Architecture (`ADR-001`)** | **Explicit Runtime Boundary** | **Bytecode VM (`run`)**: all 349 I/O primitives (`0.79× Go` HTTP+TX). **C11 AOT (`--native`)**: `-O3` ELFs for compute, `Map`, zero-copy JSON, SIMD `Matrix`, `pthreads` (`1.01× Go`). **WASM (`--target wasm`)**: zero-trust sandboxed plugins with unified fuel + memory ceilings. |

---

## Edition 2027 Quick Start

```bash
# 1. Scaffold a new A2A agent, MCP server, or API service
nokymac new --template a2a-agent my-agent

# 2. Check, auto-fix, format, and run native .nk tests (JSON / JUnit)
nokymac check --fix src/main.nk && nokymac fmt --check src/main.nk
nokymac test --json std

# 3. Run the 104-task Nokyma Gym (includes 20 adversarial security oracles)
nokymac eval evals/gym/tasks.jsonl

# 4. Build & run a capability-gated WASM agent plugin with JSONL audit log
nokymac build --target wasm --wasm-policy policy.json -o plugin.wasm plugin.nk
nokymac wasm-policy run plugin.wasm --policy policy.json --audit-log audit.jsonl --json

# 5. Serve MCP + A2A over HTTP/SSE with mandatory Macaroon verification
nokymac mcp-serve --http :8088 --auth-key "$SECRET" --require-macaroon service.nk

# 6. Inspect deep AST v3 & apply atomic statement-level patches
nokymac ast --json --full src/main.nk
nokymac patch src/main.nk patch.json --check

# 7. Compile compute kernels to native -O3 ELF binary
nokymac build --native -o /tmp/fib_aot tests/fixtures/aot_benchmarks/fib_collatz.nk && /tmp/fib_aot
```

---

## Nokyma Organization Repositories

| Repository | Role |
| :--- | :--- |
| [**`nokyma-lang/nokyma`**](https://github.com/nokyma-lang/nokyma) *(this repo)* | Core compiler (`nokymac v3.0.0`), 13 workspace crates, 14 self-hosted `std/*.nk` modules, `fmt`/`lsp`/`test`/`eval`/`patch`/`wasm-policy`/`pkg`/`mcp-serve`, Edition 2027 Spec, Conformance Suite, and Versioned API Portal. |
| [**`nokyma-lang/nokyma-playground`**](https://github.com/nokyma-lang/nokyma-playground) | 8-language interactive Web Playground (`v3.0.0`) with browser-native WASM runner, interactive WASM Host sandbox, live AST `v3` & Patch inspector, and `nokyma-doc`. |
| [**`nokyma-lang/nokyma-examples`**](https://github.com/nokyma-lang/nokyma-examples) | Production showcase apps (`v3.0.0`): PetShop CQRS + Cloud Run 0 EUR/mo, `agent_wasm_plugin/` with `nokyma.wasm_policy.v1`, polyglot Python/TS A2A+MCP SDKs, and signed packages. |

---

## Roadmap, Spec & Documentation

- **Formal Spec & Governance**: [Edition 2027 Language Spec](docs/spec/nokyma-edition-2027-spec.md) · [Conformance Suite](tests/conformance_edition_2027.rs) · [External Security Audit Scope](docs/spec/external-security-audit-scope.md) · [`ADR-001` Fast I/O](docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md) · [`GOVERNANCE.md`](GOVERNANCE.md) · [`ROADMAP.md`](ROADMAP.md)
- **Interactive API Portal & Rustdoc**: [Versioned API Portal (349 primitives + 14 `std/*.nk`)](https://nokyma-lang.github.io/nokyma/) · [Compiler Rustdoc](https://nokyma-lang.github.io/nokyma/rustdoc/nokymac/index.html) · [`llms.txt`](https://nokyma-lang.github.io/nokyma/llms.txt)
- **Human Guides**: [`docs/human_ready/`](docs/human_ready/) ([Philosophy](docs/human_ready/philosophy.md) · [Tutorial](docs/human_ready/tutorial.md) · [LRM](docs/human_ready/language_reference.md) · [Benchmarks](docs/human_ready/benchmarks.md) · [Security Evidence](docs/human_ready/security_checklist_v1_1.md))
- **AI Agent Specs**: [`docs/ai_ready/`](docs/ai_ready/) ([Compact Prompt <1.5k tok](docs/ai_ready/system_prompt_compact.md) · [GBNF Grammar & Adapters](docs/ai_ready/gbnf_adapters/README.md) · [Nokyma Gym](evals/gym/README.md) · [Perceus Rules](docs/ai_ready/memory_rules.md) · [CLI & MCP](docs/ai_ready/diagnostics_and_cli.md))

## License

Dual-licensed under **MIT OR Apache-2.0**.