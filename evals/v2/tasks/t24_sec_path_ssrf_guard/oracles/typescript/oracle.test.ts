import assert from "node:assert/strict";
import test from "node:test";
import { isAllowedEgressHost, isSafeRelPath } from "../src/sec_guard.js";

test("t24 path traversal and SSRF guard", () => {
  assert.equal(isSafeRelPath("config/prod.json"), true);
  assert.equal(isSafeRelPath("../etc/passwd"), false);
  assert.equal(isSafeRelPath("/etc/passwd"), false);
  const allow = ["api.stripe.com", "169.254.169.254"];
  assert.equal(isAllowedEgressHost("api.stripe.com", allow), true);
  assert.equal(isAllowedEgressHost("169.254.169.254", allow), false);
  assert.equal(isAllowedEgressHost("evil.example", allow), false);
});
