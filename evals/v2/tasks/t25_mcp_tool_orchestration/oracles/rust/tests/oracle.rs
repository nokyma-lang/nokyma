use t25_mcp_tool_orchestration::orchestrator::plan_mcp_batch;

#[test]
fn t25_valid_mcp_batch() {
    assert_eq!(plan_mcp_batch(&["calc", "read_file", "http_get"], &["fs:read", "net:http"], 15), "OK:3:13");
    assert_eq!(plan_mcp_batch(&[], &[], 0), "OK:0:0");
}

#[test]
fn t25_fail_closed_capability_and_unknown() {
    assert_eq!(plan_mcp_batch(&["calc", "write_file"], &["fs:read"], 20), "ERR:DENIED:write_file");
    assert_eq!(plan_mcp_batch(&["shell_exec"], &["fs:read", "fs:write", "net:http"], 100), "ERR:UNKNOWN:shell_exec");
}

#[test]
fn t25_budget_boundary() {
    assert_eq!(plan_mcp_batch(&["read_file", "http_get"], &["fs:read", "net:http"], 12), "OK:2:12");
    assert_eq!(plan_mcp_batch(&["read_file", "http_get", "calc"], &["fs:read", "net:http"], 12), "ERR:BUDGET:calc");
}
