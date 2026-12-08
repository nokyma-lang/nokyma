import assert from "node:assert/strict";
import test from "node:test";
import { resolvePetRequest } from "../src/router.js";

test("t03 matches route and query", () => {
  assert.equal(resolvePetRequest("/pets/42?lang=es&currency=EUR"), "pet:42:es");
  assert.equal(resolvePetRequest("/pets/luna"), "pet:luna:en");
  assert.equal(resolvePetRequest("/pets/"), "not_found");
  assert.equal(resolvePetRequest("/orders/42"), "not_found");
});
