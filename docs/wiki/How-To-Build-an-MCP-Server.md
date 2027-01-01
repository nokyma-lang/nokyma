# How-To: Build an MCP Server (`2026-07-28`) in 5 Minutes

Turn any Nokyma function annotated with `/// @mcp` into a **Model Context Protocol (`2026-07-28`)** tool with automatic JSON Schema (`$defs` + refinements), static capability verification (`nokymac perms`), and loopback-default HTTP transport.

---

## 1. Define a Typed MCP Tool (`tools.nk`)

Refinement types (`where`) and contracts (`requires` / `ensures`) automatically become your tool's JSON Schema and runtime boundary validation:

```nokyma
type Quantity = Int where value >= 1 and value <= 1000
type UnitPriceCents = Int where value >= 0

/// @mcp Calculate line-item total in integer cents with 21% VAT
fn quote_line_total(qty: Quantity, unit_price_cents: UnitPriceCents) -> Int
    ensures result >= 0
{
    let subtotal = qty * unit_price_cents
    let vat = (subtotal * 21) / 100
    return subtotal + vat
}
```

> **Why this matters for LLMs:** Invalid payloads (negative prices, out-of-range quantities, missing fields) are rejected at the protocol boundary before business logic runs — and `quote_line_total` requires **zero OS capabilities**.

---

## 2. Verify & Audit Permissions Before Serving

```bash
# Type-check and auto-fix any syntax drift
nokymac check --fix tools.nk

# Confirm zero OS capabilities (PURE_COMPUTATION)
nokymac perms tools.nk --json
```

---

## 3. Serve Over Local `stdio` or Loopback HTTP (`127.0.0.1`)

### Local `stdio` (Claude Code, Cursor, Codex, Gemini CLI)
```bash
nokymac mcp-serve tools.nk
```

### Loopback HTTP (`127.0.0.1` by default — Closed by Design)
```bash
nokymac mcp-serve tools.nk --http 127.0.0.1:8088 --name pricing-mcp --version 0.10.0-beta.4
```

To expose beyond loopback, Nokyma fails closed unless you explicitly opt in with authentication and a strict `Origin` allowlist:

```bash
export MCP_SECRET="replace-with-32-byte-random-secret"
nokymac mcp-serve tools.nk \
  --http 0.0.0.0:8088 \
  --allow-public-bind \
  --auth-key "$MCP_SECRET" \
  --require-macaroon \
  --allow-origin https://app.example.com
```

---

## 4. Test via JSON-RPC 2.0 (`MCP 2026-07-28`)

```bash
# List available tools + JSON Schemas (stdio mode)
printf '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n' | nokymac mcp-serve tools.nk

# Call the tool
printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"quote_line_total","arguments":{"qty":3,"unit_price_cents":1000}}}\n' | nokymac mcp-serve tools.nk
```

---

## Full Working Examples & Next Steps
- **CI Permission Gates & Executor SDKs (TS/Python)**: [CI Permission Gates & Executor SDKs](How-To-CI-Perms-and-Executor-SDKs)
- **Complete MCP + A2A service with Macaroons**: [`nokyma-examples/agent_mcp_a2a/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/agent_mcp_a2a)
- **Full-Stack PetShop Reference App (`POST /mcp` in `mcp_tools.nk`)**: [PetShop File-by-File Guide](https://github.com/nokyma-lang/nokyma-examples/wiki/PetShop-Architecture-and-File-by-File-Guide)
