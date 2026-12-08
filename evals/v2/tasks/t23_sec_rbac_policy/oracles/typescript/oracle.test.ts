import assert from "node:assert/strict";
import test from "node:test";
import { authorize } from "../src/rbac.js";

test("t23 rbac fail-closed", () => {
  assert.equal(authorize("ADMIN", "pets:read,pets:write", "USER", "pets:read", 2000, 1000), "ALLOW");
  assert.equal(authorize("ADMIN", "pets:read", "USER", "pets:read", 1000, 1000), "DENY:EXPIRED");
  assert.equal(authorize("USER", "pets:write", "ADMIN", "pets:write", 2000, 1000), "DENY:ROLE");
  assert.equal(authorize("ADMIN", "*", "ADMIN", "pets:write", 2000, 1000), "DENY:SCOPE");
});
