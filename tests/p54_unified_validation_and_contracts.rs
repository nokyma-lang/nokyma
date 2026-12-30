//! Phase 54 (`v2.5-b`, `#237`, `#238`):
//! - `#237`: Unified MCP & A2A argument validation enforcing refined `type` aliases (`Age`)
//!   and struct field `where` constraints at protocol boundaries.
//! - `#238`: Exact refined types & bounds in OpenAPI 3.1 (`contract dump`), directional
//!   `contract diff` (relaxing `requires` is non-breaking, tightening is breaking), and
//!   upgraded `nokymac new a2a-agent` template.

use std::fs;
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::Duration;

fn nokymac() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

fn free_loopback_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    l.local_addr().unwrap().port()
}

#[test]
fn p54_237_mcp_and_a2a_enforce_type_and_field_refinements() {
    let dir = std::env::temp_dir().join(format!("nokyma_p54_mcp_ref_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let agent_file = dir.join("registration_agent.nk");
    fs::write(
        &agent_file,
        r#"
type Age = Int where value >= 13 and value <= 120

struct Registration {
    username: String where value.length >= 3,
    age: Age,
}

/// Registers a user after validating refined Age and username constraints.
fn register_user(reg: Registration) -> String {
    return "registered:{reg.username}:{reg.age}"
}
"#,
    )
    .unwrap();

    let port = free_loopback_port();
    let bind = format!("127.0.0.1:{}", port);

    let mut child = Command::new(nokymac())
        .args([
            "mcp-serve",
            agent_file.to_str().unwrap(),
            "--http",
            &bind,
            "--name",
            "reg-agent",
            "--version",
            "2.5.0",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn nokymac mcp-serve --http");

    let mut ready = false;
    for _ in 0..50 {
        if std::net::TcpStream::connect(&bind).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !ready {
        let _ = child.kill();
        panic!("mcp-serve --http did not become ready on {}", bind);
    }

    let py_script = format!(
        r#"
import json, urllib.request

def post(path, payload):
    req = urllib.request.Request(
        "http://{bind}" + path,
        data=json.dumps(payload).encode("utf-8"),
        headers={{"Content-Type": "application/json"}},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=5) as resp:
        return json.loads(resp.read().decode("utf-8"))

# 1. Valid MCP call -> succeeds
ok = post("/mcp", {{
    "jsonrpc": "2.0", "id": 1, "method": "tools/call",
    "params": {{"name": "register_user", "arguments": {{"reg": {{"username": "alice", "age": 36}}}}}}
}})
assert not ok["result"].get("isError", False), f"Expected valid call to succeed: {{ok}}"
assert "registered:alice:36" in json.dumps(ok), f"Unexpected result: {{ok}}"

# 2. Age below minimum (7 < 13) -> rejected via MCP
low = post("/mcp", {{
    "jsonrpc": "2.0", "id": 2, "method": "tools/call",
    "params": {{"name": "register_user", "arguments": {{"reg": {{"username": "alice", "age": 7}}}}}}
}})
assert low["result"].get("isError") is True, f"Age=7 MUST be rejected: {{low}}"
assert "Age" in json.dumps(low), f"Expected Age in error message: {{low}}"

# 3. Age above maximum (200 > 120) -> rejected via A2A tasks/send
high = post("/a2a/tasks/send", {{
    "jsonrpc": "2.0", "id": 3, "method": "tasks/send",
    "params": {{"id": "t-high", "tool": "register_user", "arguments": {{"reg": {{"username": "alice", "age": 200}}}}}}
}})
high_txt = json.dumps(high)
assert "Age" in high_txt and ("failed" in high_txt or "isError" in high_txt or "violated" in high_txt), f"Age=200 MUST be rejected via A2A: {{high}}"

# 4. Struct field where constraint violated (username len < 3) -> rejected via MCP
short_u = post("/mcp", {{
    "jsonrpc": "2.0", "id": 4, "method": "tools/call",
    "params": {{"name": "register_user", "arguments": {{"reg": {{"username": "ab", "age": 36}}}}}}
}})
assert short_u["result"].get("isError") is True, f"Short username MUST be rejected: {{short_u}}"
assert "username" in json.dumps(short_u), f"Expected username in error message: {{short_u}}"

print("ALL_OK")
"#,
        bind = bind
    );

    let py_out = Command::new("python3")
        .args(["-c", &py_script])
        .output()
        .expect("run python3 verification");

    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_dir_all(&dir);

    assert!(
        py_out.status.success(),
        "MCP/A2A refinement validation failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&py_out.stdout),
        String::from_utf8_lossy(&py_out.stderr)
    );
}

#[test]
fn p54_238_openapi_emits_exact_refined_types_and_bounds() {
    let dir = std::env::temp_dir().join(format!("nokyma_p54_openapi_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let nk_path = dir.join("refined_api.nk");
    let contract_path = dir.join("refined_api.contract.json");
    fs::write(
        &nk_path,
        r#"
type Age = Int where value >= 13 and value <= 120

struct Registration {
    username: String where value.length >= 3,
    age: Age,
}

fn describe(reg: Registration) -> String {
    return "{reg.username}:{reg.age}"
}
"#,
    )
    .unwrap();

    let dump = Command::new(nokymac())
        .args([
            "contract",
            "emit",
            nk_path.to_str().unwrap(),
            "--out",
            contract_path.to_str().unwrap(),
        ])
        .output()
        .expect("contract emit");
    assert!(
        dump.status.success(),
        "contract emit failed: {}",
        String::from_utf8_lossy(&dump.stderr)
    );

    let raw = fs::read_to_string(&contract_path).unwrap();
    let parsed = nokyma_json::parse_json_str(&raw).expect("valid contract json");
    fn as_obj(
        v: &nokyma_json::JsonVal,
    ) -> Option<&std::collections::BTreeMap<String, nokyma_json::JsonVal>> {
        match v {
            nokyma_json::JsonVal::Obj(m) => Some(m),
            _ => None,
        }
    }
    fn as_str(v: &nokyma_json::JsonVal) -> Option<&str> {
        match v {
            nokyma_json::JsonVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_i64(v: &nokyma_json::JsonVal) -> Option<i64> {
        match v {
            nokyma_json::JsonVal::Num(n) => Some(*n as i64),
            _ => None,
        }
    }

    let openapi_str = as_obj(&parsed)
        .and_then(|o| o.get("openapi_3_1_json"))
        .and_then(as_str)
        .expect("openapi_3_1_json field");

    let openapi = nokyma_json::parse_json_str(openapi_str).expect("valid openapi json");
    let props = as_obj(&openapi)
        .and_then(|o| o.get("components"))
        .and_then(as_obj)
        .and_then(|o| o.get("schemas"))
        .and_then(as_obj)
        .and_then(|o| o.get("Registration"))
        .and_then(as_obj)
        .and_then(|o| o.get("properties"))
        .and_then(as_obj)
        .expect("Registration.properties in OpenAPI");

    let age_obj = props.get("age").and_then(as_obj).expect("age schema");
    assert_eq!(
        age_obj.get("type").and_then(as_str),
        Some("integer"),
        "Age must be integer in OpenAPI, not string: {:?}",
        age_obj
    );
    assert_eq!(
        age_obj.get("minimum").and_then(as_i64),
        Some(13),
        "Age minimum must be 13: {:?}",
        age_obj
    );
    assert_eq!(
        age_obj.get("maximum").and_then(as_i64),
        Some(120),
        "Age maximum must be 120: {:?}",
        age_obj
    );

    let user_obj = props
        .get("username")
        .and_then(as_obj)
        .expect("username schema");
    assert_eq!(
        user_obj.get("minLength").and_then(as_i64),
        Some(3),
        "username minLength must be 3: {:?}",
        user_obj
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p54_238_directional_contract_diff_requires_relaxation_vs_tightening() {
    let dir = std::env::temp_dir().join(format!("nokyma_p54_diff_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let v1 = dir.join("v1.nk");
    let v2_relaxed = dir.join("v2_relaxed.nk");
    let v2_tightened = dir.join("v2_tightened.nk");

    fs::write(
        &v1,
        r#"
fn charge(amount: Int) -> Int
    requires amount >= 10
{
    return amount
}
"#,
    )
    .unwrap();

    fs::write(
        &v2_relaxed,
        r#"
fn charge(amount: Int) -> Int
    requires amount >= 3
{
    return amount
}
"#,
    )
    .unwrap();

    fs::write(
        &v2_tightened,
        r#"
fn charge(amount: Int) -> Int
    requires amount >= 20
{
    return amount
}
"#,
    )
    .unwrap();

    let c1 = dir.join("v1.contract.json");
    let c2_rel = dir.join("v2_relaxed.contract.json");
    let c2_tig = dir.join("v2_tightened.contract.json");

    for (src, dst) in [(&v1, &c1), (&v2_relaxed, &c2_rel), (&v2_tightened, &c2_tig)] {
        let out = Command::new(nokymac())
            .args([
                "contract",
                "emit",
                src.to_str().unwrap(),
                "--out",
                dst.to_str().unwrap(),
            ])
            .output()
            .expect("emit contract");
        assert!(
            out.status.success(),
            "dump failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // Relaxing requires (amount >= 10 -> amount >= 3) MUST be non-breaking
    let diff_rel = Command::new(nokymac())
        .args([
            "contract",
            "diff",
            c1.to_str().unwrap(),
            c2_rel.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("contract diff relaxed");
    let rel_stdout = String::from_utf8_lossy(&diff_rel.stdout);
    assert!(
        diff_rel.status.success(),
        "Relaxing requires should be non-breaking!\nstdout: {}\nstderr: {}",
        rel_stdout,
        String::from_utf8_lossy(&diff_rel.stderr)
    );
    assert!(
        rel_stdout.contains("\"function_requires_relaxed\""),
        "Expected function_requires_relaxed in diff: {}",
        rel_stdout
    );

    // Tightening requires (amount >= 10 -> amount >= 20) MUST be breaking
    let diff_tig = Command::new(nokymac())
        .args([
            "contract",
            "diff",
            c1.to_str().unwrap(),
            c2_tig.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("contract diff tightened");
    let tig_stdout = String::from_utf8_lossy(&diff_tig.stdout);
    assert!(
        !diff_tig.status.success(),
        "Tightening requires must be breaking!\nstdout: {}",
        tig_stdout
    );
    assert!(
        tig_stdout.contains("\"function_requires_tightened\""),
        "Expected function_requires_tightened in diff: {}",
        tig_stdout
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p54_238_a2a_agent_scaffold_includes_refinements_and_passes_checks() {
    let dir = std::env::temp_dir().join(format!("nokyma_p54_a2a_tmpl_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    let scaffold = Command::new(nokymac())
        .args(["new", "a2a-agent", dir.to_str().unwrap()])
        .output()
        .expect("nokymac new a2a-agent");
    assert!(
        scaffold.status.success(),
        "nokymac new a2a-agent failed: {}",
        String::from_utf8_lossy(&scaffold.stderr)
    );

    let main_nk = dir.join("main.nk");
    let content = fs::read_to_string(&main_nk).expect("read scaffold main.nk");
    assert!(
        content.contains("type BatchLimit = Int where value >= 1 and value <= 1000"),
        "a2a-agent template should define refined BatchLimit"
    );
    assert!(
        content.contains("requires max_items >= 1"),
        "a2a-agent template should include requires contract"
    );

    for args in [
        vec!["check", main_nk.to_str().unwrap()],
        vec!["fmt", "--check", main_nk.to_str().unwrap()],
        vec!["test", main_nk.to_str().unwrap()],
    ] {
        let out = Command::new(nokymac())
            .args(&args)
            .output()
            .expect("run nokymac on scaffold");
        assert!(
            out.status.success(),
            "nokymac {:?} failed on a2a-agent scaffold:\nstdout: {}\nstderr: {}",
            args,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let _ = fs::remove_dir_all(&dir);
}
