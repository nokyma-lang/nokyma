//! Fase 10.2 — Kernel TCP Mínimo (`NetCap`), `import "std/..."` y Protocolos 100% Nativos en Nokyma
//! (`std/http_client.nk` y `std/resp.nk`) ejecutándose sobre sockets TCP reales.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::thread;

#[test]
fn test_native_http_and_resp_protocols_over_real_tcp_with_std_imports() {
    // 1. Real loopback HTTP/1.1 server
    let http_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let http_addr = http_listener.local_addr().unwrap().to_string();
    let http_srv = thread::spawn(move || {
        if let Ok((mut stream, _)) = http_listener.accept() {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"engine\":\"nokyma-native\"}";
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    // 2. Real loopback Redis RESP2 server
    let resp_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let resp_addr = resp_listener.local_addr().unwrap().to_string();
    let resp_srv = thread::spawn(move || {
        for _ in 0..2 {
            if let Ok((mut stream, _)) = resp_listener.accept() {
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("PING") {
                    let _ = stream.write_all(b"+PONG\r\n");
                } else if req.contains("GET") {
                    let _ = stream.write_all(b"$11\r\nnokyma-v010\r\n");
                }
                let _ = stream.flush();
            }
        }
    });

    // 3. Temp .nk program outside repo importing "std/http_client" and "std/resp"
    let tmp = std::env::temp_dir().join("nokyma_p10_02_native_protocols.nk");
    let src = format!(
        r#"
import "std/http_client"
import "std/resp"

fn main(net: NetCap) -> Int {{

    let http_res = http_native_get(net, "{http_addr}", "/status")
    assert(http_res.status == 200, "native HTTP/1.1 status")
    assert(str_contains(http_res.body, "nokyma-native"), "native HTTP/1.1 body")

    let pong = resp_ping(net, "{resp_addr}")
    assert(pong == "PONG", "native RESP2 PING")

    let val = resp_get(net, "{resp_addr}", "version")
    assert(val == "nokyma-v010", "native RESP2 GET")

    print("NATIVE_PROTOCOLS_OK")
    return 0
}}
"#,
        http_addr = http_addr,
        resp_addr = resp_addr
    );
    fs::write(&tmp, src).unwrap();

    let allow_net = format!("{},{}", http_addr, resp_addr);
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", "--allow-net", &allow_net, tmp.to_str().unwrap()])
        .output()
        .expect("Failed to execute nokymac run");
    let _ = fs::remove_file(&tmp);
    let _ = http_srv.join();
    let _ = resp_srv.join();

    assert!(
        out.status.success(),
        "Native protocols test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("NATIVE_PROTOCOLS_OK"),
        "stdout={}",
        String::from_utf8_lossy(&out.stdout)
    );
}
