mod common;

use common::make_temp_dir;
use nokymac::mcp::handle_mcp_request_line;
use std::fs;
use std::process::Command;

fn call_tool(id: u64, name: &str, args_json: &str) -> String {
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":"{}","arguments":{}}}}}"#,
        id, name, args_json
    );
    handle_mcp_request_line(&req).expect("MCP tools/call must return a response")
}

#[test]
fn test_cli_repro_bundle_and_check_fix() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p26_03_cli");

    // 1. Failing test with --filter and --repro-dir produces deterministic 4-file bundle
    let test_file = dir.join("suite.nk");
    fs::write(
        &test_file,
        r#"
test "pass case" {
    assert(1 + 1 == 2, "ok")
}
test "fail target" {
    assert(1 == 2, "boom")
}
"#,
    )
    .unwrap();
    let repro_dir = dir.join("repro_bundle");
    let out = Command::new(bin)
        .args([
            "test",
            "--filter",
            "fail target",
            "--json",
            "--repro-dir",
            repro_dir.to_str().unwrap(),
            test_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"failed\":1") && stdout.contains("fail target"),
        "unexpected test json: {}",
        stdout
    );
    for fname in ["repro.nk", "diagnostic.json", "metadata.json", "repro.sh"] {
        assert!(
            repro_dir.join(fname).exists(),
            "missing repro file {}",
            fname
        );
    }
    let meta = fs::read_to_string(repro_dir.join("metadata.json")).unwrap();
    assert!(
        meta.contains("\"command\":\"test\"")
            && meta.contains("\"filter\":\"fail target\"")
            && meta.contains("\"source_sha256\":"),
        "bad metadata: {}",
        meta
    );

    // 2. check --fix patches NK1205 in-place and passes on re-check
    let fix_file = dir.join("fixme.nk");
    fs::write(
        &fix_file,
        "fn main() -> Int {\n    let counter = 1\n    counter = 2\n    return counter\n}\n",
    )
    .unwrap();
    let fix_out = Command::new(bin)
        .args(["check", "--fix", "--json", fix_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        fix_out.status.success(),
        "check --fix should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&fix_out.stdout),
        String::from_utf8_lossy(&fix_out.stderr)
    );
    let patched = fs::read_to_string(&fix_file).unwrap();
    assert!(patched.contains("let mut counter = 1"));
    let fix_stdout = String::from_utf8_lossy(&fix_out.stdout);
    assert!(fix_stdout.contains("\"fixed\":true"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_full_cycle_mcp_repair_loop_end_to_end() {
    let dir = make_temp_dir("p26_03_mcp_loop");

    // 1. tools/list exposes all 10 tools
    let list =
        handle_mcp_request_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).unwrap();
    for tool in [
        "nokyma_check",
        "nokyma_inspect",
        "nokyma_run",
        "nokyma_test",
        "nokyma_fmt",
        "nokyma_stdlib",
        "nokyma_apply_fix",
        "nokyma_repro",
        "nokyma_disasm",
        "nokyma_explain",
    ] {
        assert!(list.contains(tool), "missing MCP tool {}", tool);
    }

    // 2. inspect -> stdlib -> check (fails NK1205) -> explain -> repro -> apply_fix -> fmt -> test
    let inspect = call_tool(
        2,
        "nokyma_inspect",
        r#"{"path":"std/option.nk","mode":"index"}"#,
    );
    assert!(inspect.contains("\"isError\":false") && inspect.contains("option_unwrap_or"));

    let stdlib = call_tool(3, "nokyma_stdlib", r#"{"query":"option","limit":5}"#);
    assert!(stdlib.contains("std/option.nk"));

    let broken_src = r#"import "std/option.nk"
fn compute()->Int{
let total=1
total=total+option_unwrap_or(Option::Some(41),0)
return total
}
test "compute works"{
assert(compute()==42,"42")
}
"#;
    let check_args = format!(
        r#"{{"source":{}}}"#,
        nokyma_json::escape_json_str(broken_src)
    );
    let check_err = call_tool(4, "nokyma_check", &check_args);
    assert!(
        check_err.contains("\"isError\":true") && check_err.contains("NK1205"),
        "expected NK1205: {}",
        check_err
    );

    let explain = call_tool(5, "nokyma_explain", r#"{"code":"NK1205","lang":"en"}"#);
    assert!(explain.contains("\"isError\":false") && explain.contains("NK1205"));

    let repro_dir = dir.join("mcp_repro");
    let repro_args = format!(
        r#"{{"source":{},"out_dir":{},"mode":"check"}}"#,
        nokyma_json::escape_json_str(broken_src),
        nokyma_json::escape_json_str(&repro_dir.display().to_string())
    );
    let repro_resp = call_tool(6, "nokyma_repro", &repro_args);
    assert!(
        repro_resp.contains("\"isError\":false") && repro_dir.join("repro.nk").exists(),
        "repro failed: {}",
        repro_resp
    );

    let fix_args = format!(
        r#"{{"source":{},"auto_fix":true}}"#,
        nokyma_json::escape_json_str(broken_src)
    );
    let fix_resp = call_tool(7, "nokyma_apply_fix", &fix_args);
    assert!(
        fix_resp.contains("\"isError\":false") && fix_resp.contains("let mut total=1"),
        "apply_fix should fix NK1205: {}",
        fix_resp
    );

    // Format and test the repaired code
    let fixed_src = broken_src.replace("let total=1", "let mut total=1");
    let fmt_args = format!(
        r#"{{"source":{}}}"#,
        nokyma_json::escape_json_str(&fixed_src)
    );
    let fmt_resp = call_tool(8, "nokyma_fmt", &fmt_args);
    assert!(fmt_resp.contains("\"isError\":false"));

    let test_args = format!(
        r#"{{"source":{},"filter":"compute"}}"#,
        nokyma_json::escape_json_str(&fixed_src)
    );
    let test_resp = call_tool(9, "nokyma_test", &test_args);
    assert!(
        test_resp.contains("\"isError\":false") && test_resp.contains("\\\"passed\\\":1"),
        "repaired code should pass nokyma_test: {}",
        test_resp
    );

    let _ = fs::remove_dir_all(&dir);
}
