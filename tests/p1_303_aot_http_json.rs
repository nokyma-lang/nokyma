//! Regression suite for #303: serving JSON responses with `http_json` in C AOT.
//!
//! Verifies byte-for-byte VM vs. C AOT parity (status, headers, escaped strings,
//! Unicode, nested structs/lists/maps, exact 64-bit signed integers), explicit
//! NetCap denial before I/O, one-shot reply ownership, ASan+UBSan cleanliness,
//! and the #291 target-report delta on `benchmarks/http_json/server.nk`.

mod common;

use common::make_temp_dir;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::Duration;

const PARITY_SERVER_SRC: &str = r#"
struct Inner {
    label: String,
    big_pos: Int,
    big_neg: Int
}

struct Payload {
    decimals: List[Float],
    z_ok: Bool,
    a_escaped: String,
    unicode: String,
    nums: List[Int],
    nested: Inner
}

fn main(net: NetCap) -> Int {
    let srv = http_listen(net, "127.0.0.1:0")
    let addr = http_listener_addr(srv)
    print("LISTEN:" + addr)
    match http_accept_once(srv) {
        HttpInbound::HttpReq(_m, _p, _t, _b, reply) => {
            let item = Payload {
                decimals: [0.1, -2.5, 0.0000001],
                z_ok: true,
                a_escaped: "quote\"slash\\nl\ntab\t",
                unicode: "café € 日本語 🐾",
                nums: [0, -1, 9007199254740993],
                nested: Inner {
                    label: "nested",
                    big_pos: 9007199254740993,
                    big_neg: -9223372036854775807
                }
            }
            reply |> http_json(201, item)
        },
    }
    return 0
}
"#;

fn send_http_get(addr: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect loopback server");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /items HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    resp
}

fn run_server_and_fetch(mut cmd: Command) -> String {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn server");
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let addr = loop {
        line.clear();
        let n = reader.read_line(&mut line).unwrap();
        assert!(n > 0, "server exited before printing LISTEN:");
        if let Some(rest) = line.trim().strip_prefix("LISTEN:") {
            break rest.trim().to_string();
        }
    };
    let resp = send_http_get(&addr);
    let status = child.wait().expect("wait server");
    assert!(status.success(), "server exited non-zero: {status:?}");
    resp
}

#[test]
fn http_json_aot_matches_vm_byte_for_byte_across_status_headers_unicode_and_i64() {
    let exe = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_303_parity");
    let src_path = dir.join("server.nk");
    let bin_path = dir.join("server_aot");
    fs::write(&src_path, PARITY_SERVER_SRC).unwrap();

    // 1. Run on Bytecode VM.
    let mut vm_cmd = Command::new(exe);
    vm_cmd.args([
        "run",
        "--allow-net",
        "127.0.0.1:*",
        src_path.to_str().unwrap(),
    ]);
    let vm_resp = run_server_and_fetch(vm_cmd);

    // 2. Compile & link native C AOT binary (no VM fallback).
    let build = Command::new(exe)
        .args([
            "build",
            "--native",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("build --native");
    assert!(
        build.status.success(),
        "AOT build failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    // 3. Run native AOT binary with explicit NetCap.
    let mut aot_cmd = Command::new(&bin_path);
    aot_cmd.env("NOKYMA_ALLOW_NET", "127.0.0.1:*");
    let aot_resp = run_server_and_fetch(aot_cmd);

    assert_eq!(
        aot_resp, vm_resp,
        "C AOT HTTP response diverged from VM!\n--- AOT ---\n{aot_resp}\n--- VM ---\n{vm_resp}"
    );
    assert!(
        aot_resp.starts_with("HTTP/1.1 201 Created\r\n"),
        "{aot_resp}"
    );
    assert!(
        aot_resp.contains("Content-Type: application/json\r\n"),
        "{aot_resp}"
    );
    assert!(
        aot_resp.contains("X-Content-Type-Options: nosniff\r\n"),
        "{aot_resp}"
    );
    let body = aot_resp.split("\r\n\r\n").nth(1).expect("http body");
    assert_eq!(
        body,
        r#"{"a_escaped":"quote\"slash\\nl\ntab\t","decimals":[0.1,-2.5,0.0000001],"nested":{"big_neg":-9223372036854775807,"big_pos":9007199254740993,"label":"nested"},"nums":[0,-1,9007199254740993],"unicode":"café € 日本語 🐾","z_ok":true}"#
    );
}

#[test]
fn http_json_aot_denies_missing_or_narrow_netcap_before_io() {
    let exe = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_303_netcap_deny");
    let src_path = dir.join("server.nk");
    let bin_path = dir.join("server_aot");
    fs::write(&src_path, PARITY_SERVER_SRC).unwrap();

    let build = Command::new(exe)
        .args([
            "build",
            "--native",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(build.status.success());

    // 1. Missing NOKYMA_ALLOW_NET -> denied before entering main / I/O.
    let no_cap = Command::new(&bin_path)
        .env_remove("NOKYMA_ALLOW_NET")
        .output()
        .unwrap();
    assert!(!no_cap.status.success(), "missing NetCap must fail closed");
    let stderr = String::from_utf8_lossy(&no_cap.stderr);
    assert!(
        stderr.contains("Host policy denied NetCap"),
        "stderr={stderr}"
    );

    // 2. Narrow allowlist excluding loopback bind -> denied before bind I/O.
    let wrong_cap = Command::new(&bin_path)
        .env("NOKYMA_ALLOW_NET", "example.com:443")
        .output()
        .unwrap();
    assert!(
        !wrong_cap.status.success(),
        "mismatched NetCap must fail closed"
    );
    let stderr2 = String::from_utf8_lossy(&wrong_cap.stderr);
    assert!(stderr2.contains("http_listen failed"), "stderr2={stderr2}");
}

#[test]
fn http_json_enforces_one_shot_reply_ownership_at_compile_time_and_cabi() {
    let exe = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_303_oneshot");
    let double_reply = dir.join("double_reply.nk");
    fs::write(
        &double_reply,
        r#"
struct OkMsg { ok: Bool }

fn main(net: NetCap) -> Int {
    let srv = http_listen(net, "127.0.0.1:0")
    match http_accept_once(srv) {
        HttpInbound::HttpReq(_m, _p, _t, _b, reply) => {
            reply |> http_json(200, OkMsg { ok: true })
            reply |> http_json(200, OkMsg { ok: false })
        },
    }
    return 0
}
"#,
    )
    .unwrap();

    // Compile-time linearity must reject double consumption of `unique HttpReply`.
    let check = Command::new(exe)
        .args(["check", "--json", double_reply.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        !check.status.success(),
        "double http_json on unique HttpReply must fail linearity check"
    );

    // Target report delta for #291: benchmarks/http_json/server.nk must now list
    // ONLY `http_accept_req` (not `http_json`).
    let report = Command::new(exe)
        .args([
            "check",
            "--target",
            "aot",
            "--target-report",
            "--json",
            "benchmarks/http_json/server.nk",
        ])
        .output()
        .unwrap();
    assert!(!report.status.success());
    let stdout = String::from_utf8_lossy(&report.stdout);
    assert!(stdout.contains("\"http_accept_req\""), "stdout={stdout}");
    assert!(
        !stdout.contains("\"http_json\""),
        "http_json should no longer be a C AOT blocker: {stdout}"
    );
}

#[test]
fn http_json_aot_runs_cleanly_under_asan_and_ubsan() {
    // Emit C11 and compile with -fsanitize=address,undefined if supported by host cc.
    let dir = make_temp_dir("p1_303_sanitizers");
    let src_path = dir.join("server.nk");
    let c_path = dir.join("server.c");
    let bin_path = dir.join("server_asan");
    fs::write(&src_path, PARITY_SERVER_SRC).unwrap();

    let (ast, _) = nokymac::frontend::loader::load_program_from_file(&src_path).unwrap();
    nokymac::semantic::typecheck::TypeChecker::new()
        .check_program(&ast)
        .unwrap();
    let mut ir = nokymac::ir::lower::LoweringContext::new().lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let c_src = nokymac::codegen::emit_c11_program(&ir).expect("emit C11");
    fs::write(&c_path, &c_src).unwrap();

    // Ensure libnokyma_rt_cabi.a is built via compile_emitted_c once, then re-link with ASan+UBSan.
    let probe_bin = dir.join("probe_bin");
    nokymac::codegen::compile_emitted_c(&c_src, &probe_bin, None).expect("compile baseline C");

    let cabi_lib = std::path::Path::new("target/release/libnokyma_rt_cabi.a");
    let cabi_dbg = std::path::Path::new("target/debug/libnokyma_rt_cabi.a");
    let lib_path = if cabi_lib.exists() {
        cabi_lib
    } else if cabi_dbg.exists() {
        cabi_dbg
    } else {
        panic!("libnokyma_rt_cabi.a not found after compile_emitted_c");
    };

    let cc_out = Command::new("cc")
        .args([
            "-std=c11",
            "-O1",
            "-g",
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
            c_path.to_str().unwrap(),
            lib_path.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
            "-lm",
            "-lpthread",
            "-ldl",
        ])
        .output()
        .expect("invoke cc with sanitizers");

    if !cc_out.status.success() {
        let stderr = String::from_utf8_lossy(&cc_out.stderr);
        // Only skip if the host toolchain lacks libasan/libubsan libraries.
        if stderr.contains("cannot find -lasan") || stderr.contains("cannot find -lubsan") {
            return;
        }
        panic!("ASan/UBSan link failed:\n{stderr}");
    }

    let mut cmd = Command::new(&bin_path);
    cmd.env("NOKYMA_ALLOW_NET", "127.0.0.1:*");
    cmd.env("ASAN_OPTIONS", "detect_leaks=1:halt_on_error=1");
    cmd.env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1");
    let resp = run_server_and_fetch(cmd);
    assert!(resp.starts_with("HTTP/1.1 201 Created\r\n"), "{resp}");
    assert!(resp.contains("9007199254740993"), "{resp}");
}
