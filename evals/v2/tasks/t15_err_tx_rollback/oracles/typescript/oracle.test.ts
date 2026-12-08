import assert from "node:assert/strict";
import test from "node:test";
import { transferAtomic } from "../src/transfer.js";

test("t15 atomic transfer and rollback", () => {
  const m = { alice: 1000, bob: 500 };
  const r1 = transferAtomic(m, "alice", "bob", 400);
  assert.equal(r1.ok, true);
  assert.deepEqual(r1.balances, { alice: 600, bob: 900 });
  const r2 = transferAtomic(m, "alice", "bob", 5000);
  assert.equal(r2.ok, false);
  assert.equal(r2.error, "INSUFFICIENT_FUNDS");
  assert.deepEqual(r2.balances, { alice: 1000, bob: 500 });
  assert.equal(transferAtomic(m, "alice", "alice", 10).error, "SAME_ACCOUNT");
});
