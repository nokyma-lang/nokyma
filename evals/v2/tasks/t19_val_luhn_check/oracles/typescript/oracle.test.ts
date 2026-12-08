import assert from "node:assert/strict";
import test from "node:test";
import { isValidLuhn } from "../src/luhn.js";

test("t19 luhn", () => {
  assert.equal(isValidLuhn("7992-7398-713"), true);
  assert.equal(isValidLuhn("7992-7398-714"), false);
  assert.equal(isValidLuhn("7992-7398-71a"), false);
  assert.equal(isValidLuhn("0"), false);
});
