# How-To: Build an A2A (Agent-to-Agent) Service in 5 Minutes

Nokyma includes first-class **Agent-to-Agent (A2A)** primitives (`std/a2a.nk`) for discovery (`/.well-known/agent.json`), cryptographic HMAC-SHA256 attenuated Macaroons, replay protection, and HTTP/SSE streaming—while remaining interoperable with Python and TypeScript clients.

---

## 1. Scaffold an A2A Agent

```bash
nokymac new --template a2a-agent billing-agent
cd billing-agent
```

The template sets up:
- Signed `AgentCard` discovery metadata (`/.well-known/agent.json`).
- Explicit capability injection (`NetCap`, `ClockCap`, `KvStore`/`PgCap` for replay protection).
- Native `.nk` tests and configuration validation.

---

## 2. Verify & Run the Agent

```bash
# Type-check and run built-in tests
nokymac check --fix src/main.nk
nokymac test --json src/

# Serve over HTTP/SSE with mandatory Macaroon authorization
export A2A_AUTH_KEY="replace-with-strong-secret"
nokymac mcp-serve --http :8088 --auth-key "$A2A_AUTH_KEY" --require-macaroon src/main.nk
```

---

## 3. Scope Access with Attenuated Macaroons

Instead of handing out broad bearer tokens to downstream agents, Nokyma Macaroons support cryptographic caveats enforced on every request:

- `Caveat::Host` — restrict which host may accept the token.
- `Caveat::Method` — restrict allowed HTTP/RPC methods.
- `Caveat::PathPrefix` — confine calls to a specific route subtree.
- `Caveat::Capability` — grant only specific declared capabilities.
- `Caveat::ExpiresAt` — enforce deterministic expiration via `ClockCap`.

---

## 4. Call Your Nokyma Agent from Python or TypeScript

MCP and A2A are language-independent protocols. You can keep existing orchestrators in Python or TypeScript while delegating security-critical or transactional agent services to Nokyma.

See the ready-to-run polyglot SDK showcase:
- **Python & TypeScript A2A + MCP Clients**: [`nokyma-examples/mcp_a2a_polyglot/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/mcp_a2a_polyglot)
- **Full A2A + MCP + WASM Pricing Agent**: [`nokyma-examples/agent_mcp_a2a/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/agent_mcp_a2a)

---

## Next Steps
- [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM)
- [Security & Honest Boundaries](Security-and-Honest-Boundaries)
