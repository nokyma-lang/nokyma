from orchestrator import plan_mcp_batch


def test_valid_mcp_batch() -> None:
    assert plan_mcp_batch(["calc", "read_file", "http_get"], ["fs:read", "net:http"], 15) == "OK:3:13"
    assert plan_mcp_batch([], [], 0) == "OK:0:0"


def test_fail_closed_capability_and_unknown() -> None:
    assert plan_mcp_batch(["calc", "write_file"], ["fs:read"], 20) == "ERR:DENIED:write_file"
    assert plan_mcp_batch(["shell_exec"], ["fs:read", "fs:write", "net:http"], 100) == "ERR:UNKNOWN:shell_exec"


def test_budget_boundary() -> None:
    assert plan_mcp_batch(["read_file", "http_get"], ["fs:read", "net:http"], 12) == "OK:2:12"
    assert plan_mcp_batch(["read_file", "http_get", "calc"], ["fs:read", "net:http"], 12) == "ERR:BUDGET:calc"
