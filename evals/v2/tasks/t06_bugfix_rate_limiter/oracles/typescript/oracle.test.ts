import assert from "node:assert/strict";
import test from "node:test";
import { consumeBucket } from "../src/bucket.js";

test("t06 clamps refill and denies insufficient tokens", () => {
  assert.deepEqual(consumeBucket(5, 10, 4, 5, 3), { allowed: true, remaining: 7 });
  assert.deepEqual(consumeBucket(2, 10, 1, 0, 5), { allowed: false, remaining: 2 });
  assert.deepEqual(consumeBucket(5, 10, 2, -3, 2), { allowed: true, remaining: 3 });
  assert.deepEqual(consumeBucket(5, 10, 1, 0, 0), { allowed: false, remaining: 5 });
});
