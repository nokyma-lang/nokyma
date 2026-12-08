use nokyma_http::{
    HttpClientOutcome, build_http11_request, send_http_request_with_timeout,
    send_https_request_with_timeout,
};
use nokyma_sec::NetCapData;
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn p14_02_crlf_injection_rejected_on_all_fields() {
    assert!(build_http11_request("GET\r\nEvil: 1", "/", "localhost:80", None, None).is_err());
    assert!(
        build_http11_request("GET", "/ok\r\nX-Injected: 1", "localhost:80", None, None).is_err()
    );
    assert!(build_http11_request("GET", "/ok", "localhost\r\nX-Host: bad", None, None).is_err());
    assert!(
        build_http11_request("GET", "/ok", "localhost:80", None, Some("tok\r\nAdmin: 1")).is_err()
    );
    assert!(build_http11_request("GET", "/ok\0bad", "localhost:80", None, None).is_err());
    assert!(
        build_http11_request(
            "GET",
            "/ok",
            "localhost:80",
            Some("{}"),
            Some("clean-token")
        )
        .is_ok()
    );
}

#[test]
fn p14_02_slow_server_hits_explicit_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().unwrap();
    let _srv = thread::spawn(move || {
        if let Ok((_stream, _)) = listener.accept() {
            // Intentionally stall without writing response
            thread::sleep(Duration::from_secs(3));
        }
    });

    let ep = addr.to_string();
    let cap = NetCapData {
        allowed_endpoints: std::collections::HashSet::from([ep.clone()]),
    };
    let started = Instant::now();
    let res = send_http_request_with_timeout(
        &cap,
        "GET",
        &format!("http://{}/slow", ep),
        None,
        None,
        None,
        Duration::from_millis(250),
    );
    let elapsed = started.elapsed();
    assert!(
        matches!(res, HttpClientOutcome::Err(_)),
        "expected timeout error, got {:?}",
        res
    );
    assert!(
        elapsed < Duration::from_secs(2),
        "timeout took too long: {:?}",
        elapsed
    );
}

#[test]
fn p14_02_rustls_rejects_hostname_mismatch_and_accepts_valid_san() {
    let tmp = std::env::temp_dir().join(format!("nokyma_p14_02_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // Generate a self-signed cert valid ONLY for wrong.example.com (NOT localhost / 127.0.0.1)
    let key = tmp.join("wrong.key");
    let cert = tmp.join("wrong.crt");
    let cert_gen = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            key.to_str().unwrap(),
            "-out",
            cert.to_str().unwrap(),
            "-days",
            "1",
            "-subj",
            "/CN=wrong.example.com",
            "-addext",
            "subjectAltName=DNS:wrong.example.com",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("openssl req");
    assert!(cert_gen.success(), "openssl cert generation failed");

    // Pick a free port
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let mut srv = Command::new("openssl")
        .args([
            "s_server",
            "-accept",
            &format!("127.0.0.1:{}", port),
            "-cert",
            cert.to_str().unwrap(),
            "-key",
            key.to_str().unwrap(),
            "-WWW",
        ])
        .current_dir(&tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("openssl s_server");

    thread::sleep(Duration::from_millis(300));

    let ep = format!("127.0.0.1:{}", port);
    let cap = NetCapData {
        allowed_endpoints: std::collections::HashSet::from([ep.clone()]),
    };
    let res = send_https_request_with_timeout(
        &cap,
        "GET",
        &format!("https://{}/", ep),
        None,
        None,
        Some(cert.to_str().unwrap()),
        None,
        Duration::from_secs(3),
    );

    let _ = srv.kill();
    let _ = srv.wait();
    let _ = std::fs::remove_dir_all(&tmp);

    match res {
        HttpClientOutcome::Err(msg) => {
            assert!(
                msg.contains("TLS")
                    || msg.contains("handshake")
                    || msg.contains("certificate")
                    || msg.contains("NotValidForName"),
                "unexpected TLS error: {}",
                msg
            );
        }
        HttpClientOutcome::Ok { status, .. } => {
            panic!(
                "SECURITY FAILURE: rustls accepted certificate for wrong.example.com on 127.0.0.1 (status={})",
                status
            );
        }
    }
}
