import assert from "node:assert/strict";
import test from "node:test";
import { parseKvConfig } from "../src/kv_parser.js";

test("t13 valid config syntax error and duplicate key", () => {
  assert.equal(parseKvConfig("# comment\nHOST=127.0.0.1\n\nPORT=8080"), "OK:2");
  assert.equal(parseKvConfig("A=1\nBADLINE\nB=2"), "ERR:LINE:2:SYNTAX");
  assert.equal(parseKvConfig("A=1\nB=2\nA=3"), "ERR:LINE:3:DUPLICATE:A");
});
