import assert from "node:assert/strict";
import test from "node:test";
import { planMcpBatch } from "../src/orchestrator.js";

test("t25 valid mcp batch within capabilities and budget", () => {
  assert.equal(planMcpBatch(["calc", "read_file", "http_get"], ["fs:read", "net:http"], 15), "OK:3:13");
  assert.equal(planMcpBatch([], [], 0), "OK:0:0");
});

test("t25 fail-closed on missing capability or unknown tool", () => {
  assert.equal(planMcpBatch(["calc", "write_file"], ["fs:read"], 20), "ERR:DENIED:write_file");
  assert.equal(planMcpBatch(["shell_exec"], ["fs:read", "fs:write", "net:http"], 100), "ERR:UNKNOWN:shell_exec");
});

test("t25 enforces execution budget boundary", () => {
  assert.equal(planMcpBatch(["read_file", "http_get"], ["fs:read", "net:http"], 12), "OK:2:12");
  assert.equal(planMcpBatch(["read_file", "http_get", "calc"], ["fs:read", "net:http"], 12), "ERR:BUDGET:calc");
});
