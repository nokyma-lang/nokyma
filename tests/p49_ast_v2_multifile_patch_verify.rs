//! Phase 49 (`v2.2-a`, `#227`, `#228`):
//! - `#227`: Full AST JSON (`nokyma.ast.v2`), `add_import`, `update_body`, and multi-file `rename_symbol`.
//! - `#228`: Single-turn `nokymac verify --json` and MCP `nokyma_verify` tool.

use nokymac::mcp::handle_mcp_request_line;
use std::process::Command;

#[test]
fn p49_227_full_ast_v2_and_multifile_structural_patch() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nokyma_p49_227_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let lib_path = dir.join("math_lib.nk");
    let app_path = dir.join("app.nk");

    std::fs::write(
        &lib_path,
        r#"struct MoneyVal {
    cents: Int
}

fn calc_tax(m: MoneyVal) -> Int
    requires m.cents >= 0
{
    return (m.cents * 21) / 100
}
"#,
    )
    .unwrap();

    std::fs::write(
        &app_path,
        r#"import "math_lib.nk"

fn main() -> Int {
    let v = MoneyVal { cents: 1000 }
    let t = calc_tax(v)
    assert(t == 210)
    return t
}
"#,
    )
    .unwrap();

    // 1. `nokymac ast --json --full` emits nokyma.ast.v2 with imports, contracts, calls, statements
    let ast_out = Command::new(bin)
        .args(["ast", "--json", "--full", app_path.to_str().unwrap()])
        .output()
        .expect("nokymac ast --full failed");
    assert!(ast_out.status.success());
    let ast_json = String::from_utf8_lossy(&ast_out.stdout);
    assert!(ast_json.contains("\"schema\":\"nokyma.ast.v2\""));
    assert!(ast_json.contains("\"imports\":[\"math_lib.nk\"]"));
    assert!(ast_json.contains("\"calls\":["));
    assert!(ast_json.contains("\"calc_tax\""));
    assert!(ast_json.contains("\"statements\":["));

    // 2. `add_import` + `update_body` on single file
    let single_path = dir.join("single.nk");
    std::fs::write(
        &single_path,
        "fn double_it(x: Int) -> Int\n    requires x >= 0\n{\n    return x\n}\n",
    )
    .unwrap();
    let patch1 = Command::new(bin)
        .args([
            "patch",
            single_path.to_str().unwrap(),
            "--ops-json",
            r#"[{"op":"add_import","path":"std/collections.nk"},{"op":"update_body","fn":"double_it","body":"return x * 2"}]"#,
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        patch1.status.success(),
        "add_import/update_body failed: {}",
        String::from_utf8_lossy(&patch1.stderr)
    );
    let updated_single = std::fs::read_to_string(&single_path).unwrap();
    assert!(updated_single.contains("import \"std/collections.nk\""));
    assert!(updated_single.contains("requires x >= 0"));
    assert!(updated_single.contains("return x * 2"));

    // 3. Multi-file atomic `rename_symbol` across app.nk + math_lib.nk
    let ops_mf = format!(
        r#"[{{"op":"rename_symbol","from":"calc_tax","to":"compute_vat","files":[{:?},{:?}]}}]"#,
        app_path.to_str().unwrap(),
        lib_path.to_str().unwrap()
    );
    let patch_mf = Command::new(bin)
        .args([
            "patch",
            app_path.to_str().unwrap(),
            "--ops-json",
            &ops_mf,
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        patch_mf.status.success(),
        "multi-file rename_symbol failed:\nSTDOUT: {}\nSTDERR: {}",
        String::from_utf8_lossy(&patch_mf.stdout),
        String::from_utf8_lossy(&patch_mf.stderr)
    );
    let mf_json = String::from_utf8_lossy(&patch_mf.stdout);
    assert!(mf_json.contains("\"ok\":true"));
    assert!(mf_json.contains("\"files_modified\":["));
    assert!(
        std::fs::read_to_string(&lib_path)
            .unwrap()
            .contains("fn compute_vat")
    );
    assert!(
        std::fs::read_to_string(&app_path)
            .unwrap()
            .contains("compute_vat(v)")
    );

    // Verify renamed multi-file app executes cleanly
    let run = Command::new(bin)
        .args(["run", app_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(run.status.success());
    assert!(String::from_utf8_lossy(&run.stdout).contains("Int(210)"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p49_228_single_turn_verify_cli_and_mcp() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nokyma_p49_228_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let nk_path = dir.join("verified.nk");
    let baseline_path = dir.join("baseline.contract.json");
    std::fs::write(
        &nk_path,
        "fn add(a: Int, b: Int) -> Int {\n    return a + b\n}\n\ntest \"add works\" {\n    assert(add(20, 22) == 42)\n}\n",
    )
    .unwrap();
    // Format canonically first
    let fmt_out = Command::new(bin)
        .args(["fmt", nk_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(fmt_out.status.success());

    // Emit baseline contract
    let c_out = Command::new(bin)
        .args([
            "contract",
            "emit",
            nk_path.to_str().unwrap(),
            "--out",
            baseline_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(c_out.status.success());

    // 1. CLI `nokymac verify --json --contract baseline.contract.json verified.nk`
    let ver = Command::new(bin)
        .args([
            "verify",
            "--json",
            "--contract",
            baseline_path.to_str().unwrap(),
            nk_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        ver.status.success(),
        "verify failed:\nSTDOUT: {}\nSTDERR: {}",
        String::from_utf8_lossy(&ver.stdout),
        String::from_utf8_lossy(&ver.stderr)
    );
    let vj = String::from_utf8_lossy(&ver.stdout);
    assert!(vj.contains("\"ok\":true"));
    assert!(vj.contains("\"fmt_ok\":true"));
    assert!(vj.contains("\"check_ok\":true"));
    assert!(vj.contains("\"tests_passed\":1"));
    assert!(vj.contains("\"contract_ok\":true"));

    // 2. MCP `nokyma_verify` tool call
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"nokyma_verify","arguments":{{"path":{:?},"contract_baseline":{:?}}}}}}}"#,
        nk_path.to_str().unwrap(),
        baseline_path.to_str().unwrap()
    );
    let mcp_resp = handle_mcp_request_line(&req).expect("mcp response");
    assert!(
        mcp_resp.contains("\\\"ok\\\":true") && mcp_resp.contains("\\\"tests_passed\\\":1"),
        "unexpected MCP nokyma_verify response: {}",
        mcp_resp
    );

    // 3. Breaking change detected in single-turn verify
    std::fs::write(
        &nk_path,
        "fn add(a: Int, b: Int, c: Int) -> Int {\n    return a + b + c\n}\n\ntest \"add works\" {\n    assert(add(20, 20, 2) == 42)\n}\n",
    )
    .unwrap();
    let _ = Command::new(bin)
        .args(["fmt", nk_path.to_str().unwrap()])
        .output();
    let ver_fail = Command::new(bin)
        .args([
            "verify",
            "--json",
            "--contract",
            baseline_path.to_str().unwrap(),
            nk_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !ver_fail.status.success(),
        "breaking contract change must fail verify"
    );
    let vfj = String::from_utf8_lossy(&ver_fail.stdout);
    assert!(vfj.contains("\"contract_ok\":false"));

    let _ = std::fs::remove_dir_all(&dir);
}
