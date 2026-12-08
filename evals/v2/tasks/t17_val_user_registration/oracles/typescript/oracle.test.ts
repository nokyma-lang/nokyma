import assert from "node:assert/strict";
import test from "node:test";
import { validateRegistration } from "../src/registration.js";

test("t17 accumulates all field errors", () => {
  assert.deepEqual(validateRegistration("ada_99", "ada@example.com", 32), []);
  assert.deepEqual(validateRegistration("a!", "bad-email", 9), [
    "USERNAME_LENGTH",
    "USERNAME_CHARS",
    "INVALID_EMAIL",
    "INVALID_AGE",
  ]);
});
