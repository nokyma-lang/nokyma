//! Phase 36c External Conformance Tests:
//! - S2 & S3 (#210): mcp-serve valid JSON-RPC (parsed by external python3 json.loads),
//!   struct argument dispatch, and mcp-codegen output passing `nokymac check`.
//! - S5 (#211): contract emit/verify/diff — real JSON Schema constraints for refined types
//!   (zero Rust Debug), dynamic OpenAPI info.title, requires/ensures breaking diff,
//!   and fail-closed `contract verify` without `--pubkey`.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn s2_s3_mcp_serve_and_codegen_external_python_json_conformance() {
    let dir = std::env::temp_dir().join(format!("nokyma_p36c_mcp_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let mod_path = dir.join("calc_service.nk");
    let mod_src = r#"
struct Order {
    item: String,
    qty: Int
}

fn add(a: Int, b: Int) -> Int {
    return a + b
}

fn order_total(o: Order, unit_price: Int) -> Int {
    return o.qty * unit_price
}
"#;
    fs::write(&mod_path, mod_src).unwrap();

    // 1. Test `mcp-serve` with 6 JSON-RPC lines, validated by external `python3` json.loads
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add","arguments":{"a":19,"b":23}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"order_total","arguments":{"o":{"item":"collar","qty":4},"unit_price":15}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"nonexistent","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"unknown/method","params":{}}"#,
    ];

    let mut child = Command::new(nokymac_bin())
        .args([
            "mcp-serve",
            mod_path.to_str().unwrap(),
            "--name",
            "calc",
            "--version",
            "1.4.0",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp-serve");

    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in &requests {
            writeln!(stdin, "{}", req).unwrap();
        }
    }
    let out = child.wait_with_output().expect("wait mcp-serve");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "mcp-serve failed.\nstdout: {}\nstderr: {}",
        stdout,
        stderr
    );

    // Pipe stdout to external Python 3 validator
    let py_script = r#"
import json, sys
lines = [l.strip() for l in sys.stdin.read().splitlines() if l.strip()]
assert len(lines) == 6, f"expected 6 JSON-RPC responses, got {len(lines)}: {lines}"
resps = [json.loads(l) for l in lines]
# 1. initialize
assert resps[0]["result"]["serverInfo"]["name"] == "calc", resps[0]
assert resps[0]["result"]["serverInfo"]["version"] == "1.4.0", resps[0]
# 2. tools/list
names = {t["name"] for t in resps[1]["result"]["tools"]}
assert "add" in names and "order_total" in names, names
# 3. tools/call add(19, 23) == 42
assert resps[2]["result"]["isError"] is False, resps[2]
assert resps[2]["result"]["content"][0]["text"] == "42", resps[2]
# 4. tools/call order_total({item: collar, qty: 4}, 15) == 60
assert resps[3]["result"]["isError"] is False, resps[3]
assert resps[3]["result"]["content"][0]["text"] == "60", resps[3]
# 5. unknown tool -> valid JSON with isError=True
assert resps[4]["result"]["isError"] is True, resps[4]
assert "Unknown tool" in resps[4]["result"]["content"][0]["text"], resps[4]
# 6. unknown method -> valid JSON-RPC error -32601
assert resps[5]["error"]["code"] == -32601, resps[5]
print("PYTHON_MCP_CONFORMANCE_OK")
"#;
    let mut py = Command::new("python3")
        .args(["-c", py_script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn python3");
    py.stdin
        .as_mut()
        .unwrap()
        .write_all(stdout.as_bytes())
        .unwrap();
    let py_out = py.wait_with_output().expect("wait python3");
    assert!(
        py_out.status.success(),
        "Python MCP conformance failed!\nraw mcp stdout:\n{}\npy stderr:\n{}",
        stdout,
        String::from_utf8_lossy(&py_out.stderr)
    );

    // 2. Test `mcp-codegen` generates valid Nokyma that passes `nokymac check`
    let gen_path = dir.join("calc_mcp_server.nk");
    let cg = Command::new(nokymac_bin())
        .args([
            "mcp-codegen",
            mod_path.to_str().unwrap(),
            "--out",
            gen_path.to_str().unwrap(),
            "--name",
            "calc",
            "--version",
            "1.4.0",
        ])
        .output()
        .expect("run mcp-codegen");
    assert!(
        cg.status.success(),
        "mcp-codegen failed: {}",
        String::from_utf8_lossy(&cg.stderr)
    );

    let chk = Command::new(nokymac_bin())
        .args(["check", gen_path.to_str().unwrap()])
        .output()
        .expect("run nokymac check on generated mcp server");
    assert!(
        chk.status.success(),
        "Generated mcp-codegen .nk failed `nokymac check`!\ngenerated:\n{}\nstderr:\n{}",
        fs::read_to_string(&gen_path).unwrap_or_default(),
        String::from_utf8_lossy(&chk.stderr)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn s5_contract_refinements_openapi_diff_and_strict_verify() {
    let dir = std::env::temp_dir().join(format!("nokyma_p36c_contract_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let v1_nk = dir.join("billing_v1.nk");
    let v2_nk = dir.join("billing_v2.nk");
    let c1_json = dir.join("billing_v1.contract.json");
    let c2_json = dir.join("billing_v2.contract.json");

    let v1_src = r#"
type Age = Int where value >= 13 and value <= 120

fn register(age: Age, amount: Int) -> Int
    requires amount > 0
    ensures result >= 0
{
    return amount
}
"#;
    // v2 tightens `requires` (amount > 100) and weakens `ensures` (removes result >= 0) -> BOTH breaking!
    let v2_src = r#"
type Age = Int where value >= 13 and value <= 120

fn register(age: Age, amount: Int) -> Int
    requires amount > 100
{
    return amount
}
"#;
    fs::write(&v1_nk, v1_src).unwrap();
    fs::write(&v2_nk, v2_src).unwrap();

    let seed = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";
    let emit1 = Command::new(nokymac_bin())
        .args([
            "contract",
            "emit",
            v1_nk.to_str().unwrap(),
            "--out",
            c1_json.to_str().unwrap(),
            "--sign-key",
            seed,
        ])
        .output()
        .expect("emit v1");
    assert!(
        emit1.status.success(),
        "emit v1 failed: {}",
        String::from_utf8_lossy(&emit1.stderr)
    );

    let emit2 = Command::new(nokymac_bin())
        .args([
            "contract",
            "emit",
            v2_nk.to_str().unwrap(),
            "--out",
            c2_json.to_str().unwrap(),
            "--sign-key",
            seed,
        ])
        .output()
        .expect("emit v2");
    assert!(
        emit2.status.success(),
        "emit v2 failed: {}",
        String::from_utf8_lossy(&emit2.stderr)
    );

    // 1. Validate contract v1 JSON + OpenAPI + refined Age schema via external Python 3
    let raw_c1 = fs::read_to_string(&c1_json).unwrap();
    let py_contract = r#"
import json, sys
doc = json.loads(sys.stdin.read())
# Refined Age must have real JSON Schema constraints & NO Rust Debug dump
age = doc["types"]["Age"]
assert "Binary {" not in (age.get("refinement") or ""), age
assert "value >= 13 and value <= 120" in age["refinement"], age
age_schema = json.loads(age["json_schema"])
assert age_schema["type"] == "integer", age_schema
assert age_schema["minimum"] == 13, age_schema
assert age_schema["maximum"] == 120, age_schema
# Function param `age` must share the EXACT same schema (not {"type":"object","x-nokyma-type":"Age"})
fn_schema = json.loads(doc["functions"]["register"]["input_schema_json"])
assert fn_schema["properties"]["age"] == age_schema, (fn_schema, age_schema)
# OpenAPI must NOT hardcode PetShop
oa = json.loads(doc["openapi_3_1_json"])
assert "PetShop" not in oa["info"]["title"], oa["info"]
assert oa["info"]["title"] == "billing_v1.nk", oa["info"]
print(doc["signature"]["pubkey"])
"#;
    let mut py = Command::new("python3")
        .args(["-c", py_contract])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn python3");
    py.stdin
        .as_mut()
        .unwrap()
        .write_all(raw_c1.as_bytes())
        .unwrap();
    let py_out = py.wait_with_output().expect("wait python3");
    assert!(
        py_out.status.success(),
        "Python contract validation failed!\nstderr: {}\ncontract: {}",
        String::from_utf8_lossy(&py_out.stderr),
        raw_c1
    );
    let pubkey = String::from_utf8_lossy(&py_out.stdout).trim().to_string();

    // 2. `contract verify` WITHOUT --pubkey must FAIL CLOSED
    let verify_no_pk = Command::new(nokymac_bin())
        .args(["contract", "verify", c1_json.to_str().unwrap()])
        .output()
        .expect("verify without pubkey");
    assert!(
        !verify_no_pk.status.success(),
        "contract verify without --pubkey must fail closed!"
    );

    // 3. `contract verify` WITH --pubkey must SUCCEED
    let verify_with_pk = Command::new(nokymac_bin())
        .args([
            "contract",
            "verify",
            c1_json.to_str().unwrap(),
            "--pubkey",
            &pubkey,
        ])
        .output()
        .expect("verify with pubkey");
    assert!(
        verify_with_pk.status.success(),
        "contract verify --pubkey failed: {}",
        String::from_utf8_lossy(&verify_with_pk.stderr)
    );

    // 4. `contract diff` must classify tightened `requires` and weakened `ensures` as BREAKING
    let diff = Command::new(nokymac_bin())
        .args([
            "contract",
            "diff",
            c1_json.to_str().unwrap(),
            c2_json.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("contract diff");
    assert!(
        !diff.status.success(),
        "contract diff should exit non-zero on breaking requires/ensures change"
    );
    let diff_stdout = String::from_utf8_lossy(&diff.stdout);
    assert!(
        diff_stdout.contains("function_requires_tightened"),
        "expected function_requires_tightened in diff:\n{}",
        diff_stdout
    );
    assert!(
        diff_stdout.contains("function_ensures_weakened"),
        "expected function_ensures_weakened in diff:\n{}",
        diff_stdout
    );

    let _ = fs::remove_dir_all(&dir);
}
