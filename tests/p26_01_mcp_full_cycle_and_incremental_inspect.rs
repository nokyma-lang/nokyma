use nokymac::mcp::handle_mcp_request_line;
use std::process::Command;

fn call_tool(id: u64, name: &str, args_json: &str) -> String {
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":"{}","arguments":{}}}}}"#,
        id, name, args_json
    );
    handle_mcp_request_line(&req).expect("MCP tools/call must return a response")
}

#[test]
fn test_mcp_inline_std_imports_borrow_mut_result_option_and_stdout_capture() {
    // 1. Inline import "std/option.nk" & "std/result.nk" in nokyma_check
    let check_resp = call_tool(
        1,
        "nokyma_check",
        r#"{"source":"import \"std/option.nk\"\nimport \"std/result.nk\"\nfn unwrap_pair(a: Option[Int], b: Result[Int, String]) -> Option[Int] {\n    let x = a?\n    return Option::Some(x)\n}\n"}"#,
    );
    assert!(
        check_resp.contains("\"isError\":false"),
        "inline std imports should check ok: {}",
        check_resp
    );

    // 2. Non-std inline import is rejected cleanly
    let bad_imp = call_tool(
        2,
        "nokyma_check",
        r#"{"source":"import \"../etc/passwd\"\nfn main() -> Int { return 0 }\n"}"#,
    );
    assert!(
        bad_imp.contains("\"isError\":true") && bad_imp.contains("NK0203"),
        "escaping inline import must fail with NK0203: {}",
        bad_imp
    );

    // 3. Inline nokyma_run with std/option.nk + print() captured into stdout (no framing corruption)
    let run_resp = call_tool(
        3,
        "nokyma_run",
        r#"{"source":"import \"std/option.nk\"\nfn main() -> Int {\n    print(\"hello-from-mcp\")\n    let v = option_unwrap_or(Option::Some(42), 0)\n    return v\n}\n"}"#,
    );
    assert!(
        run_resp.contains("\"isError\":false"),
        "inline std run ok: {}",
        run_resp
    );
    assert!(
        run_resp.contains("42") && run_resp.contains("hello-from-mcp"),
        "result and captured stdout expected: {}",
        run_resp
    );
    assert!(
        run_resp.contains("\\\"stdout\\\":[\\\"hello-from-mcp\\\"]"),
        "stdout must be inside JSON payload: {}",
        run_resp
    );

    // 4. Parameterized main is rejected cleanly (no Value::Tensor(100) hack)
    let param_main = call_tool(
        4,
        "nokyma_run",
        r#"{"source":"fn main(x: Int) -> Int { return x }\n"}"#,
    );
    assert!(
        param_main.contains("\"isError\":true") && param_main.contains("NK2403"),
        "parameterized main must be rejected: {}",
        param_main
    );

    // 5. borrow mut + Result[T, E] + Option[T] in nokyma_test inline source
    let test_resp = call_tool(
        5,
        "nokyma_test",
        r#"{"filter":"opt_res","source":"import \"std/option.nk\"\nimport \"std/result.nk\"\nfn take_opt(o: Option[Int]) -> Option[Int] {\n    let v = o?\n    return Option::Some(v + 1)\n}\nfn take_mut(tx: borrow mut PgTx) -> Result[Int, DriverError] {\n    return pg_tx_exec_try(tx, \"SELECT 1\", [])\n}\ntest \"opt_res inline\" {\n    let x = option_unwrap_or(take_opt(Option::Some(9)), 0)\n    assert(x == 10, \"option ? works\")\n    let ok_val: Result[Int, String] = Result::Ok(1)\n    assert(not result_is_err(ok_val), \"result works\")\n}\ntest \"skipped\" {\n    assert(false, \"should be filtered out\")\n}\n"}"#,
    );
    assert!(
        test_resp.contains("\"isError\":false"),
        "inline nokyma_test with filter should pass: {}",
        test_resp
    );
    assert!(
        test_resp.contains("\\\"passed\\\":1") && test_resp.contains("\\\"failed\\\":0"),
        "expected 1 passed / 0 failed: {}",
        test_resp
    );

    // 6. nokyma_fmt formats inline code canonically
    let fmt_check = call_tool(
        6,
        "nokyma_fmt",
        r#"{"check":true,"source":"fn   add(a:Int,b:Int)->Int{return a+b}\n"}"#,
    );
    assert!(
        fmt_check.contains("\"isError\":true") && fmt_check.contains("\\\"changed\\\":true"),
        "fmt check should report changed: {}",
        fmt_check
    );
    let fmt_apply = call_tool(
        7,
        "nokyma_fmt",
        r#"{"source":"fn   add(a:Int,b:Int)->Int{return a+b}\n"}"#,
    );
    assert!(
        fmt_apply.contains("\"isError\":false")
            && fmt_apply.contains("fn add(a: Int, b: Int) -> Int"),
        "fmt should format canonically: {}",
        fmt_apply
    );

    // 7. nokyma_stdlib queries signatures compactly with limit
    let stdlib_resp = call_tool(8, "nokyma_stdlib", r#"{"query":"pg_tx_","limit":5}"#);
    assert!(
        stdlib_resp.contains("\"isError\":false") && stdlib_resp.contains("pg_tx_exec_try"),
        "nokyma_stdlib should find pg_tx_exec_try: {}",
        stdlib_resp
    );
    let stdlib_mods = call_tool(9, "nokyma_stdlib", r#"{"module":"option"}"#);
    assert!(
        stdlib_mods.contains("std/option.nk"),
        "nokyma_stdlib should list std/option.nk: {}",
        stdlib_mods
    );
}

#[test]
fn test_incremental_inspect_reduces_context_overhead_in_mcp_and_cli() {
    // Full vs index vs contracts vs symbol on std/result.nk
    let full = call_tool(
        10,
        "nokyma_inspect",
        r#"{"path":"std/result.nk","mode":"full"}"#,
    );
    let index = call_tool(
        11,
        "nokyma_inspect",
        r#"{"path":"std/result.nk","mode":"index"}"#,
    );
    let contracts = call_tool(
        12,
        "nokyma_inspect",
        r#"{"path":"std/result.nk","mode":"contracts"}"#,
    );
    let sym = call_tool(
        13,
        "nokyma_inspect",
        r#"{"path":"std/result.nk","mode":"symbol","symbol":"result_is_ok"}"#,
    );

    assert!(full.contains("\"isError\":false"));
    assert!(index.contains("\"isError\":false") && index.contains("result_is_ok"));
    assert!(contracts.contains("\"isError\":false"));
    assert!(
        sym.contains("\"isError\":false") && sym.contains("result_is_ok"),
        "symbol query missing match: {}",
        sym
    );
    assert!(
        index.len() * 2 < full.len(),
        "expected index ({} bytes) to be <50% of full ({} bytes)",
        index.len(),
        full.len()
    );

    // CLI parity
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let out_idx = Command::new(bin)
        .args(["inspect", "--index", "--json", "std/result.nk"])
        .output()
        .unwrap();
    assert!(out_idx.status.success());
    let idx_s = String::from_utf8_lossy(&out_idx.stdout);
    assert!(idx_s.contains("\"mode\":\"index\"") && idx_s.contains("\"result_is_ok\""));

    let out_sym = Command::new(bin)
        .args(["inspect", "--symbol", "result_is_ok", "std/result.nk"])
        .output()
        .unwrap();
    assert!(out_sym.status.success());
    let sym_s = String::from_utf8_lossy(&out_sym.stdout);
    assert!(sym_s.contains("\"mode\":\"symbol\"") && sym_s.contains("\"result_is_ok\""));

    // Verify tool list exposes new tools
    let list =
        handle_mcp_request_line(r#"{"jsonrpc":"2.0","id":14,"method":"tools/list"}"#).unwrap();
    for t in [
        "nokyma_check",
        "nokyma_inspect",
        "nokyma_run",
        "nokyma_test",
        "nokyma_fmt",
        "nokyma_stdlib",
        "nokyma_disasm",
        "nokyma_explain",
    ] {
        assert!(list.contains(t), "tools/list missing {}: {}", t, list);
    }
}
