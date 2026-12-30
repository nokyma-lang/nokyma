//! Phase 56 (`v2.7`, Milestone `#53`: `#240`, `#241`):
//! - `#240`: Deep AST `v3` (`nokyma.ast.v3`) exporting full expression trees and resolved static
//!   types for every node, plus deterministic `nokymac ast --from-json` roundtrip
//!   (`source -> AST v3 -> canonical source`).
//! - `#241`: Statement & expression structural patch ops (`insert_stmt`, `replace_expr`, `wrap_try`)
//!   verified across 100 generated structural patches with zero syntax errors and atomic rollback.

use nokymac::fmt::format_source;
use nokymac::mcp::{
    apply_structural_ops_source, emit_canonical_ast_json_with_options, handle_mcp_request_line,
    reconstruct_source_from_ast_json,
};
use std::process::Command;

fn nokymac() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p56_240_ast_v3_full_expr_trees_resolved_types_and_from_json_roundtrip() {
    let dir = std::env::temp_dir().join(format!("nokyma_p56_v3_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let src = r#"
type Age = Int where value >= 13 and value <= 120

struct User {
    name: String where value.length >= 2,
    age: Age
}

fn score_user(u: User, bonus: Int = 5) -> (Int, String)
    requires bonus >= 0
{
    let total = u.age + bonus
    let label = if total >= 30 {
        "senior"
    } else {
        "junior"
    }
    return (total, label)
}

fn main() -> Int {
    let u = User { name: "Ada", age: 36 }
    let (pts, lbl) = score_user(u, 4)
    assert(pts == 40)
    assert(lbl == "senior")
    return 0
}
"#;
    let src_path = dir.join("sample.nk");
    let ast_path = dir.join("sample.ast.json");
    let rt_path = dir.join("sample_roundtrip.nk");
    std::fs::write(&src_path, src).unwrap();

    // 1. CLI `nokymac ast --json --full` emits nokyma.ast.v3 with full expr trees + resolved_type
    let ast_out = Command::new(nokymac())
        .args(["ast", "--json", "--full", src_path.to_str().unwrap()])
        .output()
        .expect("nokymac ast --json --full");
    assert!(
        ast_out.status.success(),
        "ast --full failed: {}",
        String::from_utf8_lossy(&ast_out.stderr)
    );
    let ast_json = String::from_utf8_lossy(&ast_out.stdout).to_string();
    assert!(
        ast_json.contains("\"schema\":\"nokyma.ast.v3\""),
        "Expected nokyma.ast.v3 schema, got: {}",
        &ast_json[..ast_json.len().min(300)]
    );
    assert!(
        ast_json.contains("\"resolved_type\":\"Int\"")
            && ast_json.contains("\"resolved_type\":\"String\"")
            && ast_json.contains("\"kind\":\"binary\"")
            && ast_json.contains("\"kind\":\"tuple\""),
        "Expected deep expr trees and resolved_type in AST v3 JSON"
    );
    std::fs::write(&ast_path, &ast_json).unwrap();

    // 2. CLI `nokymac ast --from-json <ast.json> --out <rt.nk>` reconstructs canonical source
    let rt_out = Command::new(nokymac())
        .args([
            "ast",
            "--from-json",
            ast_path.to_str().unwrap(),
            "--out",
            rt_path.to_str().unwrap(),
        ])
        .output()
        .expect("nokymac ast --from-json");
    assert!(
        rt_out.status.success(),
        "ast --from-json failed: {}",
        String::from_utf8_lossy(&rt_out.stderr)
    );

    let rt_src = std::fs::read_to_string(&rt_path).unwrap();
    let expected_fmt = format_source(src).expect("format original");
    assert_eq!(
        rt_src.trim(),
        expected_fmt.trim(),
        "AST v3 roundtrip must match canonical formatted source"
    );

    // 3. Reconstructed file passes `check` and `run`
    let run_out = Command::new(nokymac())
        .args(["run", rt_path.to_str().unwrap()])
        .output()
        .expect("run reconstructed");
    assert!(
        run_out.status.success(),
        "reconstructed file failed to run: {}",
        String::from_utf8_lossy(&run_out.stderr)
    );

    // 4. Property battery: 8 diverse language constructs roundtrip losslessly
    let corpus = [
        "fn add(a: Int, b: Int) -> Int {\n    return a + b\n}\n",
        "fn loops(n: Int) -> Int {\n    let mut s = 0\n    for i in 0..n {\n        s = s + i\n    }\n    return s\n}\n",
        "fn map_idx() -> Int {\n    let mut m: Map[String, Int] = map_new()\n    m[\"k\"] = 42\n    return m[\"k\"]\n}\n",
        "fn list_idx() -> Int {\n    let mut xs = [1, 2, 3]\n    xs[1] = 20\n    return xs[1]\n}\n",
        "fn matching(x: Int) -> String {\n    return match x {\n        0 => \"zero\",\n        _ => \"other\"\n    }\n}\n",
        "newtype UserId = String\n\nfn id_len(id: UserId) -> Int {\n    return id.value.length\n}\n",
        "fn try_prop(x: Int) -> Result[Int, String] {\n    if x < 0 {\n        return Err(\"neg\")\n    }\n    return Ok(x)\n}\n\nfn caller(x: Int) -> Result[Int, String] {\n    let v = try_prop(x)?\n    return Ok(v + 1)\n}\n",
        "test \"roundtrip test decl\" {\n    assert(1 + 1 == 2)\n}\n",
    ];
    for (i, sample) in corpus.iter().enumerate() {
        let j = emit_canonical_ast_json_with_options(sample, true)
            .unwrap_or_else(|e| panic!("emit v3 failed on case {}: {}", i, e));
        let reconstructed = reconstruct_source_from_ast_json(&j)
            .unwrap_or_else(|e| panic!("reconstruct failed on case {}: {}", i, e));
        let j2 = emit_canonical_ast_json_with_options(&reconstructed, true)
            .unwrap_or_else(|e| panic!("re-emit v3 failed on case {}: {}", i, e));
        // Extract ast_hash from both JSONs and assert identical canonical AST hash
        let h1 = j
            .split("\"ast_hash\":\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap();
        let h2 = j2
            .split("\"ast_hash\":\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap();
        assert_eq!(
            h1, h2,
            "AST hash drifted on roundtrip case {}:\norig:\n{}\nreconstructed:\n{}",
            i, sample, reconstructed
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p56_241_insert_stmt_replace_expr_wrap_try_and_100_generated_patches() {
    let base_src = r#"
fn safe_div(a: Int, b: Int) -> Result[Int, String] {
    if b == 0 {
        return Err("div by zero")
    }
    return Ok(a / b)
}

fn compute(a: Int, b: Int) -> Result[Int, String] {
    let q = safe_div(a, b)
    return q
}

fn pure_calc(x: Int) -> Int {
    let y = x + 1
    return y * 2
}
"#;

    // 1. wrap_try + insert_stmt + replace_expr combined
    let ops = r#"[
        {"op": "wrap_try", "fn": "compute", "target": "safe_div(a, b)"},
        {"op": "replace_expr", "fn": "compute", "target": "q", "replacement": "Ok(q + 10)"},
        {"op": "insert_stmt", "fn": "pure_calc", "stmt": "assert(x >= 0)", "index": 0},
        {"op": "replace_expr", "fn": "pure_calc", "target": "x + 1", "replacement": "x + 100"}
    ]"#;
    let rep = apply_structural_ops_source(base_src, ops).expect("apply ops");
    assert!(
        rep.ok,
        "Expected combined Phase 56 patch to succeed, error: {:?}\nsource:\n{}",
        rep.error, rep.formatted_source
    );
    assert_eq!(rep.ops_applied, 4);
    assert!(rep.formatted_source.contains("safe_div(a, b)?"));
    assert!(rep.formatted_source.contains("return Ok(q + 10)"));
    assert!(rep.formatted_source.contains("assert(x >= 0)"));
    assert!(rep.formatted_source.contains("x + 100"));

    // 2. Fail-closed rollback when wrap_try is applied inside a non-Result function
    let bad_ops = r#"[{"op": "wrap_try", "fn": "pure_calc", "stmt_index": 0}]"#;
    let bad_rep = apply_structural_ops_source(base_src, bad_ops).expect("bad patch report");
    assert!(
        !bad_rep.ok,
        "wrap_try in non-Result function must fail typecheck and roll back"
    );

    // 3. MCP `nokyma_patch_ops` exposes insert_stmt / replace_expr / wrap_try
    let mcp_req = serde_json_like_mcp_call(base_src);
    let mcp_resp = handle_mcp_request_line(&mcp_req).expect("mcp response");
    assert!(
        mcp_resp.contains("\\\"ok\\\":true") || mcp_resp.contains("\"ok\":true"),
        "MCP nokyma_patch_ops should succeed: {}",
        mcp_resp
    );

    // 4. Property verification: 100 generated structural patches with zero syntax errors
    for i in 0..100 {
        let step = i + 1;
        let gen_ops = match i % 3 {
            0 => format!(
                r#"[{{"op":"insert_stmt","fn":"pure_calc","stmt":"let step_{} = x + {}"}}]"#,
                step, step
            ),
            1 => format!(
                r#"[{{"op":"replace_expr","fn":"pure_calc","target":"y * 2","replacement":"y * {}"}}]"#,
                step + 2
            ),
            _ => format!(
                r#"[{{"op":"wrap_try","fn":"compute","target":"safe_div(a, b)"}},{{"op":"replace_expr","fn":"compute","target":"q","replacement":"Ok(q + {})"}}]"#,
                step
            ),
        };
        let r = apply_structural_ops_source(base_src, &gen_ops)
            .unwrap_or_else(|e| panic!("Generated patch #{} errored: {}", i, e));
        assert!(
            r.ok,
            "Generated patch #{} failed typecheck: {:?}",
            i, r.error
        );
        assert_ne!(
            r.ast_hash_before, r.ast_hash_after,
            "Generated patch #{} must change ast_hash",
            i
        );
    }
}

fn serde_json_like_mcp_call(src: &str) -> String {
    let esc_src = nokyma_json::JsonVal::Str(src.to_string()).to_canonical_string();
    let ops = r#"[{"op":"insert_stmt","fn":"pure_calc","stmt":"assert(x >= 0)","index":0}]"#;
    let esc_ops = nokyma_json::JsonVal::Str(ops.to_string()).to_canonical_string();
    format!(
        r#"{{"jsonrpc":"2.0","id":56,"method":"tools/call","params":{{"name":"nokyma_patch_ops","arguments":{{"source":{},"ops_json":{}}}}}}}"#,
        esc_src, esc_ops
    )
}
