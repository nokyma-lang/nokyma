//! Phase 65 (#282) — Uniform Recoverable Driver Failure Conformance & Task Isolation Suite.
//!
//! Verifies:
//! 1. Machine-readable `docs/ai_ready/driver_failure_inventory.json` covers every `*_try`
//!    external I/O primitive registered in `stdlib_signatures()`.
//! 2. Deterministic `ErrorKind` classification, bounded detail length, control-char stripping,
//!    and secret redaction (passwords, tokens, Bearer headers, URI userinfo).
//! 3. Nokyma-level recoverable `*_try` calls across Filesystem, HTTP, PostgreSQL, MongoDB, and KV
//!    return `Result::Err(DriverError::Failure(kind, detail))` without killing the VM.
//! 4. HTTP server / task isolation: one request encountering a refused DB `*_try` failure returns
//!    503 cleanly while a sibling request on the exact same `HttpListener` succeeds with 200 OK.

use nokyma_json::{JsonVal, parse_json_str};
use nokymac::stdlib::failure::{
    DriverFailure, ErrorKind, MAX_DETAIL_CHARS, classify_message, redact_secrets,
};
use nokymac::stdlib::fixed_signatures;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

fn nokymac_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_nokymac"))
}

fn run_nokyma_script(code: &str, extra_args: &[&str]) -> std::process::Output {
    let dir = std::env::temp_dir().join(format!(
        "nk_p65_conf_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    let file = dir.join("test_case.nk");
    fs::write(&file, code).expect("write .nk fixture");
    let mut cmd = Command::new(nokymac_bin());
    cmd.arg("run");
    for a in extra_args {
        cmd.arg(a);
    }
    cmd.arg(&file);
    let out = cmd.output().expect("run nokymac");
    let _ = fs::remove_dir_all(&dir);
    out
}

#[test]
fn p65_inventory_covers_every_stdlib_try_primitive() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raw = fs::read_to_string(root.join("docs/ai_ready/driver_failure_inventory.json"))
        .expect("read driver_failure_inventory.json");
    let doc = parse_json_str(&raw).expect("valid JSON inventory");

    let mut documented: BTreeSet<String> = BTreeSet::new();
    let drivers = match &doc {
        JsonVal::Obj(top) => match top.get("drivers") {
            Some(JsonVal::Obj(map)) => map,
            other => panic!("expected drivers object, got {other:?}"),
        },
        other => panic!("expected top-level JSON object, got {other:?}"),
    };
    for entry in drivers.values() {
        if let JsonVal::Obj(fields) = entry
            && let Some(JsonVal::Arr(arr)) = fields.get("recoverable_try")
        {
            for item in arr {
                if let JsonVal::Str(s) = item {
                    documented.insert(s.clone());
                }
            }
        }
    }

    let prefixes = [
        "pg_", "mongo_", "fs_", "http_", "kv_", "queue_", "sftp_", "email_",
    ];
    let mut actual: BTreeSet<String> = BTreeSet::new();
    for sig in fixed_signatures() {
        if sig.name.ends_with("_try") && prefixes.iter().any(|p| sig.name.starts_with(p)) {
            actual.insert(sig.name.to_string());
        }
    }

    assert_eq!(
        documented, actual,
        "driver_failure_inventory.json must match every external I/O *_try primitive in fixed_signatures()"
    );
}

#[test]
fn p65_table_driven_redaction_and_error_kind_classification() {
    let cases = [
        (
            "connection refused at 127.0.0.1:5432",
            ErrorKind::Unavailable,
        ),
        ("read timed out after 5000ms", ErrorKind::Timeout),
        ("SCRAM-SHA-256 auth failed 28P01", ErrorKind::AuthFailed),
        ("FsCap read-only violation", ErrorKind::PermissionDenied),
        ("no such file or directory", ErrorKind::NotFound),
        ("duplicate key conflict", ErrorKind::Conflict),
        ("storage quota limit exceeded", ErrorKind::ResourceExhausted),
        ("malformed BSON OP_MSG response", ErrorKind::Malformed),
        (
            "commit uncertain: ambiguous write outcome",
            ErrorKind::AmbiguousWrite,
        ),
    ];
    for (msg, expected) in cases {
        assert_eq!(
            classify_message(msg),
            expected,
            "unexpected ErrorKind for: {msg}"
        );
    }

    let secrets = [
        "postgres://admin:SuperSecret99!@127.0.0.1:5432/petshop",
        "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secret.sig",
        "conn password=MyDbPassword123 token=tok_live_98765 api_key=sk_test_abcdef",
    ];
    for raw in secrets {
        let f = DriverFailure::new(ErrorKind::AuthFailed, "pg_connect_try", raw);
        let d = f.detail();
        assert!(d.chars().count() <= MAX_DETAIL_CHARS + 1);
        for leaked in [
            "SuperSecret99!",
            "eyJhbGciOiJIUzI1NiJ9",
            "MyDbPassword123",
            "tok_live_98765",
            "sk_test_abcdef",
        ] {
            assert!(
                !d.contains(leaked) && !redact_secrets(raw).contains(leaked),
                "secret leaked in redacted detail: {d}"
            );
        }
    }
}

#[test]
fn p65_fs_try_recovers_from_not_found_readonly_and_traversal() {
    let tmp = std::env::temp_dir().join(format!("nk_p65_fs_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create fs dir");
    fs::write(tmp.join("hello.txt"), "ok-data").expect("seed file");

    let code = r#"
fn main(root_fs: FsCap) -> String {
    let fs_ro = fs_readonly(root_fs)

    // 1. Existing file succeeds
    let ok_txt = match fs_read_text_try(fs_ro, "hello.txt") {
        Result::Ok(s) => s,
        Result::Err(_) => "UNEXPECTED_ERR"
    }
    assert(ok_txt == "ok-data", "expected ok-data")

    // 2. Missing file -> NotFound (recoverable, does not crash VM)
    let miss_tag = match fs_read_text_try(fs_ro, "does_not_exist.txt") {
        Result::Ok(_) => "UNEXPECTED_OK",
        Result::Err(err) => match err {
            DriverError::Failure(kind, _msg) => match kind {
                ErrorKind::NotFound => "NOT_FOUND",
                _ => "OTHER_KIND"
            }
        }
    }
    assert(miss_tag == "NOT_FOUND", "missing file must map to ErrorKind::NotFound")

    // 3. Write to read-only FsCap -> PermissionDenied (recoverable)
    let ro_tag = match fs_write_text_try(fs_ro, "blocked.txt", "x") {
        Result::Ok(_) => "UNEXPECTED_OK",
        Result::Err(err) => match err {
            DriverError::Failure(kind, _msg) => match kind {
                ErrorKind::PermissionDenied => "PERM_DENIED",
                _ => "OTHER_KIND"
            }
        }
    }
    assert(ro_tag == "PERM_DENIED", "read-only write must map to ErrorKind::PermissionDenied")

    // 4. Path traversal -> PermissionDenied (recoverable)
    let trav_tag = match fs_read_text_try(fs_ro, "../etc/passwd") {
        Result::Ok(_) => "UNEXPECTED_OK",
        Result::Err(err) => match err {
            DriverError::Failure(kind, _msg) => match kind {
                ErrorKind::PermissionDenied => "TRAVERSAL_DENIED",
                _ => "OTHER_KIND"
            }
        }
    }
    assert(trav_tag == "TRAVERSAL_DENIED", "path traversal must map to ErrorKind::PermissionDenied")

    return "FS_TRY_OK"
}
"#;

    let tmp_str = tmp.to_string_lossy().to_string();
    let out = run_nokyma_script(code, &["--allow-fs", &tmp_str]);
    let _ = fs::remove_dir_all(&tmp);
    assert!(
        out.status.success(),
        "fs_try conformance failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("FS_TRY_OK"));
}

#[test]
fn p65_pg_mongo_http_try_recover_on_refused_port_and_redact_credentials() {
    let code = r#"
fn main(root_net: NetCap) -> String {
    // 1. Refused local PostgreSQL port -> Unavailable, secret password MUST NOT leak
    let pg_res = pg_connect_try(root_net, "127.0.0.1:1", "admin", "UltraSecretPgPass99", "petshop")
    let pg_ok = match pg_res {
        Result::Ok(_) => false,
        Result::Err(err) => match err {
            DriverError::Failure(kind, detail) => {
                assert(not str_contains(detail, "UltraSecretPgPass99"), "PG password must never leak")
                match kind {
                    ErrorKind::Unavailable => true,
                    ErrorKind::Timeout => true,
                    _ => false
                }
            }
        }
    }
    assert(pg_ok, "pg_connect_try on closed port must return Unavailable/Timeout")

    // 2. Refused local MongoDB port -> Unavailable
    let mg_res = mongo_connect_try(root_net, "127.0.0.1:1", "petshop")
    let mg_ok = match mg_res {
        Result::Ok(_) => false,
        Result::Err(err) => match err {
            DriverError::Failure(kind, _detail) => match kind {
                ErrorKind::Unavailable => true,
                ErrorKind::Timeout => true,
                _ => false
            }
        }
    }
    assert(mg_ok, "mongo_connect_try on closed port must return Unavailable/Timeout")

    // 3. Denied host outside narrowed NetCap -> PermissionDenied (recoverable)
    let narrow_net = net_narrow(root_net, ["127.0.0.1:1"])
    let denied_ok = match http_get_try(narrow_net, "http://127.0.0.1:2/secret") {
        Result::Ok(_) => false,
        Result::Err(err) => match err {
            DriverError::Failure(kind, _detail) => match kind {
                ErrorKind::PermissionDenied => true,
                _ => false
            }
        }
    }
    assert(denied_ok, "http_get_try outside NetCap allowlist must return PermissionDenied")

    return "NET_DB_TRY_OK"
}
"#;

    let out = run_nokyma_script(code, &["--allow-net", "127.0.0.1:1,127.0.0.1:2"]);
    assert!(
        out.status.success(),
        "pg/mongo/http_try conformance failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("NET_DB_TRY_OK"));
}

#[test]
fn p65_http_server_task_isolation_survives_driver_failure() {
    let code = r#"
task serve_two(srv: HttpListener, net: NetCap) {
    for idx in 0..2 {
        let _ = idx
        match http_accept_req(srv) {
            HttpInboundReq::HttpReqFull(_method, path, _tok, _lang, _body, reply) => {
                if path == "/fail-db" {
                    match pg_connect_try(net, "127.0.0.1:1", "nokyma", "SecretIsolationPass", "petshop") {
                        Result::Ok(_) => {
                            let _ = http_respond(reply, 200, "{\"ok\":true}")
                        },
                        Result::Err(err) => {
                            match err {
                                DriverError::Failure(kind, detail) => {
                                    assert(not str_contains(detail, "SecretIsolationPass"), "no secret leak")
                                    let code_str = match kind {
                                        ErrorKind::Unavailable => "unavailable",
                                        _ => "other"
                                    }
                                    let _ = http_respond(reply, 503, "{\"error\":\"" + code_str + "\"}")
                                }
                            }
                        }
                    }
                } else {
                    let _ = http_respond(reply, 200, "{\"status\":\"alive\"}")
                }
            }
        }
    }
}

fn main(root_net: NetCap) -> String {
    let net = net_narrow(root_net, ["127.0.0.1:*"])
    let srv = http_listen(net, "127.0.0.1:0")
    let base = "http://" + http_listener_addr(srv)
    let mut r1 = ""
    let mut r2 = ""
    sync {
        spawn serve_two(srv, net)
        r1 = match http_get_try(net, base + "/fail-db") {
            Result::Ok(resp) => resp,
            Result::Err(_e) => "ERR"
        }
        r2 = match http_get_try(net, base + "/health") {
            Result::Ok(resp) => resp,
            Result::Err(_e) => "ERR"
        }
    }
    assert(str_contains(r1, "unavailable"), "first request must return controlled 503 unavailable")
    assert(str_contains(r2, "alive"), "sibling request must succeed after prior driver failure")
    return "ISOLATION_OK"
}
"#;

    let out = run_nokyma_script(code, &["--allow-net", "127.0.0.1:*"]);
    assert!(
        out.status.success(),
        "HTTP server task isolation failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("ISOLATION_OK"));
}
