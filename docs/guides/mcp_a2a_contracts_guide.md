# Nokyma v1.3–v1.5 Guide: Contracts, Auto-MCP, A2A Delegation, Durable Queues, Generic Traits & Sandbox/WASM

This guide demonstrates every capability delivered in Phases 31–33 (`#175`–`#183`) with copy-pasteable `.nk` code and `nokymac` commands.

---

## 1. Ed25519-Signed Inter-Agent Contracts & CI Diff (`#175`)

```bash
# Generate an Ed25519 keypair
nokymac pkg keygen

# Emit a signed contract (AST SHA-256 + JSON Schema 2020-12 + OpenAPI 3.1.0 + Ed25519 signature)
nokymac contract emit pricing_agent.nk --sign-key <64-hex-seed> --out nokyma.contract.json

# Verify contract integrity and signature (fail-closed)
nokymac contract verify nokyma.contract.json --pubkey <64-hex-pubkey>

# Reject breaking changes in CI (exit code 1 on removed functions, changed types, new required fields/capabilities)
nokymac contract diff old.contract.json nokyma.contract.json --json
```

---

## 2. Zero-Boilerplate MCP Server & A2A Agent Card (`#176`)

Annotate any public function with `/// @mcp` or `/// @a2a` — no manual JSON Schema strings needed:

```nokyma
/// @mcp
/// @a2a
/// Calculates total price in integer cents with basis-point tax.
fn quote_price_cents(base_cents: Int, tax_bps: Int) -> Int {
    return base_cents + (base_cents * tax_bps) / 10000
}
```

```bash
# Generate /.well-known/agent.json A2A Agent Card
nokymac agent-card pricing_agent.nk --name pricing-agent --version 1.3.0 --url https://agent.example.com --out agent.json

# Generate a typed .nk MCP + A2A server wrapper module
nokymac mcp-codegen pricing_agent.nk --out pricing_mcp_server.nk

# Or serve the module directly over MCP JSON-RPC 2.0 stdio with strict VM step budgets
nokymac mcp-serve pricing_agent.nk --max-steps 500000
```

---

## 3. Macaroon Capability Attenuation & Persistent Anti-Replay (`#177`)

```nokyma
import "std/a2a"

fn demo_delegation(kv: borrow KvStore, clk: borrow ClockCap) -> Bool {
    let root_key = "server-root-secret-32-bytes-ok!!"
    let tok = a2a_mint_macaroon(root_key, "tok-42", "https://api.petshop.internal")
        |> a2a_attenuate("host", "api.petshop.internal")
        |> a2a_attenuate("method", "GET")
        |> a2a_attenuate("path_prefix", "/pets")
        |> a2a_attenuate("exp_ms", "1700000060000")

    let ok = a2a_verify_macaroon(root_key, tok, "api.petshop.internal", "GET", "/pets/luna", "NetCap", 1700000010000)
    let fresh = a2a_replay_check_kv(kv, clk, "msg-uuid-1", 60000)
    return match ok {
        Result::Ok(v) => v,
        Result::Err(_) => false
    }
}
```

Key rotation & revocation in `nokyma.policy.json`:

```json
{
  "default_allow_caps": ["ClockCap"],
  "revoked_kids": ["agent-2025-old"],
  "trusted_keys": {
    "agent-2026-q1": {
      "pubkey": "<64-hex-ed25519-pubkey>",
      "status": "active",
      "not_before_ms": 1700000000000,
      "not_after_ms": 1800000000000
    }
  }
}
```

---

## 4. Durable Distributed `QueueCap` with Idempotency, Persistent DLQ & W3C `traceparent` (`#178`)

```nokyma
import "std/context"

fn demo_durable_queue(fs: borrow FsCap, rng: borrow RandCap) -> Int {
    let tp = w3c_traceparent_new(rng)
    let q = queue_open_durable(fs, "orders_queue.json", 2)
    let _enq = queue_push_idempotent(q, "{\"order_id\":\"ord-1\"}", "idem-ord-1", tp)
    let _dup = queue_push_idempotent(q, "{\"order_id\":\"ord-1\"}", "idem-ord-1", tp)
    match queue_lease(q) {
        QueueLease::QueueItem(msg) => {
            let propagated_tp = queue_msg_traceparent(msg)
            let _ctx = req_ctx_from_traceparent(propagated_tp, "en-US", "QUEUE", "/orders")
            let _ok = queue_ack(msg)
        },
        QueueLease::QueueEmpty => {}
    }
    return queue_acked_count(q)
}
```

For cross-process PostgreSQL durability (`FOR UPDATE SKIP LOCKED` + `NOTIFY` + `nokyma_queue_dlq`), swap `queue_open_durable(fs, ...)` for `queue_open_pg(pg, "orders", 3)`.

---

## 5. Generic Trait Constraints (`Eq`, `Ord`, `Hash`) (`#181`)

```nokyma
fn min_of[T: Ord](a: T, b: T) -> T {
    if a < b { return a }
    return b
}

fn fingerprint[T: Eq + Hash](a: T, b: T) -> Int {
    if a == b { return hash(a) }
    return hash(a) + hash(b)
}
```

---

## 6. Hardened OS Sandbox & Deterministic WASM Target (`#182`)

```bash
# Execute untrusted agent code under Linux rlimits + PR_SET_NO_NEW_PRIVS + seccomp-BPF + Landlock
nokymac run --sandbox --max-steps 500000 pricing_agent.nk

# Compile pure deterministic Nokyma logic to standalone WebAssembly 1.0 with fuel metering
nokymac build --target wasm --max-steps 100000 -o pricing_agent.wasm pricing_agent.nk
```
