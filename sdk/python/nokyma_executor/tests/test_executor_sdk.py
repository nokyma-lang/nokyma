"""Integration tests for the embeddable Python nokyma-executor SDK."""

from __future__ import annotations

import json
import os
from pathlib import Path

from nokyma_executor import NokymaExecutor

REPO_ROOT = Path(__file__).resolve().parents[4]
NOKYMAC_BIN = Path(os.environ.get("NOKYMAC_BIN", REPO_ROOT / "target/debug/nokymac"))


def test_python_sdk_search_inspect_execute_and_block(tmp_path: Path) -> None:
    catalog_path = tmp_path / "tools.json"
    catalog_path.write_text(
        json.dumps(
            {
                "tools": [
                    {
                        "name": "create_invoice",
                        "description": "Create an invoice in cents",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "amount_cents": {"type": "integer", "minimum": 1},
                                "customer": {"type": "string", "minLength": 1},
                            },
                            "required": ["amount_cents", "customer"],
                        },
                    }
                ]
            }
        ),
        encoding="utf-8",
    )
    audit_path = tmp_path / "audit.jsonl"

    with NokymaExecutor(
        nokymac_bin=NOKYMAC_BIN,
        catalog=catalog_path,
        allowed_caps=(),
        audit_log=audit_path,
    ) as ex:
        # 1. Search catalog
        found = ex.search("invoice")
        assert found["ok"] is True
        assert found["matched"] == 1
        assert found["tools"][0]["name"] == "create_invoice"

        # 2. Pure code executes cleanly with human-readable permission manifest
        pure_code = "fn main() -> Int {\n    return 21 * 2\n}\n"
        dry = ex.inspect_permissions(pure_code)
        assert dry.ok is True
        assert dry.manifest is not None
        assert dry.manifest.required_capabilities == []
        assert "Pure computation" in dry.manifest.summary
        assert dry.manifest.wasm_eligible is True and dry.manifest.wasm_bytes > 0

        res = ex.execute(pure_code)
        assert res.ok is True and res.blocked is False
        assert res.result == "42"
        assert res.steps_used > 0

        # 3. Capability escalation (NetCap) MUST be blocked fail-closed before execution
        net_code = 'fn main(net: borrow NetCap) -> Int {\n    return 1\n}\n'
        blocked = ex.execute(net_code)
        assert blocked.ok is False
        assert blocked.blocked is True
        assert blocked.blocked_reason == "capability_ceiling_exceeded"
        assert blocked.manifest is not None
        assert "NetCap" in blocked.manifest.escalated_capabilities

        # 4. Ambient capability minting attack MUST fail at compile time
        exploit = 'fn main() -> Int {\n    let _e = env_sandbox(["SECRET"])\n    return 0\n}\n'
        ex_res = ex.execute(exploit)
        assert ex_res.ok is False
        assert ex_res.blocked is True
        assert ex_res.blocked_reason == "compile_or_capability_error"

    lines = [json.loads(l) for l in audit_path.read_text(encoding="utf-8").splitlines() if l.strip()]
    assert len(lines) >= 5
