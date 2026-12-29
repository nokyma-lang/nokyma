#!/usr/bin/env node
"use strict";

const { spawn, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const pkg = require("../package.json");
const NOKYMA_VERSION = process.env.NOKYMA_VERSION || `v${pkg.version}`;

function resolveBinary() {
  if (process.env.NOKYMAC_BIN && fs.existsSync(process.env.NOKYMAC_BIN)) {
    return process.env.NOKYMAC_BIN;
  }
  const cmd = process.platform === "win32" ? "where" : "which";
  const found = spawnSync(cmd, ["nokymac"], { encoding: "utf8" });
  if (found.status === 0 && found.stdout.trim()) {
    return found.stdout.trim().split(/\r?\n/)[0];
  }
  const cached = path.join(
    os.homedir(),
    ".nokyma",
    "bin",
    process.platform === "win32" ? "nokymac.exe" : "nokymac"
  );
  if (fs.existsSync(cached)) {
    return cached;
  }
  return null;
}

function main() {
  const bin = resolveBinary();
  if (!bin) {
    process.stderr.write(
      `[nokyma-mcp] 'nokymac' binary not found on PATH.\n` +
        `Install release ${NOKYMA_VERSION} from https://github.com/nokyma-lang/nokyma/releases/tag/${NOKYMA_VERSION}\n` +
        `or set NOKYMAC_BIN=/path/to/nokymac.\n`
    );
    process.exit(1);
  }

  const userArgs = process.argv.slice(2);
  const args = userArgs.length > 0 ? ["mcp-serve", ...userArgs] : ["mcp"];
  const child = spawn(bin, args, { stdio: "inherit" });
  child.on("exit", (code, signal) => {
    if (signal) process.kill(process.pid, signal);
    process.exit(code ?? 1);
  });
}

main();
