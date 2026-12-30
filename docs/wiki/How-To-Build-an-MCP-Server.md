# How-To: Build an MCP Server in 5 Minutes

Turn any Nokyma function annotated with `/// @mcp` into a production **Model Context Protocol (MCP)** tool with automatic JSON Schema generation from refinement types and optional Macaroon authentication.

---

## 1. Define a Typed MCP Tool (`tools.nk`)

Refinement types (`where`) and contracts (`requires` / `ensures`) automatically become your tool's JSON Schema and runtime parameter validation:

```nokyma
type Quantity = Int where value >= 1 and value <= 1000
type UnitPriceCents = Int where value >= 0

/// @mcp Calculate line-item total in integer cents with 21% VAT
fn quote_line_total(qty: Quantity, unit_price_cents: UnitPriceCents) -> Int
  ensures result >= 0
{
  let subtotal = qty * unit_price_cents
  let vat = (subtotal * 21) / 100
  subtotal + vat
}
```

> **Why this matters for LLMs:** Invalid payloads (e.g., negative prices or out-of-range quantities) are rejected at the protocol boundary via unified `json_decode[T]` and refinement checks before business logic runs.

---

## 2. Verify & Inspect the Tool Contract

```bash
# Type-check and auto-fix formatting
nokymac check --fix tools.nk

# Statically inspect exported symbols and required capabilities
nokymac inspect --json tools.nk
```

Notice that `quote_line_total` requires **zero I/O capabilities** (`PURE_COMPUTATION`)—the compiler guarantees it cannot read files or make network calls.

---

## 3. Serve Over Stdio or Authenticated HTTP/SSE

### Local Stdio (for Claude Code, Cursor, Codex, Gemini CLI)
```bash
nokymac mcp-serve tools.nk
```

### Remote HTTP/SSE with Mandatory Macaroon Verification
```bash
export MCP_SECRET="replace-with-32-byte-random-secret"
nokymac mcp-serve --http :8088 --auth-key "$MCP_SECRET" --require-macaroon tools.nk
```

---

## 4. Test via JSON-RPC 2.0

```bash
# List available tools (stdio mode)
printf '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n' | nokymac mcp-serve tools.nk
```

---

## Full Working Examples & Deep Dive
- Complete MCP + A2A service with Macaroons: [`nokyma-examples/agent_mcp_a2a/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/agent_mcp_a2a)
- Full-stack PetShop app exposing `POST /mcp` alongside PostgreSQL + MongoDB CQRS: [`nokyma-examples/pet_shop/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/pet_shop)
- Contracts & MCP/A2A reference guide: [`docs/guides/mcp_a2a_contracts_guide.md`](https://github.com/nokyma-lang/nokyma/blob/main/docs/guides/mcp_a2a_contracts_guide.md)
