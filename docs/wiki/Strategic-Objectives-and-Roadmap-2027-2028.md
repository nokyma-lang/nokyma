# Strategic Objectives & Roadmap (2027–2028)

Nokyma `v3.0.0` (Edition 2027 LTS) completes the core compiler, runtime, and protocol foundation. **Our next leap is not adding dozens of new language features—it is empirical validation, frictionless developer experience, external security trust, and real-world adoption.**

---

## Core Strategic Focus

Our target market is intentionally sharp:
> **AI agents, MCP/A2A tool servers, untrusted plugin sandboxes, and security-sensitive backend services built and maintained with LLMs.**

Our North Star metric is not raw microbenchmark speed—it is:
> **Total Cost-to-Green and Total Cost of Maintaining Correct, Secure Software with AI Agents** (tokens, repair loops, verification time, escaped defects, and operational safety).

---

## Three-Horizon Roadmap

```mermaid
flowchart LR
    H1["Horizon 1 (0–3m)<br/>Validation & DX"] --> H2["Horizon 2 (3–9m)<br/>Ecosystem & Adoption"]
    H2 --> H3["Horizon 3 (9–24m)<br/>Leadership & Standards"]
```

### Horizon 1 — Short Term (0–3 Months): Validation & Consolidation
*Goal: Prove where Nokyma genuinely helps LLMs and establish external trust.*

1. **Complete live multi-model `evals/v2` benchmarks** across OpenAI, Anthropic, and Google Gemini (Nokyma vs. TypeScript, Python, Rust) and publish full raw results.
2. **Close the LLM error-learning loop**: classify the top 5 real model failure modes from live runs and fix them in syntax, diagnostics, tooling, or `llms.txt`—then re-measure.
3. **Initiate the first independent external security audit** scoped to capabilities, Perceus memory safety, cryptography, WASM isolation, MCP/A2A, and Ed25519 supply chain.
4. **Keep `v3.0.0` LTS rock-solid**: zero breaking churn, streamlined 5-minute onboarding for MCP/A2A/WASM, and reproducible CI-verified docs.

### Horizon 2 — Medium Term (3–9 Months): Ecosystem & External Adoption
*Goal: Enable third-party teams to build and operate Nokyma services independently.*

1. **Integrated Agent Platform Experience**: cohesive workflow for MCP tools, A2A discovery, identity/Macaroons, capabilities, persistence, observability, and deployment.
2. **High-Value Enterprise Integrations**: stable capability-typed interfaces for PostgreSQL, MongoDB, Redis, messaging/queues, identity providers, and cloud observability.
3. **Trusted Package Registry**: public registry with semantic versioning, Ed25519 signatures, provenance checks, capability policies, and vulnerability scanning.
4. **3–5 Open-Source Reference Applications**: complete, deployed showcases (MCP/A2A agent platform, transactional business app, workflow automation, untrusted plugin host) beyond PetShop.
5. **Independent External Adoption**: external projects, third-party integrations, and documented production case studies.

### Horizon 3 — Long Term (9–24 Months): Leadership & Semantic Collaboration
*Goal: Make Nokyma a first-choice language for agent-authored enterprise software.*

1. **Semantic Multi-Agent Collaboration**: exchange contracts, types, capability requirements, AST patches, and verification proofs over open MCP/A2A standards without passing huge raw source diffs.
2. **Recognized Security Posture**: recurring independent audits, enterprise policy controls, and verifiable execution audit trails.
3. **Independent Community & Governance**: external maintainers, open RFC process ([`GOVERNANCE.md`](https://github.com/nokyma-lang/nokyma/blob/main/GOVERNANCE.md)), and partner organizations.

---

## Guiding Decisions (What We Explicitly Will NOT Do)
- **No unmeasured language features**: every addition must target a concrete, measurable LLM, developer, or enterprise problem.
- **Pragmatic hybrid runtime**: we keep audited Rust I/O drivers where they maximize safety and speed rather than rewriting everything in Nokyma for ideological reasons.
- **Radical honesty**: no unproven superiority claims, no "zero-hallucination" guarantees, and full transparency on audit and benchmark status.

---

## Success Indicators (KPIs)

| Indicator | Target |
| :--- | :--- |
| **Multi-model LLM evaluation** | Reproducible public results across 3+ LLM families |
| **Agent productivity** | Measurable advantage in Cost-to-Green & `Repair-success@3` |
| **Code quality** | Lower or competitive Defect Escape Rate (DER) |
| **Security trust** | Completed independent security audit with published fixes |
| **Ecosystem & adoption** | Active external projects, third-party packages & production references |
| **Stability** | 24-month Edition 2027 LTS compatibility maintained |

---

## How to Get Involved
- Open an RFC: [`docs/spec/rfcs/0000-template.md`](https://github.com/nokyma-lang/nokyma/blob/main/docs/spec/rfcs/0000-template.md)
- Run or contribute `evals/v2` benchmarks: [`evals/v2/README.md`](https://github.com/nokyma-lang/nokyma/blob/main/evals/v2/README.md)
- Full engineering phase history: [`ROADMAP.md`](https://github.com/nokyma-lang/nokyma/blob/main/ROADMAP.md)
