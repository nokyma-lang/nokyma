mod common;

use common::make_temp_dir;
use nokyma_http::{
    AdmittedConcurrentHttpOutcome, ConcurrentHttpAcceptor, ConcurrentHttpOutcome,
    GracefulShutdown, HttpClientOutcome, bind_http_listener, parse_https_url, send_http_request,
    send_https_request, write_http_reply,
};
use nokyma_sec::NetCapData;
use std::fs;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

#[test]
fn test_https_tls13_netcap_ssrf_and_concurrent_http_acceptor() {
    // 1. HTTPS URL parsing & NetCap anti-SSRF enforcement
    let (host, hp, path) = parse_https_url("https://api.example.com/v1/pets").unwrap();
    assert_eq!(host, "api.example.com");
    assert_eq!(hp, "api.example.com:443");
    assert_eq!(path, "/v1/pets");

    let make_cap = |eps: &[&str]| NetCapData {
        allowed_endpoints: eps.iter().map(|s| s.to_string()).collect(),
    };

    let restricted = make_cap(&["127.0.0.1:18443"]);
    match send_https_request(
        &restricted,
        "GET",
        "https://evil.internal:443/secrets",
        None,
        None,
        None,
        None,
    ) {
        HttpClientOutcome::Err(e) => assert!(e.contains("NetCap"), "expected NetCap error: {}", e),
        other => panic!("SSRF must be blocked by NetCap, got {:?}", other),
    }

    // 2. Concurrent HTTP/1.1 multi-client test using ConcurrentHttpAcceptor
    let listener =
        bind_http_listener(&make_cap(&["127.0.0.1:0"]), "127.0.0.1:0").expect("bind loopback");
    let addr = listener.0.local_addr().unwrap();
    let addr_str = addr.to_string();
    let acceptor = ConcurrentHttpAcceptor::spawn(listener, 16, Some(65536));

    let server_thread = thread::spawn(move || {
        let mut requests = 0;
        let mut rejected = 0;
        while requests < 4 || rejected < 1 {
            match acceptor
                .recv_outcome_timeout(Duration::from_secs(5))
                .expect("acceptor remains connected")
            {
                ConcurrentHttpOutcome::Request(msg) => {
                    let body = format!("{{\"path\":\"{}\"}}", msg.path);
                    write_http_reply(msg.reply, 200, &body).expect("reply 200");
                    requests += 1;
                }
                ConcurrentHttpOutcome::Rejected(error) => {
                    assert!(error.contains("Invalid HTTP request"));
                    rejected += 1;
                }
                ConcurrentHttpOutcome::TimedOut => panic!("timed out waiting for HTTP request"),
            }
        }
        assert_eq!(rejected, 1, "one malformed client must be isolated");
    });

    // A malformed client must be reported without terminating the receive loop.
    let mut malformed = std::net::TcpStream::connect(addr).expect("connect malformed client");
    malformed
        .write_all(b"NOT A VALID REQUEST\r\n\r\n")
        .expect("write malformed request");
    drop(malformed);

    let mut handles = Vec::new();
    for i in 0..4 {
        let url = format!("http://{}/item/{}", addr, i);
        let ep = addr_str.clone();
        handles.push(thread::spawn(move || {
            let cap = NetCapData {
                allowed_endpoints: [ep].into_iter().collect(),
            };
            match send_http_request(&cap, "GET", &url, None, None, Some(65536)) {
                HttpClientOutcome::Ok { status, body } => {
                    assert_eq!(status, 200);
                    assert!(body.contains(&format!("/item/{}", i)));
                }
                HttpClientOutcome::Err(e) => panic!("concurrent request {} failed: {}", i, e),
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    server_thread.join().unwrap();
}

#[test]
fn test_aot_native_compiles_and_executes_assert_builtin() {
    let dir = make_temp_dir("p8_aot_assert");
    let src = dir.join("check_assert.nk");
    let bin = dir.join("check_assert_bin");
    fs::write(
        &src,
        "fn main() -> Int {\n    let x = 21 * 2\n    assert(x == 42, \"x must be 42\")\n    return x\n}\n",
    )
    .unwrap();

    let exe = env!("CARGO_BIN_EXE_nokymac");
    let build = Command::new(exe)
        .args([
            "build",
            "--native",
            "-o",
            bin.to_str().unwrap(),
            src.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "AOT build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let run = Command::new(&bin).stdout(Stdio::piped()).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "42");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_shutdown_aware_acceptor_holds_admission_guard_until_request_finishes() {
    let cap = NetCapData {
        allowed_endpoints: ["127.0.0.1:0".to_string()].into_iter().collect(),
    };
    let listener = bind_http_listener(&cap, "127.0.0.1:0").expect("bind loopback");
    let addr = listener.0.local_addr().unwrap();
    let shutdown = GracefulShutdown::new();
    let acceptor = ConcurrentHttpAcceptor::spawn_with_shutdown(
        listener,
        4,
        Some(4096),
        shutdown.clone(),
    );

    let mut admitted_client =
        std::net::TcpStream::connect(addr).expect("connect admitted client");
    admitted_client
        .write_all(b"GET /admitted HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n")
        .expect("write admitted request");
    let admitted = match acceptor
        .recv_outcome_timeout(Duration::from_secs(2))
        .expect("acceptor connected")
    {
        AdmittedConcurrentHttpOutcome::Request(request) => request,
        other => panic!(
            "expected admitted request, got {:?}",
            std::mem::discriminant(&other)
        ),
    };
    assert_eq!(admitted.message().path, "/admitted");
    assert_eq!(shutdown.in_flight_count(), 1);
    write_http_reply(admitted.message().reply.clone(), 200, r#"{"ok":true}"#)
        .expect("write admitted response");
    drop(admitted);
    assert!(shutdown.wait_drained(Duration::from_secs(1)));

    shutdown.trigger();
    let mut rejected_client =
        std::net::TcpStream::connect(addr).expect("connect after shutdown");
    rejected_client
        .write_all(b"GET /late HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n")
        .expect("write late request");
    let mut response = String::new();
    rejected_client
        .read_to_string(&mut response)
        .expect("read shutdown response");
    assert!(
        response.starts_with("HTTP/1.1 503"),
        "response={}",
        response
    );
    assert!(matches!(
        acceptor
            .recv_outcome_timeout(Duration::from_secs(2))
            .expect("acceptor remains connected"),
        AdmittedConcurrentHttpOutcome::ShuttingDown
    ));
    assert_eq!(shutdown.in_flight_count(), 0);
}
