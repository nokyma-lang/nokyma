# How-To: Build an A2A `1.0` Agent Service in 5 Minutes

Nokyma includes first-class **Agent-to-Agent (A2A `1.0`)** primitives (`std/a2a.nk`) serving discovery at `/.well-known/agent-card.json` and JSON-RPC methods `SendMessage`, `GetTask`, and `CancelTask` — with cryptographic HMAC-SHA256 attenuated Macaroons and full Python/TypeScript interoperability.

---

## 1. Scaffold an A2A `1.0` Agent

```bash
nokymac new --template a2a-agent billing-agent
cd billing-agent
```

The template sets up:
- **A2A `1.0` Agent Card** discovery metadata (`/.well-known/agent-card.json`).
- **Root-only capability injection** (`NetCap`, `ClockCap`, `KvStore`/`PgCap` for replay protection).
- Native `.nk` tests and static permission auditing (`nokymac perms`).

---

## 2. Verify, Audit Permissions & Serve

```bash
# Type-check, audit capabilities, and run built-in tests
nokymac check --fix src/main.nk
nokymac perms src/main.nk --json
nokymac test --json src/

# Serve locally on loopback (default)
nokymac mcp-serve src/main.nk --http 127.0.0.1:8088 --name billing-agent --version 0.10.0-beta.2

# Or bind publicly with mandatory Macaroon authorization + strict Origin allowlist
export A2A_AUTH_KEY="replace-with-32-byte-random-secret"
nokymac mcp-serve src/main.nk \
  --http 0.0.0.0:8088 \
  --allow-public-bind \
  --auth-key "$A2A_AUTH_KEY" \
  --require-macaroon \
  --allow-origin https://orchestrator.example.com
```

Verify discovery in 1 command:

```bash
curl -fsSL http://127.0.0.1:8088/.well-known/agent-card.json
```

---

## 3. Scope Access with Attenuated Macaroons

Instead of handing out broad bearer tokens to downstream agents, Nokyma Macaroons enforce cryptographic caveats on every request:

- `Caveat::Host` — restrict which host may accept the token.
- `Caveat::Method` — restrict allowed HTTP/RPC methods.
- `Caveat::PathPrefix` — confine calls to a specific route subtree.
- `Caveat::Capability` — grant only specific declared capabilities.
- `Caveat::ExpiresAt` — enforce deterministic expiration via `ClockCap`.

---

## 4. Call Your Nokyma Agent from Python or TypeScript

MCP `2026-07-28` and A2A `1.0` are language-independent protocols. Keep existing orchestrators in Python or TypeScript while delegating security-critical agent services to Nokyma:

- **Python & TypeScript A2A `1.0` + MCP `2026-07-28` Clients**: [`nokyma-examples/mcp_a2a_polyglot/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/mcp_a2a_polyglot)
- **Full A2A + MCP + WASM Pricing Agent**: [`nokyma-examples/agent_mcp_a2a/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/agent_mcp_a2a)

---

## Next Steps
- [CI Permission Gates & Executor SDKs](How-To-CI-Perms-and-Executor-SDKs)
- [Run Untrusted Agent Code (WASM)](How-To-Run-Untrusted-Agent-Code-WASM)
- [Security & Honest Boundaries](Security-and-Honest-Boundaries)
