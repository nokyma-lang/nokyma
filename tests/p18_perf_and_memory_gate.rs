//! Phase 18 — Performance & Ultra-Low Memory Regression Gate (#63–#68)
//!
//! Verifica que las optimizaciones críticas de rendimiento y memoria no regresionen:
//! 1. Bytecode VM: `duped_vars`/`dropped_vars` acotados (sin fuga de 1.24 GB RSS) + `map_set` COW O(1).
//! 2. `nokyma-json`: `JsonTape` zero-copy y equivalencia con `parse_json_str`.
//! 3. `nokyma-http`: `HttpKeepAliveClient` reutiliza un único socket TCP para N peticiones.

use nokyma_http::{HttpClientOutcome, HttpKeepAliveClient};
use nokyma_json::{JsonTape, JsonVal, parse_json_str};
use nokyma_sec::NetCapData;
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{MemoryStats, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

fn compile_and_run_vm(src: &str) -> (Value, MemoryStats) {
    let tokens = lexer::tokenize(src).expect("lex");
    let program = parser::Parser::new(tokens).parse_program().expect("parse");
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled);
    let res = vm.execute_function("main", vec![]).expect("run");
    let stats = vm.memory_stats().clone();
    (res, stats)
}

#[test]
fn test_p18_1_vm_bounded_trace_and_fast_cow_map() {
    let src = r#"
fn main() -> Int {
    let m = map_new()
    let i = 0
    while i < 5000 {
        m = map_set(m, to_string(i), i)
        i = i + 1
    }
    let acc = 0
    let j = 0
    while j < 5000 {
        acc = acc + map_get_or(m, to_string(j), 0)
        j = j + 1
    }
    return acc
}
"#;
    let (res, stats) = compile_and_run_vm(src);
    assert!(
        matches!(res, Value::Int(12497500)),
        "unexpected result: {:?}",
        res
    );
    // 18.1: Trace vectors must remain strictly bounded (<= 2048) to prevent O(N) RSS leaks.
    assert!(
        stats.duped_vars.len() <= 2048,
        "duped_vars exceeded cap: {}",
        stats.duped_vars.len()
    );
    assert!(
        stats.dropped_vars.len() <= 2048,
        "dropped_vars exceeded cap: {}",
        stats.dropped_vars.len()
    );
    // 18.2: Perceus COW in-place reuse must trigger on `m = map_set(m, ...)`.
    assert!(
        stats.in_place_reuses >= 4900,
        "expected >= 4900 in-place map COW reuses, got {}",
        stats.in_place_reuses
    );
}

#[test]
fn test_p18_5_json_tape_zero_copy_and_fast_parser() {
    let sample = r#"{"id":42,"name":"nokyma_agent","active":true,"score":98.5,"nested":{"k":"v"},"tags":["a","b"]}"#;
    let tape = JsonTape::parse_object(sample).expect("tape parse");
    assert_eq!(tape.len(), 6);
    assert_eq!(tape.get_i64("id"), Some(42));
    assert_eq!(tape.get_str("name"), Some("nokyma_agent"));
    assert_eq!(tape.get_bool("active"), Some(true));
    assert_eq!(tape.get_f64("score"), Some(98.5));
    assert_eq!(tape.get_raw("nested"), Some(r#"{"k":"v"}"#));
    assert_eq!(tape.get_raw("tags"), Some(r#"["a","b"]"#));

    // Verify fast parse_string handles both unescaped and escaped strings identically
    let escaped = r#"{"plain":"hello world","esc":"line1\nline2\t\"quoted\"\\end"}"#;
    let parsed = parse_json_str(escaped).expect("parse escaped");
    if let JsonVal::Obj(map) = parsed {
        assert_eq!(map.get("plain"), Some(&JsonVal::Str("hello world".into())));
        assert_eq!(
            map.get("esc"),
            Some(&JsonVal::Str("line1\nline2\t\"quoted\"\\end".into()))
        );
    } else {
        panic!("expected JsonVal::Obj");
    }
}

#[test]
fn test_p18_6_http_keep_alive_reuses_single_tcp_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().unwrap();
    let host_port = format!("127.0.0.1:{}", addr.port());

    let server_handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let _ = stream.set_nodelay(true);
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        for idx in 0..5 {
            let mut req_line = String::new();
            if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                break;
            }
            loop {
                let mut hdr = String::new();
                if reader.read_line(&mut hdr).unwrap_or(0) == 0 {
                    break;
                }
                if hdr == "\r\n" || hdr == "\n" {
                    break;
                }
            }
            let body = format!(r#"{{"ok":true,"n":{}}}"#, idx);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });

    let cap = NetCapData {
        allowed_endpoints: std::collections::HashSet::from([host_port.clone()]),
    };
    let mut client =
        HttpKeepAliveClient::new(&cap, &host_port, Duration::from_secs(2)).expect("client");

    for idx in 0..5 {
        match client.request("GET", "/ping", None, None, Some(4096)) {
            HttpClientOutcome::Ok { status, body } => {
                assert_eq!(status, 200);
                assert_eq!(body, format!(r#"{{"ok":true,"n":{}}}"#, idx));
            }
            HttpClientOutcome::Err(e) => panic!("keep-alive request {} failed: {}", idx, e),
        }
    }

    let (reqs, conns) = client.stats();
    assert_eq!(reqs, 5, "expected 5 completed requests");
    assert_eq!(conns, 1, "expected 1 reused TCP connection, got {}", conns);

    server_handle.join().expect("server thread");
}
