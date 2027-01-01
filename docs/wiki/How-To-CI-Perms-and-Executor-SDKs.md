# How-To: CI Permission Gates & Embeddable Executor SDKs

Stop silent privilege escalation in Pull Requests and execute LLM-generated code safely from **TypeScript** or **Python** with pre-execution permission manifests.

---

## 1. Block Capability Escalation in GitHub Actions (`nokymac perms`)

Generate a static capability baseline once for your service entrypoint:

```bash
nokymac perms src/server.nk --json > perms.baseline.json
git add perms.baseline.json
```

Add this 4-line step to `.github/workflows/ci.yml`:

```yaml
- name: Enforce zero capability escalation
  run: |
    nokymac check src/server.nk
    nokymac perms src/server.nk --fail-on-escalation perms.baseline.json
```

If a PR (human or AI-generated) introduces a new capability (for example, adding `NetCap` or `FsCap` to a previously pure module), `nokymac perms` exits non-zero and prints the exact escalated capabilities and functions.

See a live production-style example in [`nokyma-examples/pet_shop/petshop_perms.baseline.json`](https://github.com/nokyma-lang/nokyma-examples/blob/main/pet_shop/petshop_perms.baseline.json).

---

## 2. Import Any MCP Server as Typed Nokyma Bindings

Turn any live MCP `2026-07-28` server or static `tools.json` into a typed `.nk` module with `$defs` structs, `where` refinements, and explicit `NetCap`:

```bash
nokymac mcp import tools.json --out generated_tools.nk
nokymac check generated_tools.nk
```

---

## 3. Run Agent-Written Code via `nokymac mcp-executor`

`nokymac mcp-executor` exposes just **2 tools** (`search` + `execute`) over MCP `stdio`, keeping agent context tiny while auditing every submitted `.nk` program before execution:

```bash
nokymac mcp-executor \
  --tools tools.json \
  --allow-caps PURE_COMPUTATION \
  --max-steps 50000 \
  --audit-log /tmp/nokyma-audit.jsonl
```

On every `execute` call, the executor:
1. Parses and type-checks the `.nk` code statically (`P0-1` bans all ambient I/O).
2. Builds a human-readable pre-execution permission manifest.
3. Rejects fail-closed if requested capabilities exceed `--allow-caps`.
4. Executes under strict `--max-steps` / `--max-alloc` budgets and appends a structured record to `--audit-log`.

---

## 4. Embed from TypeScript (`@nokyma/executor`) — Zero Dependencies

```ts
import { NokymaExecutor } from "./integrations/sdk-ts/src/index.js";

const exec = new NokymaExecutor({
  nokymacBin: "nokymac",
  allowCaps: ["PURE_COMPUTATION"],
  maxSteps: 50_000,
});

const result = await exec.execute(`
  fn main() -> Int {
      let total = 21 * 2
      return total
  }
`);

console.log(result.ok, result.permission_manifest, result.output);
```

Full SDK & tests: [`integrations/sdk-ts/`](https://github.com/nokyma-lang/nokyma/tree/main/integrations/sdk-ts).

---

## 5. Embed from Python (`nokyma-executor`) — Zero Dependencies

```python
from nokyma_executor import NokymaExecutor

executor = NokymaExecutor(
    nokymac_bin="nokymac",
    allow_caps=["PURE_COMPUTATION"],
    max_steps=50_000,
)

res = executor.execute("""
fn main() -> Int {
    return 40 + 2
}
""")

print(res["ok"], res["permission_manifest"], res["output"])
```

Full SDK & tests: [`integrations/sdk-python/`](https://github.com/nokyma-lang/nokyma/tree/main/integrations/sdk-python).

---

## 6. See It Stop a Real Prompt-Injection Attack

Run the reproducible side-by-side demo comparing ambient Node/Python execution vs. Nokyma's static capability gate:

```bash
python3 examples/prompt_injection_demo/run_demo.py
```

Source: [`examples/prompt_injection_demo/`](https://github.com/nokyma-lang/nokyma/tree/main/examples/prompt_injection_demo).
