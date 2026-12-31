//! Phase 48 (`v2.1-b`, `#225`, `#226`):
//! - `#225`: SSE streaming (`text/event-stream`) on `POST /mcp` and `POST /a2a/tasks/sendSubscribe`
//!   + task lifecycle endpoints (`GET /a2a/tasks/<id>`, `POST /a2a/tasks/<id>/cancel`).
//! - `#226`: Fail-closed Bearer/Macaroon auth (`--auth-key`, `--require-macaroon`) on
//!   `nokymac mcp-serve --http` + `a2a_send_task()` client in `std/a2a.nk`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

fn pick_free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn wait_for_health(port: u16) {
    for _ in 0..40 {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            let _ = s
                .write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
            let mut buf = String::new();
            let _ = s.read_to_string(&mut buf);
            if buf.contains("200 OK") {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("mcp-serve --http did not become healthy on port {}", port);
}

fn raw_http(port: u16, method: &str, path: &str, extra_headers: &str, body: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect failed");
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {len}\r\n{extra_headers}Connection: close\r\n\r\n{body}",
        len = body.len()
    );
    s.write_all(req.as_bytes()).unwrap();
    let mut resp = String::new();
    s.read_to_string(&mut resp).unwrap();
    resp
}

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn p48_225_sse_streaming_and_task_lifecycle() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nokyma_p48_sse_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mod_path = dir.join("calc_agent.nk");
    std::fs::write(
        &mod_path,
        r#"
/// @mcp
/// @a2a
fn add_nums(a: Int, b: Int) -> Int {
    return a + b
}

fn main() -> Int {
    return add_nums(20, 22)
}
"#,
    )
    .unwrap();

    let port = pick_free_port();
    let child = Command::new(bin)
        .args([
            "mcp-serve",
            mod_path.to_str().unwrap(),
            "--http",
            &format!("127.0.0.1:{}", port),
            "--name",
            "calc-sse-agent",
            "--version",
            "2.1.0",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mcp-serve --http");
    let _guard = ChildGuard(child);
    wait_for_health(port);

    // 1. POST /mcp with Accept: text/event-stream -> SSE progress + message
    let mcp_sse = raw_http(
        port,
        "POST",
        "/mcp",
        "Accept: text/event-stream\r\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"add_nums","arguments":{"a":19,"b":23}}}"#,
    );
    assert!(
        mcp_sse.contains("Content-Type: text/event-stream"),
        "expected SSE content-type, got:\n{}",
        mcp_sse
    );
    assert!(
        mcp_sse.contains("event: progress"),
        "missing progress event"
    );
    assert!(
        mcp_sse.contains("event: message") && mcp_sse.contains("42"),
        "missing message event with 42:\n{}",
        mcp_sse
    );

    // 2. POST /a2a/tasks/sendSubscribe -> SSE status/artifact stream
    let a2a_sse = raw_http(
        port,
        "POST",
        "/a2a/tasks/sendSubscribe",
        "Accept: text/event-stream\r\n",
        r#"{"id":"task-sse-99","skill":"add_nums","arguments":{"a":100,"b":23}}"#,
    );
    assert!(a2a_sse.contains("Content-Type: text/event-stream"));
    assert!(a2a_sse.contains("\"state\":\"submitted\""));
    assert!(a2a_sse.contains("\"state\":\"working\""));
    assert!(a2a_sse.contains("event: artifact") && a2a_sse.contains("123"));
    assert!(a2a_sse.contains("\"final\":true") && a2a_sse.contains("\"state\":\"completed\""));

    // 3. GET /a2a/tasks/task-sse-99 -> stored completed state
    let get_resp = raw_http(port, "GET", "/a2a/tasks/task-sse-99", "", "");
    assert!(
        get_resp.contains("200 OK") && get_resp.contains("\"state\":\"completed\""),
        "expected completed task, got:\n{}",
        get_resp
    );

    // 4. POST /a2a/tasks/task-sse-99/cancel -> transitions to canceled
    let cancel_resp = raw_http(port, "POST", "/a2a/tasks/task-sse-99/cancel", "", "");
    assert!(
        cancel_resp.contains("200 OK") && cancel_resp.contains("\"state\":\"canceled\""),
        "expected canceled task, got:\n{}",
        cancel_resp
    );

    let get_after = raw_http(port, "GET", "/a2a/tasks/task-sse-99", "", "");
    assert!(get_after.contains("\"state\":\"canceled\""));

    // 5. Unknown task -> 404
    let missing = raw_http(port, "GET", "/a2a/tasks/does-not-exist", "", "");
    assert!(missing.contains("404 Not Found"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p48_226_macaroon_auth_and_a2a_send_task_e2e() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nokyma_p48_auth_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let srv_path = dir.join("secure_agent.nk");
    let cli_path = dir.join("client_agent.nk");

    std::fs::write(
        &srv_path,
        r#"
/// @mcp
/// @a2a
fn multiply(x: Int, y: Int) -> Int {
    return x * y
}

fn main() -> Int {
    return multiply(6, 7)
}
"#,
    )
    .unwrap();

    let port = pick_free_port();
    let root_key = "nokyma-v21-macaroon-root-secret-32b";
    let seed_hex = "1111111111111111111111111111111111111111111111111111111111111111";

    let child = Command::new(bin)
        .args([
            "mcp-serve",
            srv_path.to_str().unwrap(),
            "--http",
            &format!("127.0.0.1:{}", port),
            "--name",
            "secure-agent",
            "--version",
            "2.1.0",
            "--sign-seed",
            seed_hex,
            "--auth-key",
            root_key,
            "--require-macaroon",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn secure mcp-serve --http");
    let _guard = ChildGuard(child);
    wait_for_health(port);

    // 1. Unauthenticated request -> 401 Unauthorized
    let unauth = raw_http(
        port,
        "POST",
        "/a2a/tasks/send",
        "",
        r#"{"id":"t1","skill":"multiply","arguments":{"x":6,"y":7}}"#,
    );
    assert!(
        unauth.contains("401 Unauthorized"),
        "expected 401 Unauthorized, got:\n{}",
        unauth
    );

    // 2. Raw static Bearer secret rejected when --require-macaroon is enabled -> 403 Forbidden
    let raw_bearer = raw_http(
        port,
        "POST",
        "/a2a/tasks/send",
        &format!("Authorization: Bearer {}\r\n", root_key),
        r#"{"id":"t2","skill":"multiply","arguments":{"x":6,"y":7}}"#,
    );
    assert!(
        raw_bearer.contains("403 Forbidden") && raw_bearer.contains("macaroon_required"),
        "expected 403 macaroon_required, got:\n{}",
        raw_bearer
    );

    // 3. Real Nokyma client using std/a2a.nk: a2a_discover -> a2a_negotiate_macaroon -> a2a_send_task
    std::fs::write(
        &cli_path,
        format!(
            r#"
import "std/a2a.nk"

fn main(net: NetCap) -> Int {{
    let base = "http://127.0.0.1:{port}"
    let agent_res = a2a_discover(net, base, "")
    let agent = match agent_res {{
        Ok(a) => a,
        Err(e) => {{
            print("discover failed: " + e)
            return 1
        }}
    }}

    // Valid attenuated Macaroon (far future expiry)
    let mac = a2a_negotiate_macaroon("{root_key}", "tok-live-1", agent, "POST", "/a2a/tasks", 4102444800000)
    let resp = a2a_send_task(net, agent, "t-auth-1", "multiply", "{{\"x\":6,\"y\":7}}", mac)
    let ok_body = match resp {{
        Ok(body) => body,
        Err(e) => {{
            print("send failed: " + e)
            return 2
        }}
    }}
    assert(str_contains(ok_body, "42"), "authenticated task should return 42")

    // Wrong method caveat -> rejected with 403
    let bad_mac = a2a_negotiate_macaroon("{root_key}", "tok-bad-method", agent, "GET", "/a2a/tasks", 4102444800000)
    let bad_resp = a2a_send_task(net, agent, "t-auth-2", "multiply", "{{\"x\":6,\"y\":7}}", bad_mac)
    let rejected = match bad_resp {{
        Ok(_) => false,
        Err(e) => str_contains(e, "403")
    }}
    assert(rejected, "wrong-method macaroon must be rejected with 403")
    return 42
}}
"#,
            port = port,
            root_key = root_key
        ),
    )
    .unwrap();

    let allow_net = format!("127.0.0.1:{}", port);
    let run = Command::new(bin)
        .args(["run", "--allow-net", &allow_net, cli_path.to_str().unwrap()])
        .output()
        .expect("run client_agent.nk");
    assert!(
        run.status.success(),
        "client_agent.nk failed:\nSTDOUT:\n{}\nSTDERR:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout_str = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout_str.contains("Int(42)"),
        "expected Int(42), got:\n{}",
        stdout_str
    );

    let _ = std::fs::remove_dir_all(&dir);
}
