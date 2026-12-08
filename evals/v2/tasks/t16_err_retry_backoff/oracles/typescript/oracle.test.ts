import assert from "node:assert/strict";
import test from "node:test";
import { backoffSchedule } from "../src/backoff.js";

test("t16 backoff respects cap and budget", () => {
  assert.deepEqual(backoffSchedule(100, 500, 6, 1200), [100, 200, 400, 500]);
  assert.deepEqual(backoffSchedule(0, 500, 3, 1000), []);
  assert.deepEqual(backoffSchedule(500, 100, 3, 1000), []);
});
