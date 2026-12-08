import assert from "node:assert/strict";
import test from "node:test";
import { parallelSquareSum } from "../src/worker_pool.js";

test("t21 bounded worker pool", async () => {
  assert.equal(await parallelSquareSum([1, 2, 3, 4, 5, 6], 3, 2), 91);
  assert.equal(await parallelSquareSum([], 2, 2), 0);
});
