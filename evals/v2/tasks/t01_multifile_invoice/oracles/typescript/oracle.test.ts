import assert from "node:assert/strict";
import test from "node:test";
import { computeInvoiceTotal } from "../src/invoice.js";
import { applyBps } from "../src/money.js";

test("t01 standard invoice with discount and vat", () => {
  assert.equal(computeInvoiceTotal([10000, 5000], 1000, 2100), 16335);
});

test("t01 half-up rounding and edge cases", () => {
  assert.equal(applyBps(333, 1500), 50);
  assert.equal(computeInvoiceTotal([1000], 15000, 2100), 0);
  assert.equal(computeInvoiceTotal([], 500, 2100), 0);
});
