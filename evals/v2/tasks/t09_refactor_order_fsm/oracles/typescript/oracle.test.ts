import assert from "node:assert/strict";
import test from "node:test";
import { applyOrderEvent } from "../src/order_fsm.js";

test("t09 valid and rejected transitions", () => {
  assert.equal(applyOrderEvent("Draft", "confirm"), "OK:Confirmed");
  assert.equal(applyOrderEvent("Confirmed", "pay"), "OK:Paid");
  assert.equal(applyOrderEvent("Paid", "ship"), "OK:Shipped");
  assert.equal(applyOrderEvent("Paid", "cancel"), "ERR:INVALID_TRANSITION:Paid:cancel");
  assert.equal(applyOrderEvent("Shipped", "cancel"), "ERR:INVALID_TRANSITION:Shipped:cancel");
});
