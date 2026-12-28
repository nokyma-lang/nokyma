//! Phase 45 (v2.0-a) Integration Tests (#216):
//! - `nokymac ast --json <file>` deterministic canonical AST JSON with spans & `ast_hash`.
//! - `nokymac patch <file> --ops <ops.json>` zero-syntax-error structural edits with canonical
//!   formatting and atomic fail-closed rollback on typecheck failure.
//! - MCP tools `nokyma_ast` and `nokyma_patch_ops`.

use nokymac::mcp::handle_mcp_request_line;
use std::fs;
use std::process::Command;

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p45_ast_json_structural_patch_and_mcp_tools() {
    let dir = std::env::temp_dir().join(format!("nokyma_p45_ast_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let file = dir.join("calc.nk");
    fs::write(
        &file,
        r#"struct Item {
    price: Int
}

fn calc(x: Int) -> Int {
    return x * 2
}

fn main() -> Int {
    let v = calc(21)
    assert(v == 42, "calc works")
    return 0
}
"#,
    )
    .unwrap();

    // 1. `nokymac ast --json` is deterministic and valid JSON
    let ast1 = Command::new(nokymac_bin())
        .args(["ast", "--json", file.to_str().unwrap()])
        .output()
        .expect("run nokymac ast --json");
    assert!(ast1.status.success());
    let ast2 = Command::new(nokymac_bin())
        .args(["ast", "--json", file.to_str().unwrap()])
        .output()
        .expect("run nokymac ast --json again");
    assert_eq!(
        ast1.stdout, ast2.stdout,
        "canonical AST JSON must be deterministic"
    );
    let ast_str = String::from_utf8_lossy(&ast1.stdout);
    assert!(ast_str.contains("\"schema\":\"nokyma.ast.v1\""));
    assert!(ast_str.contains("\"ast_hash\":"));
    assert!(ast_str.contains("\"name\":\"calc\""));

    // 2. `nokymac patch <file> --ops ops.json` applies rename_fn + add_contract + add_param(default)
    let ops_file = dir.join("ops.json");
    fs::write(
        &ops_file,
        r#"[
  {"op": "rename_fn", "from": "calc", "to": "double_val"},
  {"op": "add_contract", "fn": "double_val", "kind": "requires", "expr": "x >= 0"},
  {"op": "add_param", "fn": "double_val", "param": "bonus", "type": "Int", "default": "0"},
  {"op": "add_decl", "source": "fn triple(n: Int) -> Int { return n * 3 }"}
]"#,
    )
    .unwrap();

    let patch_out = Command::new(nokymac_bin())
        .args([
            "patch",
            file.to_str().unwrap(),
            "--ops",
            ops_file.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run nokymac patch --ops");
    assert!(
        patch_out.status.success(),
        "patch --ops failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&patch_out.stdout),
        String::from_utf8_lossy(&patch_out.stderr)
    );
    let patch_json = String::from_utf8_lossy(&patch_out.stdout);
    assert!(patch_json.contains("\"ok\":true"));
    assert!(patch_json.contains("\"ops_applied\":4"));

    // Resulting file compiles, is canonically formatted, and runs cleanly
    let run_out = Command::new(nokymac_bin())
        .args(["run", file.to_str().unwrap()])
        .output()
        .expect("run patched file");
    assert!(run_out.status.success());

    // 3. Invalid structural op causing typecheck failure MUST roll back atomically
    let before_bad = fs::read_to_string(&file).unwrap();
    let bad_ops = r#"[{"op":"replace_fn","fn":"double_val","source":"fn double_val(x: Int) -> String { return x }"}]"#;
    let bad_out = Command::new(nokymac_bin())
        .args([
            "patch",
            file.to_str().unwrap(),
            "--ops-json",
            bad_ops,
            "--json",
        ])
        .output()
        .expect("run invalid patch --ops-json");
    assert!(!bad_out.status.success());
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        before_bad,
        "failed structural patch must not modify file on disk"
    );

    // 4. MCP tools `nokyma_ast` and `nokyma_patch_ops`
    let list_resp =
        handle_mcp_request_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#)
            .unwrap();
    assert!(list_resp.contains("nokyma_ast"));
    assert!(list_resp.contains("nokyma_patch_ops"));

    let mcp_ast_req = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"nokyma_ast","arguments":{{"path":"{}"}}}}}}"#,
        file.display()
    );
    let mcp_ast_resp = handle_mcp_request_line(&mcp_ast_req).unwrap();
    assert!(mcp_ast_resp.contains("nokyma.ast.v1"));
    assert!(mcp_ast_resp.contains("double_val"));

    let _ = fs::remove_dir_all(&dir);
}
