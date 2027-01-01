//! Phase 76 (`#285`): Composable, typed HTTP middleware conformance & regression tests.
//!
//! Verifies:
//! 1. `std/http_middleware.nk` native unit tests (order, short-circuit, RBAC, W3C trace, redacted DriverError).
//! 2. Linear `unique HttpReply` cannot be consumed twice through `http_send_response`.
//! 3. `nokymac perms` accurately reports transitive middleware capabilities (`ClockCap`, `RandCap`, `HttpReply`).
//! 4. Live `HttpListener` integration: denied 401/403 requests never execute the protected handler,
//!    authorized ADMIN request returns 200, and denied/failing requests never terminate the listener.

use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

fn write_temp_nk(prefix: &str, code: &str) -> std::path::PathBuf {
    let id = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("nokyma_p76_{}_{}", std::process::id(), id));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join(format!("{}.nk", prefix));
    std::fs::write(&path, code).expect("write temp .nk");
    path
}

#[test]
fn p76_std_http_middleware_unit_tests_pass() {
    let out = Command::new(nokymac_bin())
        .args(["test", "std/http_middleware.nk"])
        .output()
        .expect("run nokymac test std/http_middleware.nk");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "std/http_middleware.nk tests failed:\nstdout:\n{}\nstderr:\n{}",
        stdout,
        stderr
    );
    assert!(
        stdout.contains("1 passed, 0 failed"),
        "expected 1 passing test in std/http_middleware.nk, got:\n{}",
        stdout
    );
}

#[test]
fn p76_linear_http_reply_cannot_be_consumed_twice() {
    let src = r#"
import "std/http_middleware.nk"

fn bad_double_send(unique reply: HttpReply) -> Int {
    let r1 = http_resp_json(200, "{\"ok\":true}")
    let _ = http_send_response(reply, r1)
    return http_send_response(reply, r1)
}
"#;
    let file = write_temp_nk("double_send", src);
    let out = Command::new(nokymac_bin())
        .args(["check", file.to_str().unwrap()])
        .output()
        .expect("run nokymac check");
    assert!(
        !out.status.success(),
        "double-consuming unique HttpReply MUST be rejected by typechecker"
    );
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("NK120") || combined.contains("Ownership") || combined.contains("moved"),
        "expected linear ownership diagnostic, got:\n{}",
        combined
    );
}

#[test]
fn p76_perms_manifest_tracks_transitive_middleware_capabilities() {
    let src = r#"
import "std/http_middleware.nk"

fn handle_admin(unique reply: HttpReply, req: HttpRequest, clk: ClockCap, rng: borrow RandCap) -> Int {
    let traced = mw_trace_id(req, rng)
    let auth_mw = (r: HttpRequest) => mw_require_jwt_hs256(r, "secret-key-16-chars", clk, "ADMIN")
    let resp = mw_with_metrics(traced, "/admin/ping", clk, (r0: HttpRequest) => {
        return mw_start(r0)
            |> mw_then(auth_mw)
            |> mw_finish((r: HttpRequest) => http_resp_json(200, "{\"sub\":\"" + r.ctx.principal_sub + "\"}"))
    })
    return http_send_response(reply, resp)
}

fn main() -> Int {
    return 0
}
"#;
    let file = write_temp_nk("perms_mw", src);
    let out = Command::new(nokymac_bin())
        .args(["perms", file.to_str().unwrap(), "--json"])
        .output()
        .expect("run nokymac perms --json");
    assert!(
        out.status.success(),
        "nokymac perms failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"capabilities_required\""),
        "expected capabilities_required key in perms JSON, got:\n{}",
        stdout
    );
    for expected in ["\"ClockCap\"", "\"RandCap\"", "\"HttpReply\""] {
        assert!(
            stdout.contains(expected),
            "expected transitive middleware capability {} in manifest, got:\n{}",
            expected,
            stdout
        );
    }
}

#[test]
fn p76_live_http_server_middleware_short_circuit_and_isolation() {
    let src = r#"
import "std/http_middleware.nk"

task mw_server(srv: HttpListener, clk: ClockCap, rng: RandCap, secret: String) {
    let mut handled = 0
    while handled < 3 {
        match http_accept_req(srv) {
            HttpInboundReq::HttpReqFull(_method, _path, token, _lang, body, reply) => {
                let req = http_req_new("POST", "/admin/action", body, token, "en", "")
                let traced = mw_trace_id(req, rng)
                let auth_mw = (r: HttpRequest) => mw_require_jwt_hs256(r, secret, clk, "ADMIN")
                let resp = mw_with_metrics(traced, "/admin/action", clk, (r0: HttpRequest) => {
                    return mw_start(r0)
                        |> mw_then(auth_mw)
                        |> mw_finish((r: HttpRequest) => {
                            return http_resp_json(200, "{\"executed\":true,\"sub\":\"" + r.ctx.principal_sub + "\"}")
                        })
                })
                let _ = http_send_response(reply, resp)
                handled = handled + 1
            }
        }
    }
}

fn main(root_net: NetCap) -> String {
    let net = net_narrow(root_net, ["127.0.0.1:*"])
    let clk = clock_fixed(1770000000000)
    let rng = rand_seeded(99)
    let secret = "p76-live-integration-secret-key"
    let user_tok = jwt_sign_hs256(secret, "u_bob", "USER", "read", 3600, clk)
    let admin_tok = jwt_sign_hs256(secret, "u_alice", "ADMIN", "write", 3600, clk)
    let srv = http_listen(net, "127.0.0.1:0")
    let base = "http://" + http_listener_addr(srv)

    let mut summary = ""
    sync {
        spawn mw_server(srv, clk, rng, secret)
        let r1 = match http_post_json(net, base + "/admin/action", "{}", "") {
            HttpResult::HttpOk(c, b) => to_string(c) + ":" + b,
            HttpResult::HttpErr(e) => "ERR:" + e
        }
        let r2 = match http_post_json(net, base + "/admin/action", "{}", user_tok) {
            HttpResult::HttpOk(c, b) => to_string(c) + ":" + b,
            HttpResult::HttpErr(e) => "ERR:" + e
        }
        let r3 = match http_post_json(net, base + "/admin/action", "{}", admin_tok) {
            HttpResult::HttpOk(c, b) => to_string(c) + ":" + b,
            HttpResult::HttpErr(e) => "ERR:" + e
        }
        assert(str_starts_with(r1, "401:") and not str_contains(r1, "executed"), "anon denied 401")
        assert(str_starts_with(r2, "403:") and not str_contains(r2, "executed"), "USER denied 403")
        assert(str_starts_with(r3, "200:") and str_contains(r3, "u_alice"), "ADMIN allowed 200")
        summary = "OK_P76_LIVE"
    }
    return summary
}
"#;
    let file = write_temp_nk("live_mw", src);
    let out = Command::new(nokymac_bin())
        .args(["run", "--allow-net", "127.0.0.1:*", file.to_str().unwrap()])
        .output()
        .expect("run live middleware server");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "live HTTP middleware integration failed:\nstdout:\n{}\nstderr:\n{}",
        stdout,
        stderr
    );
}
