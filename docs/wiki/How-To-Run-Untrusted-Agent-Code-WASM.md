# How-To: Run Untrusted Agent-Generated Code in a WASM Sandbox

When an AI agent generates business logic or plugins at runtime, **functional correctness is not enough**—you must bound what that code is allowed to access, how many steps it can execute, and how much memory it can allocate.

Nokyma's WebAssembly pipeline (`nokyma.wasm_policy.v1`) enforces **fail-closed capability approval**, **deterministic resource ceilings**, and **structured JSONL audit logging**.

---

## 1. Define a Fail-Closed Policy (`policy.json`)

```json
{
  "schema": "nokyma.wasm_policy.v1",
  "allowed_capabilities": [],
  "max_steps": 100000,
  "max_memory_bytes": 1048576,
  "deny_ambient_imports": true
}
```

Any host import not explicitly approved in `allowed_capabilities` is rejected before execution starts.

---

## 2. Audit Capabilities & Compile to WebAssembly

```bash
# 1. Statically extract required capabilities from source
nokymac inspect --json plugin.nk

# 2. Compile to deterministic WASM validated against policy.json
nokymac build --target wasm --wasm-policy policy.json -o plugin.wasm plugin.nk
```

---

## 3. Execute Under Policy with JSONL Audit Logging

```bash
# Validate policy compliance without executing
nokymac wasm-policy check plugin.wasm --policy policy.json --json

# Execute with deterministic fuel/memory ceilings and structured audit log
nokymac wasm-policy run plugin.wasm \
  --policy policy.json \
  --audit-log audit.jsonl \
  --json
```

If the untrusted plugin enters an infinite loop or attempts excessive allocation, execution traps deterministically at `max_steps` / `max_memory_bytes`—using the exact same unified budget model as `BytecodeVm`.

---

## 4. Full End-to-End Showcase

Explore the complete Zero-Trust Untrusted Agent Plugin example (including Ed25519 signature verification, policy enforcement, fuel/memory trap tests, and Node.js host runner):
- [`nokyma-examples/agent_wasm_plugin/`](https://github.com/nokyma-lang/nokyma-examples/tree/main/agent_wasm_plugin)
- Try it directly in the browser: [`nokyma-playground`](https://github.com/nokyma-lang/nokyma-playground)
