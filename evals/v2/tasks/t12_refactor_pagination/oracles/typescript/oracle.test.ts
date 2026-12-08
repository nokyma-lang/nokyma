import assert from "node:assert/strict";
import test from "node:test";
import { paginate } from "../src/pagination.js";

test("t12 clamps page and pageSize accurately", () => {
  assert.deepEqual(paginate(45, 2, 20), { page: 2, pageSize: 20, totalPages: 3, offset: 20, hasPrev: true, hasNext: true });
  assert.deepEqual(paginate(45, 99, 500), { page: 1, pageSize: 100, totalPages: 1, offset: 0, hasPrev: false, hasNext: false });
  assert.deepEqual(paginate(0, -5, 0), { page: 1, pageSize: 1, totalPages: 1, offset: 0, hasPrev: false, hasNext: false });
});
