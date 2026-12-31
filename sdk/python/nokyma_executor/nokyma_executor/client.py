"""Zero-dependency Python client for `nokymac mcp-executor` (MCP 2026-07-28)."""

from __future__ import annotations

import json
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Sequence


@dataclass
class PermissionManifest:
    summary: str
    required_capabilities: list[str]
    denied_capabilities: list[str]
    escalated_capabilities: list[str]
    functions: list[str]
    wasm_eligible: bool
    wasm_bytes: int

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> "PermissionManifest":
        return cls(
            summary=str(d.get("summary", "")),
            required_capabilities=list(d.get("required_capabilities", [])),
            denied_capabilities=list(d.get("denied_capabilities", [])),
            escalated_capabilities=list(d.get("escalated_capabilities", [])),
            functions=list(d.get("functions", [])),
            wasm_eligible=bool(d.get("wasm_eligible", False)),
            wasm_bytes=int(d.get("wasm_bytes", 0)),
        )


@dataclass
class ExecutorResult:
    ok: bool
    blocked: bool
    blocked_reason: str | None
    result: str | None
    error: str | None
    steps_used: int
    manifest: PermissionManifest | None
    raw: dict[str, Any]


class NokymaExecutor:
    """Embeddable client wrapping `nokymac mcp-executor` over JSON-RPC 2.0 stdio."""

    def __init__(
        self,
        nokymac_bin: str | Path = "nokymac",
        catalog: str | Path | None = None,
        allowed_caps: Sequence[str] = (),
        max_steps: int = 100_000,
        max_mem_bytes: int = 8 * 1024 * 1024,
        audit_log: str | Path | None = None,
    ) -> None:
        self.nokymac_bin = str(nokymac_bin)
        self.catalog = str(catalog) if catalog is not None else None
        self.allowed_caps = list(allowed_caps)
        self.max_steps = int(max_steps)
        self.max_mem_bytes = int(max_mem_bytes)
        self.audit_log = str(audit_log) if audit_log is not None else None
        self._proc: subprocess.Popen[str] | None = None
        self._next_id = 1

    def start(self) -> "NokymaExecutor":
        if self._proc is not None:
            return self
        cmd = [
            self.nokymac_bin,
            "mcp-executor",
            "--max-steps",
            str(self.max_steps),
            "--max-mem-bytes",
            str(self.max_mem_bytes),
        ]
        if self.catalog:
            cmd.extend(["--catalog", self.catalog])
        if self.allowed_caps:
            cmd.extend(["--allow-caps", ",".join(self.allowed_caps)])
        if self.audit_log:
            cmd.extend(["--audit-log", self.audit_log])
        self._proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        return self

    def close(self) -> None:
        if self._proc is not None:
            try:
                if self._proc.stdin:
                    self._proc.stdin.close()
                self._proc.terminate()
                self._proc.wait(timeout=3)
            except Exception:
                self._proc.kill()
            finally:
                self._proc = None

    def __enter__(self) -> "NokymaExecutor":
        self.start()
        self.initialize()
        return self

    def __exit__(self, *_exc: Any) -> None:
        self.close()

    def _rpc(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        if self._proc is None:
            self.start()
        assert self._proc is not None and self._proc.stdin and self._proc.stdout
        req_id = self._next_id
        self._next_id += 1
        req = {"jsonrpc": "2.0", "id": req_id, "method": method, "params": params or {}}
        self._proc.stdin.write(json.dumps(req) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            stderr = self._proc.stderr.read() if self._proc.stderr else ""
            raise RuntimeError(f"nokymac mcp-executor closed stdout unexpectedly: {stderr}")
        resp = json.loads(line)
        if "error" in resp:
            raise RuntimeError(f"MCP RPC error: {resp['error']}")
        return resp["result"]

    def initialize(self) -> dict[str, Any]:
        return self._rpc(
            "initialize",
            {
                "protocolVersion": "2026-07-28",
                "capabilities": {},
                "clientInfo": {"name": "nokyma-executor-py", "version": "0.10.0-alpha.1"},
            },
        )

    def _call_tool_json(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        res = self._rpc("tools/call", {"name": name, "arguments": arguments})
        content = res.get("content", [])
        if content and isinstance(content[0], dict) and "text" in content[0]:
            return json.loads(content[0]["text"])
        return res

    def search(self, query: str = "", limit: int = 10) -> dict[str, Any]:
        return self._call_tool_json("search", {"query": query, "limit": limit})

    def inspect_permissions(self, code: str, function: str = "main") -> ExecutorResult:
        return self.execute(code, function=function, dry_run=True)

    def execute(
        self, code: str, function: str = "main", dry_run: bool = False
    ) -> ExecutorResult:
        data = self._call_tool_json(
            "execute", {"code": code, "function": function, "dry_run": dry_run}
        )
        m_raw = data.get("manifest")
        manifest = PermissionManifest.from_dict(m_raw) if isinstance(m_raw, dict) else None
        return ExecutorResult(
            ok=bool(data.get("ok", False)),
            blocked=bool(data.get("blocked", False)),
            blocked_reason=data.get("blocked_reason"),
            result=data.get("result"),
            error=data.get("error"),
            steps_used=int(data.get("steps_used", 0)),
            manifest=manifest,
            raw=data,
        )
