//! Regression suite for #304: full HTTP request acceptance (`http_accept_req`)
//! and `NetCap` narrowing (`net_narrow`) in C AOT.
//!
//! Verifies VM vs. C AOT parity on `benchmarks/http_json/server.nk` and full
//! `HttpReqFull(method, path, token, accept_lang, body, reply)` fields, repeated
//! requests + graceful `/__stop`, `NetCap` narrowing denial before I/O, malformed
//! / oversized / disconnected clients, ASan+UBSan leak checks, and `#291` target report.

mod common;

use common::make_temp_dir;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::Duration;

fn send_raw_http(addr: &str, raw: &[u8]) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect loopback");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(raw).unwrap();
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    resp
}

fn wait_for_prefix(reader: &mut BufReader<std::process::ChildStdout>, prefix: &str) -> String {
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).unwrap();
        assert!(n > 0, "server exited before printing '{prefix}'");
        if let Some(rest) = line.trim().strip_prefix(prefix) {
            return rest.trim().to_string();
        }
    }
}

#[test]
fn benchmarks_http_json_server_compiles_links_and_matches_vm_on_repeated_requests_and_stop() {
    let exe = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_304_bench_http_json");

    // 1. Target report for benchmarks/http_json/server.nk must now report `supported`!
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
    assert!(
        report.status.success(),
        "benchmarks/http_json/server.nk should have 0 AOT blockers: stdout={} stderr={}",
        String::from_utf8_lossy(&report.stdout),
        String::from_utf8_lossy(&report.stderr)
    );
    let report_json = String::from_utf8_lossy(&report.stdout);
    assert!(
        report_json.contains("\"declared_support\":\"supported\""),
        "report={report_json}"
    );

    // 2. Compile & link the real benchmark file `benchmarks/http_json/server.nk` natively!
    let bench_bin = dir.join("bench_http_json_aot");
    let build_bench = Command::new(exe)
        .args([
            "build",
            "--native",
            "-o",
            bench_bin.to_str().unwrap(),
            "benchmarks/http_json/server.nk",
        ])
        .output()
        .unwrap();
    assert!(
        build_bench.status.success(),
        "building benchmarks/http_json/server.nk failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&build_bench.stdout),
        String::from_utf8_lossy(&build_bench.stderr)
    );
    assert!(bench_bin.exists());

    // 3. Run an ephemeral-port variant of the exact same server logic on both VM and C AOT
    //    (using 127.0.0.1:0 to avoid port collisions in parallel test runs) and compare
    //    3 repeated requests + graceful `/__stop` byte-for-byte.
    let dynamic_src = fs::read_to_string("benchmarks/http_json/server.nk")
        .unwrap()
        .replace(
            "let srv = http_listen(net, \"127.0.0.1:18991\")\n    print(\"READY\")",
            "let srv = http_listen(net, \"127.0.0.1:0\")\n    print(\"LISTEN:\" + http_listener_addr(srv))",
        );
    let src_path = dir.join("server_ephemeral.nk");
    let aot_bin = dir.join("server_ephemeral_aot");
    fs::write(&src_path, &dynamic_src).unwrap();

    let build = Command::new(exe)
        .args([
            "build",
            "--native",
            "-o",
            aot_bin.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(build.status.success());

    let run_sequence = |mut cmd: Command| -> Vec<String> {
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let addr = wait_for_prefix(&mut reader, "LISTEN:");
        let mut resps = Vec::new();
        for path in ["/a", "/b", "/c", "/__stop"] {
            let req =
                format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
            resps.push(send_raw_http(&addr, req.as_bytes()));
        }
        let status = child.wait().unwrap();
        assert!(status.success(), "server exited non-zero: {status:?}");
        resps
    };

    let mut vm_cmd = Command::new(exe);
    vm_cmd.args([
        "run",
        "--allow-net",
        "127.0.0.1:*",
        src_path.to_str().unwrap(),
    ]);
    let vm_resps = run_sequence(vm_cmd);

    let mut aot_cmd = Command::new(&aot_bin);
    aot_cmd.env("NOKYMA_ALLOW_NET", "127.0.0.1:*");
    let aot_resps = run_sequence(aot_cmd);

    assert_eq!(aot_resps, vm_resps);
    assert!(aot_resps[0].ends_with("{\"ok\":true,\"seq\":1}"));
    assert!(aot_resps[1].ends_with("{\"ok\":true,\"seq\":2}"));
    assert!(aot_resps[2].ends_with("{\"ok\":true,\"seq\":3}"));
    assert!(aot_resps[3].ends_with("{\"ok\":true,\"seq\":3}"));
}

#[test]
fn http_accept_req_maps_all_full_request_fields_and_preserves_net_narrow() {
    let exe = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_304_full_fields");

    let echo_src = r#"
struct Echo {
    method: String,
    path: String,
    token: String,
    lang: String,
    body: String
}

fn main(net: NetCap) -> Int {
    let narrowed = net_narrow(net, ["127.0.0.1:0"])
    let srv = http_listen(narrowed, "127.0.0.1:0")
    print("LISTEN:" + http_listener_addr(srv))
    match http_accept_req(srv) {
        HttpInboundReq::HttpReqFull(m, p, t, l, b, reply) => {
            reply |> http_json(200, Echo {
                method: m,
                path: p,
                token: t,
                lang: l,
                body: b
            })
        },
    }
    return 0
}
"#;
    let src_path = dir.join("echo.nk");
    let bin_path = dir.join("echo_aot");
    fs::write(&src_path, echo_src).unwrap();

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
    assert!(
        build.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let req = concat!(
        "POST /v1/pets HTTP/1.1\r\n",
        "Host: 127.0.0.1\r\n",
        "Authorization: Bearer tok-42\r\n",
        "Accept-Language: es-ES,en;q=0.9\r\n",
        "Content-Length: 15\r\n",
        "Connection: close\r\n\r\n",
        "{\"name\":\"Milo\"}"
    );

    let run_one = |mut cmd: Command, req: &str| -> String {
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let addr = wait_for_prefix(&mut reader, "LISTEN:");
        let resp = send_raw_http(&addr, req.as_bytes());
        assert!(child.wait().unwrap().success());
        resp
    };

    let mut vm_cmd = Command::new(exe);
    vm_cmd.args([
        "run",
        "--allow-net",
        "127.0.0.1:*",
        src_path.to_str().unwrap(),
    ]);
    let vm_resp = run_one(vm_cmd, req);

    let mut aot_cmd = Command::new(&bin_path);
    aot_cmd.env("NOKYMA_ALLOW_NET", "127.0.0.1:*");
    let aot_resp = run_one(aot_cmd, req);

    assert_eq!(aot_resp, vm_resp);
    assert!(aot_resp.contains("\"method\":\"POST\""), "{aot_resp}");
    assert!(aot_resp.contains("\"path\":\"/v1/pets\""), "{aot_resp}");
    assert!(aot_resp.contains("\"token\":\"tok-42\""), "{aot_resp}");
    assert!(
        aot_resp.contains("\"lang\":\"es-ES,en;q=0.9\""),
        "{aot_resp}"
    );
    assert!(aot_resp.contains("\\\"name\\\":\\\"Milo\\\""), "{aot_resp}");

    // Embedded NUL and the old separator must survive the native boundary.
    let payload = "A\0B\u{1f}C🐾";
    let request = format!(
        "POST /binary HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let mut vm = Command::new(exe);
    vm.args(["run", "--allow-net", "127.0.0.1:*"])
        .arg(&src_path);
    let mut native = Command::new(&bin_path);
    native.env("NOKYMA_ALLOW_NET", "127.0.0.1:*");
    let expected = run_one(vm, &request);
    assert!(
        expected.contains(r#""body":"A\u0000B\u001fC🐾""#),
        "{expected}"
    );
    assert_eq!(run_one(native, &request), expected);

    // Negative NetCap narrowing test: escalation must fail closed before I/O.
    let escalate_src = r#"
fn main(net: NetCap) -> Int {
    let bad = net_narrow(net, ["0.0.0.0:80"])
    let _srv = http_listen(bad, "0.0.0.0:80")
    return 0
}
"#;
    let esc_path = dir.join("escalate.nk");
    let esc_bin = dir.join("escalate_aot");
    fs::write(&esc_path, escalate_src).unwrap();
    let b2 = Command::new(exe)
        .args([
            "build",
            "--native",
            "-o",
            esc_bin.to_str().unwrap(),
            esc_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(b2.status.success());

    let esc_run = Command::new(&esc_bin)
        .env("NOKYMA_ALLOW_NET", "127.0.0.1:*")
        .output()
        .unwrap();
    assert!(
        !esc_run.status.success(),
        "net_narrow escalation must fail closed"
    );
    let stderr = String::from_utf8_lossy(&esc_run.stderr);
    assert!(stderr.contains("net_narrow denied"), "stderr={stderr}");
}

#[test]
fn http_accept_req_rejects_malformed_oversized_and_disconnected_clients_cleanly() {
    let exe = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_304_edge_clients");
    let src_path = dir.join("once.nk");
    let bin_path = dir.join("once_aot");
    fs::write(
        &src_path,
        r#"
struct OkMsg { ok: Bool }
fn main(net: NetCap) -> Int {
    let srv = http_listen(net, "127.0.0.1:0")
    print("LISTEN:" + http_listener_addr(srv))
    match http_accept_req(srv) {
        HttpInboundReq::HttpReqFull(_m, _p, _t, _l, _b, reply) => {
            reply |> http_json(200, OkMsg { ok: true })
        },
    }
    return 0
}
"#,
    )
    .unwrap();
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

    // 1. Malformed request line -> traps cleanly.
    // 2. Oversized Content-Length -> traps cleanly.
    // 3. Immediate disconnect -> traps cleanly.
    for (label, payload) in [
        ("malformed", b"NOT_HTTP_LINE\r\n\r\n".as_slice()),
        (
            "oversized",
            b"POST /x HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 999999999\r\n\r\n".as_slice(),
        ),
        ("disconnect", b"".as_slice()),
    ] {
        let mut child = Command::new(&bin_path)
            .env("NOKYMA_ALLOW_NET", "127.0.0.1:*")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let addr = wait_for_prefix(&mut reader, "LISTEN:");
        {
            let mut stream = TcpStream::connect(&addr).unwrap();
            if !payload.is_empty() {
                let _ = stream.write_all(payload);
            }
        }
        let status = child.wait().unwrap();
        assert!(
            !status.success(),
            "{label}: server should fail cleanly on invalid client"
        );
    }
}

#[test]
fn http_accept_req_multi_request_loop_runs_cleanly_under_asan_and_ubsan() {
    let dir = make_temp_dir("p1_304_asan");
    let dynamic_src = fs::read_to_string("benchmarks/http_json/server.nk")
        .unwrap()
        .replace(
            "let srv = http_listen(net, \"127.0.0.1:18991\")\n    print(\"READY\")",
            "let srv = http_listen(net, \"127.0.0.1:0\")\n    print(\"LISTEN:\" + http_listener_addr(srv))",
        );
    let src_path = dir.join("server.nk");
    let c_path = dir.join("server.c");
    let bin_path = dir.join("server_asan");
    fs::write(&src_path, &dynamic_src).unwrap();

    let (ast, _) = nokymac::frontend::loader::load_program_from_file(&src_path).unwrap();
    nokymac::semantic::typecheck::TypeChecker::new()
        .check_program(&ast)
        .unwrap();
    let mut ir = nokymac::ir::lower::LoweringContext::new().lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let c_src = nokymac::codegen::emit_c11_program(&ir).expect("emit C11");
    fs::write(&c_path, &c_src).unwrap();

    let probe_bin = dir.join("probe_bin");
    nokymac::codegen::compile_emitted_c(&c_src, &probe_bin, None).expect("baseline compile");

    let lib_path = if std::path::Path::new("target/release/libnokyma_rt_cabi.a").exists() {
        "target/release/libnokyma_rt_cabi.a"
    } else {
        "target/debug/libnokyma_rt_cabi.a"
    };

    let cc_out = Command::new("cc")
        .args([
            "-std=c11",
            "-O1",
            "-g",
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
            c_path.to_str().unwrap(),
            lib_path,
            "-o",
            bin_path.to_str().unwrap(),
            "-lm",
            "-lpthread",
            "-ldl",
        ])
        .output()
        .expect("cc with sanitizers");
    if !cc_out.status.success() {
        let stderr = String::from_utf8_lossy(&cc_out.stderr);
        if stderr.contains("cannot find -lasan") || stderr.contains("cannot find -lubsan") {
            return;
        }
        panic!("ASan/UBSan link failed:\n{stderr}");
    }

    let mut child = Command::new(&bin_path)
        .env("NOKYMA_ALLOW_NET", "127.0.0.1:*")
        .env("ASAN_OPTIONS", "detect_leaks=1:halt_on_error=1")
        .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let addr = wait_for_prefix(&mut reader, "LISTEN:");
    for (idx, path) in ["/1", "/2", "/__stop"].iter().enumerate() {
        let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        let resp = send_raw_http(&addr, req.as_bytes());
        assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"), "req {idx}: {resp}");
    }
    let status = child.wait().unwrap();
    assert!(status.success(), "ASan/UBSan server failed: {status:?}");
}
