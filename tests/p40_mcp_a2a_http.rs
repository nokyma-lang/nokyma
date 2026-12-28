//! Phase 40 (v1.6-a) Integration Tests:
//! - #198: `nokymac mcp-serve --http <addr>` serving `GET /.well-known/agent.json`,
//!   `POST /mcp`, and `POST /a2a/tasks/send`, verified by an external Python 3 HTTP client.
//! - #199: `std/a2a.nk` `a2a_discover(net, url, expected_pubkey)` with Ed25519 signature
//!   verification and `a2a_negotiate_macaroon` attenuation.

use std::fs;
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::Duration;

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

fn free_loopback_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    l.local_addr().unwrap().port()
}

#[test]
fn p40_mcp_http_a2a_tasks_and_live_a2a_discover() {
    let dir = std::env::temp_dir().join(format!("nokyma_p40_http_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // 1. Agent module exposed over HTTP MCP + A2A
    let agent_file = dir.join("calc_agent.nk");
    fs::write(
        &agent_file,
        r#"
/// Adds two integers deterministically.
fn add(a: Int, b: Int) -> Int {
    return a + b
}

/// Greets a caller by name.
fn greet(name: String) -> String {
    return "Hello, {name}!"
}
"#,
    )
    .unwrap();

    let port = free_loopback_port();
    let bind = format!("127.0.0.1:{}", port);
    let seed_hex = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";
    let seed_bytes = nokyma_sec::hex_to_bytes(seed_hex).unwrap();
    let mut seed_arr = [0u8; 32];
    seed_arr.copy_from_slice(&seed_bytes);
    let expected_pubkey =
        nokyma_sec::bytes_to_hex(&nokyma_sec::ed25519_public_from_seed(&seed_arr));

    let mut child = Command::new(nokymac_bin())
        .args([
            "mcp-serve",
            agent_file.to_str().unwrap(),
            "--http",
            &bind,
            "--name",
            "calc-agent",
            "--version",
            "1.6.0",
            "--sign-seed",
            seed_hex,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn nokymac mcp-serve --http");

    // Wait up to 5s for HTTP listener to accept connections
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

    // 2. External Python 3 interop test against /.well-known/agent.json, /mcp, and /a2a/tasks/send
    let py_script = format!(
        r#"
import json, urllib.request

base = "http://{bind}"

# A) GET /.well-known/agent.json
with urllib.request.urlopen(base + "/.well-known/agent.json", timeout=5) as r:
    assert r.status == 200
    card = json.loads(r.read().decode())
assert card["name"] == "calc-agent", card
assert card["version"] == "1.6.0", card
assert card["nokyma_pubkey"] == "{expected_pubkey}", card
assert len(card["nokyma_signature"]) == 128, card

# B) POST /mcp tools/list
req = urllib.request.Request(
    base + "/mcp",
    data=json.dumps({{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{{}}}}).encode(),
    headers={{"Content-Type":"application/json"}},
)
with urllib.request.urlopen(req, timeout=5) as r:
    assert r.status == 200
    assert r.headers.get("Mcp-Session-Id") == "nokyma-mcp-http-v1"
    mcp_list = json.loads(r.read().decode())
tool_names = {{t["name"] for t in mcp_list["result"]["tools"]}}
assert "add" in tool_names and "greet" in tool_names, tool_names

# C) POST /mcp tools/call
req = urllib.request.Request(
    base + "/mcp",
    data=json.dumps({{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"add","arguments":{{"a":19,"b":23}}}}}}).encode(),
    headers={{"Content-Type":"application/json"}},
)
with urllib.request.urlopen(req, timeout=5) as r:
    mcp_call = json.loads(r.read().decode())
assert "42" in mcp_call["result"]["content"][0]["text"], mcp_call

# D) POST /a2a/tasks/send (A2A JSON-RPC)
req = urllib.request.Request(
    base + "/a2a/tasks/send",
    data=json.dumps({{
        "jsonrpc": "2.0",
        "id": "rpc-7",
        "method": "tasks/send",
        "params": {{
            "id": "task-42",
            "message": {{"role": "user", "parts": [{{"type": "data", "data": {{"skill": "greet", "arguments": {{"name": "A2A"}}}}}}]}}
        }}
    }}).encode(),
    headers={{"Content-Type":"application/json"}},
)
with urllib.request.urlopen(req, timeout=5) as r:
    task_resp = json.loads(r.read().decode())
assert task_resp["result"]["id"] == "task-42", task_resp
assert task_resp["result"]["status"]["state"] == "completed", task_resp
assert "Hello, A2A!" in task_resp["result"]["artifacts"][0]["parts"][0]["text"], task_resp
print("PY_INTEROP_OK")
"#
    );

    let py_out = Command::new("python3")
        .args(["-c", &py_script])
        .output()
        .expect("run python3 A2A/MCP interop test");
    assert!(
        py_out.status.success(),
        "Python3 interop failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&py_out.stdout),
        String::from_utf8_lossy(&py_out.stderr)
    );
    assert!(String::from_utf8_lossy(&py_out.stdout).contains("PY_INTEROP_OK"));

    // 3. Live Nokyma client using `std/a2a.nk` `a2a_discover` + `a2a_negotiate_macaroon`
    let client_file = dir.join("discover_client.nk");
    fs::write(
        &client_file,
        format!(
            r#"
import "std/a2a.nk"

fn main() -> Int {{
    let net = net_sandbox(["{bind}"])
    let discovered = a2a_discover(net, "http://{bind}", "{expected_pubkey}")
    let agent = match discovered {{
        Result::Ok(a) => a,
        Result::Err(e) => {{
            assert(false, "discover failed: " + e)
            return 1
        }}
    }}
    assert(agent.name == "calc-agent", "discovered agent name")
    assert(agent.pubkey_hex == "{expected_pubkey}", "discovered pubkey matches")

    let tok = a2a_negotiate_macaroon("root-secret-32-bytes-ok-12345678", "tok-a2a", agent, "POST", "/a2a/tasks", 1700000060000)
    let ok = a2a_verify_macaroon("root-secret-32-bytes-ok-12345678", tok, "127.0.0.1", "POST", "/a2a/tasks/send", "NetCap", 1700000010000)
    let is_valid = match ok {{
        Result::Ok(v) => v,
        Result::Err(_) => false
    }}
    assert(is_valid, "negotiated macaroon verifies cleanly")
    print("A2A_DISCOVER_OK:" + agent.name)
    return 0
}}
"#
        ),
    )
    .unwrap();

    let nk_out = Command::new(nokymac_bin())
        .args(["run", client_file.to_str().unwrap()])
        .output()
        .expect("run discover_client.nk");

    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_dir_all(&dir);

    assert!(
        nk_out.status.success(),
        "discover_client.nk failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&nk_out.stdout),
        String::from_utf8_lossy(&nk_out.stderr)
    );
    assert!(String::from_utf8_lossy(&nk_out.stdout).contains("A2A_DISCOVER_OK:calc-agent"));
}
