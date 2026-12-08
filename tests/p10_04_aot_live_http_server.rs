//! Fase 10.4 — Servidor HTTP/1.1 Nativo Vivo en Binario AOT ELF (`libnokyma_rt_cabi.a` v2).
//! Compila un microservicio `.nk` con `nokymac build --native`, arranca el binario ELF real,
//! envía una petición HTTP/1.1 por socket TCP y verifica la respuesta JSON + `Money` exacto.

mod common;

use common::make_temp_dir;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};

#[test]
fn test_live_native_aot_http_server_serves_real_json_money_request() {
    let dir = make_temp_dir("p10_04_aot_http_srv");
    let src_path = dir.join("quote_server.nk");
    let bin_path = dir.join("quote_server_elf");

    let src = r#"
fn main() -> Int {
    let h = http_aot_bind("127.0.0.1:0")
    assert(h >= 1, "bind failed")
    let addr = http_aot_addr(h)
    print(addr)

    let price = money_from_minor(2999, "EUR")
    let formatted = money_format("en-US", price, "symbol")
    let body = "{\"service\":\"nokyma-aot\",\"price\":\"" + formatted + "\"}"
    let req = http_aot_serve_once(h, 200, body)
    print(req)
    http_aot_close(h)
    return 0
}
"#;
    fs::write(&src_path, src).unwrap();

    // Ensure libnokyma_rt_cabi.a is fresh with nk_cabi_http_serve_once
    let cabi_build = Command::new("cargo")
        .args(["build", "-p", "nokyma-rt-cabi"])
        .output()
        .expect("cargo build nokyma-rt-cabi failed");
    assert!(
        cabi_build.status.success(),
        "nokyma-rt-cabi build failed: {}",
        String::from_utf8_lossy(&cabi_build.stderr)
    );

    let build = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "build",
            "--native",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("nokymac build --native failed");
    assert!(
        build.status.success(),
        "AOT build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut child = Command::new(&bin_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Failed to start native AOT HTTP server");

    let mut stdout_reader = BufReader::new(child.stdout.take().unwrap());
    let mut addr_line = String::new();
    stdout_reader.read_line(&mut addr_line).unwrap();
    let addr = addr_line.trim().to_string();
    assert!(
        addr.starts_with("127.0.0.1:"),
        "Expected bound address, got: '{}'",
        addr
    );

    let mut stream = TcpStream::connect(&addr).expect("Failed to connect to AOT ELF HTTP server");
    stream
        .write_all(b"GET /quote HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();

    let status = child.wait().unwrap();
    let _ = fs::remove_dir_all(&dir);

    assert!(
        status.success(),
        "AOT ELF HTTP server exited with {:?}",
        status
    );
    assert!(
        response.contains("HTTP/1.1 200 OK"),
        "response={}",
        response
    );
    assert!(
        response.contains("\"service\":\"nokyma-aot\"") && response.contains("€29.99"),
        "response={}",
        response
    );
}
