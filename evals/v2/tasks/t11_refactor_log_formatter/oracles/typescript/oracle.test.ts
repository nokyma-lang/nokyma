import assert from "node:assert/strict";
import test from "node:test";
import { formatLogLine } from "../src/logger.js";

test("t11 redacts secrets and escapes quotes and newlines", () => {
  assert.equal(
    formatLogLine("INFO", 'user "ada"\nlogin', "auth_token", "eyJhbGciOi"),
    '{"level":"INFO","msg":"user \\"ada\\"\\nlogin","auth_token":"[REDACTED]"}',
  );
  assert.equal(
    formatLogLine("WARN", "ok", "region", "eu-west"),
    '{"level":"WARN","msg":"ok","region":"eu-west"}',
  );
});
