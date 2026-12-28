//! Phase 37 (v1.5-a) Integration Tests:
//! - #192: `nokymac impact <file.nk> --symbol <name> --json` & MCP `nokyma_impact`
//! - #193: Atomic MCP `nokyma_apply_edit` & CLI `nokymac patch` (check + contract diff + test + rollback)

use nokymac::mcp::handle_mcp_request_line;
use std::fs;
use std::process::Command;

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p37_impact_cli_and_mcp_direct_transitive_callers_and_tests() {
    let dir = std::env::temp_dir().join(format!("nokyma_p37_impact_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let file = dir.join("pricing.nk");
    let src = r#"
struct Price {
    cents: Int
}

fn base_tax(p: Price) -> Int {
    return p.cents / 10
}

fn calc_total(p: Price) -> Int {
    return p.cents + base_tax(p)
}

fn invoice_summary(p: Price) -> String {
    return "total=" + to_string(calc_total(p))
}

test "pricing invoice" {
    let p = Price { cents: 100 }
    assert(invoice_summary(p) == "total=110", "invoice matches")
}
"#;
    fs::write(&file, src).unwrap();

    // 1. CLI `nokymac impact --symbol base_tax --json`
    let out = Command::new(nokymac_bin())
        .args([
            "impact",
            file.to_str().unwrap(),
            "--symbol",
            "base_tax",
            "--json",
        ])
        .output()
        .expect("run nokymac impact");
    assert!(
        out.status.success(),
        "impact failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(r#""symbol":"base_tax""#), "{}", stdout);
    assert!(stdout.contains(r#""kind":"fn""#), "{}", stdout);
    assert!(
        stdout.contains(r#""direct_callers":["calc_total"]"#),
        "{}",
        stdout
    );
    assert!(
        stdout.contains(r#""transitive_callers":["invoice_summary"]"#),
        "{}",
        stdout
    );
    assert!(
        stdout.contains(r#""affected_tests":["pricing invoice"]"#),
        "{}",
        stdout
    );

    // 2. MCP `nokyma_impact`
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"nokyma_impact","arguments":{{"path":"{}","symbol":"Price"}}}}}}"#,
        file.to_str().unwrap().replace('\\', "/")
    );
    let resp = handle_mcp_request_line(&req).expect("mcp impact resp");
    assert!(resp.contains(r#""isError":false"#), "{}", resp);
    assert!(resp.contains(r#"\"kind\":\"struct\""#), "{}", resp);
    assert!(resp.contains(r#"\"base_tax\""#), "{}", resp);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p37_atomic_apply_edit_verifies_and_rolls_back_on_breaking_or_test_failure() {
    let dir = std::env::temp_dir().join(format!("nokyma_p37_edit_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let file = dir.join("calc.nk");
    let initial = r#"fn double(x: Int) -> Int {
    return x * 2
}

test "double works" {
    assert(double(21) == 42, "double 21 == 42")
}
"#;
    fs::write(&file, initial).unwrap();

    // 1. Valid non-breaking edit (x * 2 -> x + x) passes check + contract diff + tests
    let ok_req = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"nokyma_apply_edit","arguments":{{"path":"{}","old_text":"return x * 2","new_text":"return x + x"}}}}}}"#,
        file.to_str().unwrap().replace('\\', "/")
    );
    let ok_resp = handle_mcp_request_line(&ok_req).expect("ok edit resp");
    assert!(ok_resp.contains(r#""isError":false"#), "{}", ok_resp);
    assert!(ok_resp.contains(r#"\"tests_passed\":1"#), "{}", ok_resp);
    assert!(fs::read_to_string(&file).unwrap().contains("return x + x"));

    // 2. Breaking contract edit (adding a param) is REJECTED and ROLLED BACK when allow_breaking=false
    let break_req = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"nokyma_apply_edit","arguments":{{"path":"{}","old_text":"fn double(x: Int) -> Int","new_text":"fn double(x: Int, y: Int) -> Int"}}}}}}"#,
        file.to_str().unwrap().replace('\\', "/")
    );
    let break_resp = handle_mcp_request_line(&break_req).expect("break edit resp");
    assert!(break_resp.contains(r#""isError":true"#), "{}", break_resp);
    assert!(
        break_resp.contains(r#"\"rolled_back\":true"#),
        "{}",
        break_resp
    );
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("fn double(x: Int) -> Int"),
        "file must be rolled back after breaking edit"
    );

    // 3. Edit that breaks unit test (x + x -> x + 1) is REJECTED and ROLLED BACK
    let bad_test_req = format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"nokyma_apply_edit","arguments":{{"path":"{}","old_text":"return x + x","new_text":"return x + 1"}}}}}}"#,
        file.to_str().unwrap().replace('\\', "/")
    );
    let bad_resp = handle_mcp_request_line(&bad_test_req).expect("bad test edit resp");
    assert!(bad_resp.contains(r#""isError":true"#), "{}", bad_resp);
    assert!(bad_resp.contains(r#"\"phase\":\"test\""#), "{}", bad_resp);
    assert!(bad_resp.contains(r#"\"rolled_back\":true"#), "{}", bad_resp);
    assert!(
        fs::read_to_string(&file).unwrap().contains("return x + x"),
        "file must be rolled back after failing test"
    );

    let _ = fs::remove_dir_all(&dir);
}
