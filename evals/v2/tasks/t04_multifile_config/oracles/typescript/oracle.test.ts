import assert from "node:assert/strict";
import test from "node:test";
import { mergeAndValidate } from "../src/config.js";

test("t04 valid override and defaults", () => {
  assert.equal(mergeAndValidate({ port: "9090", jwt_secret: "s3cr3t" }, ["jwt_secret", "host"]), "OK:127.0.0.1:9090:prod");
});

test("t04 rejects missing required and bad port", () => {
  assert.equal(mergeAndValidate({}, ["jwt_secret"]), "ERR:MISSING:jwt_secret");
  assert.equal(mergeAndValidate({ port: "70000" }, ["host"]), "ERR:INVALID_PORT");
  assert.equal(mergeAndValidate({ port: "abc" }, ["host"]), "ERR:INVALID_PORT");
});
