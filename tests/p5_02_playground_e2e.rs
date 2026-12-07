use nokyma_playground::{start, PlaygroundConfig};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;

fn http_req(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let mut s = TcpStream::connect(addr).expect("connect playground");
    let payload = body.unwrap_or("");
    let req = format!(
        "{} {} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        method,
        path,
        payload.len(),
        payload
    );
    s.write_all(req.as_bytes()).unwrap();
    s.flush().unwrap();
    let mut raw = String::new();
    s.read_to_string(&mut raw).unwrap();
    let status = raw
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    let body_out = raw.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    (status, body_out)
}

#[test]
fn test_playground_compiler_sandbox_capability_denial_and_native_benchmark() {
    let handle = start(PlaygroundConfig {
        bind: "127.0.0.1:0".into(),
        nokymac_bin: PathBuf::from(env!("CARGO_BIN_EXE_nokymac")),
        petshop_url: "http://127.0.0.1:1".into(),
        ..PlaygroundConfig::default()
    })
    .expect("start playground");
    let addr = handle.local_addr();

    // 1. Meta lists 12 snippets and 8 languages
    let (st, meta) = http_req(addr, "GET", "/api/meta", None);
    assert_eq!(st, 200);
    assert!(meta.contains("12_i18n_money_dates"), "meta: {}", meta);
    assert!(meta.contains("\"ja\"") && meta.contains("\"zh\""));

    // 2. Check invalid code in Spanish -> NK1001
    let bad = r#"{"source":"fn main() -> Int { let x: Int = \"no\"\n return x }","lang":"es"}"#;
    let (st, chk) = http_req(addr, "POST", "/api/lang/check", Some(bad));
    assert_eq!(st, 200);
    assert!(chk.contains("NK1001") && chk.contains("Incompatibilidad"), "chk: {}", chk);

    // 3. Explain NK1201 in French
    let (st, exp) = http_req(addr, "POST", "/api/lang/explain", Some(r#"{"code":"NK1201","lang":"fr"}"#));
    assert_eq!(st, 200);
    assert!(exp.contains("use-after-move") && exp.contains("consommée"), "exp: {}", exp);

    // 4. Run pure i18n snippet
    let pure_i18n = r#"{"source":"fn main() -> String { let m = money_parse(\"100.00\", \"EUR\")\n return money_format(\"es-ES\", money_mul(m, \"1.21\"), \"symbol\") }","lang":"en"}"#;
    let (st, run_ok) = http_req(addr, "POST", "/api/lang/run", Some(pure_i18n));
    assert_eq!(st, 200);
    assert!(run_ok.contains("\"ok\":true") && run_ok.contains("121,00"), "run_ok: {}", run_ok);

    // 5. Sandbox refuses FsCap execution with HTTP 403 capability_denied
    let fs_prog = r#"{"source":"fn main() -> Bool { let fs = fs_sandbox(\"/tmp\")\n return fs_exists(fs, \"x\") }","lang":"en"}"#;
    let (st, denied) = http_req(addr, "POST", "/api/lang/run", Some(fs_prog));
    assert_eq!(st, 403, "expected 403, got {} {}", st, denied);
    assert!(denied.contains("capability_denied") && denied.contains("FsCap"), "denied: {}", denied);

    // 6. Native AOT vs Bytecode VM comparison
    let bench = r#"{"source":"fn fib(n: Int) -> Int { if n <= 1 { return n }\n return fib(n - 1) + fib(n - 2) }\nfn main() -> Int { return fib(20) }","lang":"en"}"#;
    let (st, nat) = http_req(addr, "POST", "/api/lang/native", Some(bench));
    assert_eq!(st, 200);
    assert!(nat.contains("\"ok\":true") && nat.contains("6765"), "nat: {}", nat);
    assert!(nat.contains("\"compile_ms\":") && nat.contains("\"vm_ms\":"), "nat: {}", nat);

    handle.shutdown();
}
