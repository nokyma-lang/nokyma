//! Phases 34–36 (Axis A — Speed & Low Memory Consumption) integration tests:
//! - #186: Compact 16-byte `Value` representation
//! - #187: FNV-1a `NkFastMap` with deterministic canonical JSON/keys & string interning
//! - #188/#189/#204/#205: `CallDirect`, pooled operand stacks, `PushStr`, and ALU/branch superinstructions
//! - #190: First-class closures & indirect calls in native ISO C11 AOT
//! - #191: Expanded `nokyma-rt-cabi` bridge (`FsCap`, `sha256_hex`, `json_valid`, live `http_listen`/`http_accept_once`/`http_respond`)

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nokymac::frontend::{lexer, parser::Parser};
use nokymac::ir::{lower::LoweringContext, perceus::PerceusPass};
use nokymac::runtime::bytecode::compiler::BytecodeCompiler;
use nokymac::runtime::bytecode::opcodes::OpCode;
use nokymac::runtime::bytecode::vm::BytecodeVm;
use nokymac::runtime::vm::Value;
use nokymac::semantic::typecheck::TypeChecker;

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("nokyma_{}_{}_{}", tag, std::process::id(), nanos));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn compile_bc(src: &str) -> nokymac::runtime::bytecode::opcodes::CompiledModule {
    let tokens = lexer::tokenize(src).expect("lex");
    let program = Parser::new(tokens).parse_program().expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&program).expect("typecheck");
    let mut ir = LoweringContext::new().lower_program(&program);
    PerceusPass::transform_module(&mut ir);
    BytecodeCompiler::compile_module(&ir).expect("bytecode compile")
}

#[test]
fn p34_compact_value_and_canonical_fast_map() {
    assert!(
        std::mem::size_of::<Value>() <= 16,
        "Value size regressed above 16 bytes: {}",
        std::mem::size_of::<Value>()
    );

    let src = r#"
fn main() -> String {
    let m0 = map_new()
    let m1 = map_set(m0, "zeta", 1)
    let m2 = map_set(m1, "alpha", 2)
    let m3 = map_set(m2, "mid", 3)
    return json_encode(m3)
}
"#;
    let module = compile_bc(src);
    let mut vm = BytecodeVm::new(module);
    let out = vm.execute_function("main", vec![]).expect("vm run");
    assert!(
        matches!(out, Value::String(ref s) if s.as_str() == "{\"alpha\":2,\"mid\":3,\"zeta\":1}"),
        "expected canonical sorted JSON from NkFastMap, got {:?}",
        out
    );
}

#[test]
fn p35_call_direct_and_superinstructions_emitted_and_exact() {
    let src = r#"
fn collatz_steps(n_in: Int) -> Int {
    let mut n = n_in
    let mut steps = 0
    while n > 1 {
        if (n % 2) == 0 {
            n = n / 2
        } else {
            n = n * 3 + 1
        }
        steps = steps + 1
    }
    return steps
}

fn main() -> Int {
    let mut i = 1
    let mut total = 0
    while i <= 1000 {
        let s = collatz_steps(i)
        total = total + s
        i = i + 1
    }
    return total
}
"#;
    let module = compile_bc(src);
    let main_fn = module.functions.get("main").unwrap();
    assert!(
        main_fn
            .code
            .iter()
            .any(|op| matches!(op, OpCode::CallDirect { .. })),
        "expected CallDirect in main bytecode: {:?}",
        main_fn.code
    );
    let step_fn = module.functions.get("collatz_steps").unwrap();
    assert!(
        step_fn
            .code
            .iter()
            .any(|op| matches!(op, OpCode::JumpIfLocalLeInt(..)))
            && step_fn
                .code
                .iter()
                .any(|op| matches!(op, OpCode::JumpIfLocalModIntNeqZero(..)))
            && step_fn
                .code
                .iter()
                .any(|op| matches!(op, OpCode::DivLocalInt(..)))
            && step_fn
                .code
                .iter()
                .any(|op| matches!(op, OpCode::MulAddLocalInt(..))),
        "expected Phase 35 superinstructions in collatz_steps: {:?}",
        step_fn.code
    );

    let mut vm = BytecodeVm::new(module);
    let out = vm.execute_function("main", vec![]).expect("collatz run");
    assert!(matches!(out, Value::Int(59542)), "got {:?}", out);
}

#[test]
fn p36_aot_first_class_closures_and_captures() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p36_closures");
    let src_path = dir.join("closures.nk");
    let exe_path = dir.join("closures_bin");

    fs::write(
        &src_path,
        r#"
fn apply_twice(f: Fn(Int) -> Int, x: Int) -> Int {
    let first = f(x)
    return f(first)
}

fn make_adder(delta: Int) -> Fn(Int) -> Int {
    let f = (v: Int) => v + delta
    return f
}

fn main() -> Int {
    let add7 = make_adder(7)
    let a = apply_twice(add7, 10)
    let scale = 3
    let mul = (v: Int) => v * scale
    let b = apply_twice(mul, 2)
    return a + b
}
"#,
    )
    .unwrap();

    let build = Command::new(bin)
        .args([
            "build",
            "--native",
            "-o",
            exe_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "AOT closure build failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    let run = Command::new(&exe_path).output().unwrap();
    assert!(
        run.status.success(),
        "AOT closure binary failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout).trim().to_string();
    // apply_twice(+7, 10) = 24; apply_twice(*3, 2) = 18; 24 + 18 = 42
    assert_eq!(stdout, "42", "unexpected AOT closure output: {}", stdout);
}

#[test]
fn p36_aot_cabi_fs_crypto_json_and_live_http_server() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p36_cabi");
    let sandbox_dir = dir.join("sandbox");
    fs::create_dir_all(&sandbox_dir).unwrap();
    let src_path = dir.join("cabi_srv.nk");
    let exe_path = dir.join("cabi_srv_bin");
    let addr_file = sandbox_dir.join("addr.txt");

    let nk_code = format!(
        r#"
fn main() -> Int {{
    let fs = fs_sandbox("{sandbox}")
    let _ = fs_write_text(fs, "hello.txt", "nokyma-aot")
    let txt = fs_read_text(fs, "hello.txt")
    let digest = sha256(txt)
    let ok_json = json_valid("{{\"ok\":true}}")
    if ok_json == false {{
        return 1
    }}

    let net = net_sandbox(["127.0.0.1:0"])
    let srv = http_listen(net, "127.0.0.1:0")
    let addr = http_listener_addr(srv)
    let _ = fs_write_text(fs, "addr.txt", addr)

    let req = http_accept_once(srv)
    match req {{
        HttpReq(method, path, _tok, _body, reply) => {{
            let payload = "{{\"method\":\"" + method + "\",\"path\":\"" + path + "\",\"sha256\":\"" + digest + "\"}}"
            let _ = http_respond(reply, 200, payload)
        }}
    }}
    return 0
}}
"#,
        sandbox = sandbox_dir.to_str().unwrap()
    );
    fs::write(&src_path, nk_code).unwrap();

    let build = Command::new(bin)
        .args([
            "build",
            "--native",
            "-o",
            exe_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "AOT C-ABI build failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    let mut child = Command::new(&exe_path).spawn().expect("spawn AOT server");
    // Wait for server to write its ephemeral port
    let mut addr = String::new();
    for _ in 0..100 {
        if let Ok(a) = fs::read_to_string(&addr_file)
            && !a.trim().is_empty()
        {
            addr = a.trim().to_string();
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(!addr.is_empty(), "AOT server did not publish addr.txt");

    let mut stream = TcpStream::connect(&addr).expect("connect to AOT HTTP server");
    stream
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();

    let status = child.wait().unwrap();
    assert!(status.success(), "AOT server exited with {:?}", status);
    assert!(
        resp.contains("200 OK")
            && resp.contains("\"method\":\"GET\"")
            && resp.contains("\"path\":\"/health\"")
            && resp.contains("\"sha256\":\""),
        "unexpected HTTP response from AOT server:\n{}",
        resp
    );
}
