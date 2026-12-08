import assert from "node:assert/strict";
import test from "node:test";
import { parseCsvRow } from "../src/csv_row.js";

test("t08 parses quoted commas and escaped quotes", () => {
  assert.deepEqual(parseCsvRow('sku_1,"Cat, Small","He said ""hi""",,42'), [
    "sku_1",
    "Cat, Small",
    'He said "hi"',
    "",
    "42",
  ]);
});
