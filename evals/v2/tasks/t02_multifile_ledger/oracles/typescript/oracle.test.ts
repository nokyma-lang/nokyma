import assert from "node:assert/strict";
import test from "node:test";
import { isBalanced, type Posting } from "../src/entry.js";
import { accountBalance } from "../src/ledger.js";

test("t02 balanced ledger computes account net", () => {
  const ps: Posting[] = [
    { account: "cash", amountCents: 5000 },
    { account: "revenue", amountCents: -4000 },
    { account: "tax", amountCents: -1000 },
  ];
  assert.equal(isBalanced(ps), true);
  assert.equal(accountBalance(ps, "cash"), 5000);
  assert.equal(accountBalance(ps, "tax"), -1000);
  assert.equal(accountBalance(ps, "missing"), 0);
});

test("t02 rejects unbalanced or empty", () => {
  assert.equal(isBalanced([{ account: "cash", amountCents: 100 }]), false);
  assert.equal(accountBalance([{ account: "cash", amountCents: 100 }], "cash"), -1);
  assert.equal(isBalanced([]), false);
});
