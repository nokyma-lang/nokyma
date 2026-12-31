import { spawn } from "node:child_process";
import readline from "node:readline";

export class NokymaExecutor {
  constructor(options = {}) {
    this.nokymacBin = options.nokymacBin ?? "nokymac";
    this.catalog = options.catalog ?? null;
    this.allowedCaps = options.allowedCaps ?? [];
    this.maxSteps = options.maxSteps ?? 100_000;
    this.maxMemBytes = options.maxMemBytes ?? 8 * 1024 * 1024;
    this.auditLog = options.auditLog ?? null;
    this._proc = null;
    this._nextId = 1;
    this._pending = new Map();
  }

  start() {
    if (this._proc) return;
    const args = [
      "mcp-executor",
      "--max-steps",
      String(this.maxSteps),
      "--max-mem-bytes",
      String(this.maxMemBytes),
    ];
    if (this.catalog) args.push("--catalog", this.catalog);
    if (this.allowedCaps.length > 0) {
      args.push("--allow-caps", this.allowedCaps.join(","));
    }
    if (this.auditLog) args.push("--audit-log", this.auditLog);

    this._proc = spawn(this.nokymacBin, args, {
      stdio: ["pipe", "pipe", "pipe"],
    });
    const rl = readline.createInterface({ input: this._proc.stdout });
    rl.on("line", (line) => {
      const trimmed = line.trim();
      if (!trimmed) return;
      const msg = JSON.parse(trimmed);
      const entry = this._pending.get(msg.id);
      if (entry) {
        this._pending.delete(msg.id);
        if (msg.error) {
          entry.reject(new Error(`MCP RPC error: ${JSON.stringify(msg.error)}`));
        } else {
          entry.resolve(msg.result);
        }
      }
    });
    this._proc.on("exit", () => {
      for (const [, entry] of this._pending) {
        entry.reject(new Error("nokymac mcp-executor exited unexpectedly"));
      }
      this._pending.clear();
    });
  }

  async close() {
    if (!this._proc) return;
    const p = this._proc;
    this._proc = null;
    p.stdin.end();
    p.kill();
    await new Promise((resolve) => p.once("close", resolve));
  }

  _rpc(method, params = {}) {
    if (!this._proc) this.start();
    const id = this._nextId++;
    const frame = JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n";
    return new Promise((resolve, reject) => {
      this._pending.set(id, { resolve, reject });
      this._proc.stdin.write(frame);
    });
  }

  async initialize() {
    return this._rpc("initialize", {
      protocolVersion: "2026-07-28",
      capabilities: {},
      clientInfo: { name: "@nokyma/executor", version: "0.10.0-alpha.1" },
    });
  }

  async _callToolJson(name, args) {
    const res = await this._rpc("tools/call", { name, arguments: args });
    if (res?.content?.[0]?.text) {
      return JSON.parse(res.content[0].text);
    }
    return res;
  }

  async search(query = "", limit = 10) {
    return this._callToolJson("search", { query, limit });
  }

  async inspectPermissions(code, fnName = "main") {
    return this.execute(code, { function: fnName, dryRun: true });
  }

  async execute(code, opts = {}) {
    return this._callToolJson("execute", {
      code,
      function: opts.function ?? "main",
      dry_run: Boolean(opts.dryRun),
    });
  }
}
