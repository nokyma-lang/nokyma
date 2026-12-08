import assert from "node:assert/strict";
import test from "node:test";
import { expandCronField } from "../src/cron_field.js";

test("t20 cron field", () => {
  assert.deepEqual(expandCronField("*/15", 0, 59), [0, 15, 30, 45]);
  assert.deepEqual(expandCronField("5,1-3,2", 0, 10), [1, 2, 3, 5]);
  assert.deepEqual(expandCronField("*/0", 0, 59), []);
  assert.deepEqual(expandCronField("60", 0, 59), []);
});
