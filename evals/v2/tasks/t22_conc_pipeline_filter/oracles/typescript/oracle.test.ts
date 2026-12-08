import assert from "node:assert/strict";
import test from "node:test";
import { runEvenDoublePipeline } from "../src/pipeline.js";

test("t22 2-stage pipeline", async () => {
  assert.equal(await runEvenDoublePipeline([1, 2, 3, 4, 5, 6], 2), 24);
  assert.equal(await runEvenDoublePipeline([1, 3, 5], 1), 0);
});
