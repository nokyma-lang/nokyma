import assert from "node:assert/strict";
import test from "node:test";
import { finalPriceCents } from "../src/pricing.js";

test("t10 volume coupon and floor cap", () => {
  assert.equal(finalPriceCents(1000, 10, 500, 30), 8500);
  assert.equal(finalPriceCents(1000, 10, 5000, 25), 7500);
  assert.equal(finalPriceCents(1000, 5, 0, 50), 4750);
  assert.equal(finalPriceCents(1000, 0, 100, 50), 0);
});
