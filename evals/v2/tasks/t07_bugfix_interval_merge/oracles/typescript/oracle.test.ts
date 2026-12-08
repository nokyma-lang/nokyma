import assert from "node:assert/strict";
import test from "node:test";
import { mergeIntervals } from "../src/intervals.js";

test("t07 merges unsorted touching and nested intervals", () => {
  assert.deepEqual(
    mergeIntervals([
      { start: 8, end: 10 },
      { start: 1, end: 3 },
      { start: 3, end: 5 },
      { start: 2, end: 4 },
    ]),
    [
      { start: 1, end: 5 },
      { start: 8, end: 10 },
    ],
  );
});
