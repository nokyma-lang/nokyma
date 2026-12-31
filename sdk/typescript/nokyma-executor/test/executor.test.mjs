import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { NokymaExecutor } from "../index.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "../../../..");
const nokymacBin =
  process.env.NOKYMAC_BIN || path.join(repoRoot, "target/debug/nokymac");

test("@nokyma/executor SDK: search, inspectPermissions, execute, and fail-closed blocking", async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "nk-ts-sdk-"));
  const catalogPath = path.join(tmpDir, "tools.json");
  const auditPath = path.join(tmpDir, "audit.jsonl");

  fs.writeFileSync(
    catalogPath,
    JSON.stringify({
      tools: [
        {
          name: "create_invoice",
          description: "Create an invoice in cents",
          inputSchema: {
            type: "object",
            properties: {
              amount_cents: { type: "integer", minimum: 1 },
              customer: { type: "string", minLength: 1 },
            },
            required: ["amount_cents", "customer"],
          },
        },
      ],
    })
  );

  const ex = new NokymaExecutor({
    nokymacBin,
    catalog: catalogPath,
    allowedCaps: [],
    auditLog: auditPath,
  });

  try {
    const init = await ex.initialize();
    assert.equal(init.protocolVersion, "2026-07-28");

    const found = await ex.search("invoice");
    assert.equal(found.ok, true);
    assert.equal(found.matched, 1);
    assert.equal(found.tools[0].name, "create_invoice");

    const pureCode = "fn main() -> Int {\n    return 21 * 2\n}\n";
    const dry = await ex.inspectPermissions(pureCode);
    assert.equal(dry.ok, true);
    assert.deepEqual(dry.manifest.required_capabilities, []);
    assert.equal(dry.manifest.wasm_eligible, true);
    assert.ok(dry.manifest.wasm_bytes > 0);

    const execRes = await ex.execute(pureCode);
    assert.equal(execRes.ok, true);
    assert.equal(execRes.result, "42");

    const escalated = await ex.execute(
      "fn main(net: borrow NetCap) -> Int {\n    return 1\n}\n"
    );
    assert.equal(escalated.ok, false);
    assert.equal(escalated.blocked, true);
    assert.equal(escalated.blocked_reason, "capability_ceiling_exceeded");
    assert.ok(escalated.manifest.escalated_capabilities.includes("NetCap"));

    const exploit = await ex.execute(
      'fn main() -> Int {\n    let _e = env_sandbox(["SECRET"])\n    return 0\n}\n'
    );
    assert.equal(exploit.ok, false);
    assert.equal(exploit.blocked, true);
    assert.equal(exploit.blocked_reason, "compile_or_capability_error");
  } finally {
    await ex.close();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
