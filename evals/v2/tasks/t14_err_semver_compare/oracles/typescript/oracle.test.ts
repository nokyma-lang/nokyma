import assert from "node:assert/strict";
import test from "node:test";
import { compareSemver } from "../src/semver.js";

test("t14 semver ordering and strict rejection", () => {
  assert.equal(compareSemver("1.2.10", "1.2.2"), "GT");
  assert.equal(compareSemver("0.9.0", "1.0.0"), "LT");
  assert.equal(compareSemver("1.1.0", "1.1.0"), "EQ");
  assert.equal(compareSemver("01.2.3", "1.2.3"), "ERR:INVALID_SEMVER");
  assert.equal(compareSemver("1.2", "1.2.0"), "ERR:INVALID_SEMVER");
});
