import assert from "node:assert/strict";
import test from "node:test";
import { splitCents } from "../src/split.js";

test("t05 penny-safe split", () => {
  assert.deepEqual(splitCents(100, 3), [34, 33, 33]);
  assert.deepEqual(splitCents(5, 3), [2, 2, 1]);
  assert.deepEqual(splitCents(100, 0), []);
  assert.deepEqual(splitCents(-10, 2), []);
});
