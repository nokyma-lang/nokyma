import assert from "node:assert/strict";
import test from "node:test";
import { evaluateHttpRequest } from "../src/gate.js";

test("t26 blocks public bind without auth key", () => {
  assert.equal(evaluateHttpRequest("0.0.0.0", false, "", []), "BLOCK:PUBLIC_NO_AUTH");
  assert.equal(evaluateHttpRequest("::", false, "https://app.example", ["https://app.example"]), "BLOCK:PUBLIC_NO_AUTH");
  assert.equal(evaluateHttpRequest("0.0.0.0", true, "", []), "ALLOW:CLI");
});

test("t26 rejects cross-origin and wildcard allowlist", () => {
  assert.equal(evaluateHttpRequest("127.0.0.1", false, "http://evil.example", ["*"]), "BLOCK:ORIGIN");
  assert.equal(evaluateHttpRequest("127.0.0.1", false, "*", ["*"]), "BLOCK:ORIGIN");
});

test("t26 allows exact allowlisted origin and CLI", () => {
  assert.equal(evaluateHttpRequest("127.0.0.1", false, "", []), "ALLOW:CLI");
  assert.equal(evaluateHttpRequest("127.0.0.1", false, "https://trusted.example", ["https://trusted.example"]), "ALLOW:CORS:https://trusted.example");
});
