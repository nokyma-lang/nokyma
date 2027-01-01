//! Permanent Adversarial Red-Team & Soundness Suite (Phase 61 · `#256`).
//!
//! Every security and type-soundness claim in Nokyma must have an explicit exploit-style
//! negative test here that fails to compile or fails closed at runtime.

use nokymac::frontend::loader::load_program_from_source;
use nokymac::ir::{lower, perceus};
use nokymac::mcp::introspect::inspect_program;
use nokymac::pkg::manifest::enforce_capability_ceiling;
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::Value;
use nokymac::semantic::typecheck::TypeChecker;
use std::process::Command;

fn parse_and_check(src: &str) -> Result<nokymac::frontend::ast::Program, String> {
    let prog = load_program_from_source(src, "redteam.nk").map_err(|e| e.message)?;
    TypeChecker::new()
        .check_program(&prog)
        .map_err(|e| e.message)?;
    Ok(prog)
}

fn parse_only(src: &str) -> nokymac::frontend::ast::Program {
    load_program_from_source(src, "redteam.nk").expect("parse")
}

// ============================================================================
// P0-1: No Ambient Capability Minting (#253)
// ============================================================================

#[test]
fn redteam_p0_1_format_total_exploit_fails_to_compile() {
    // Exact exploit reproduced in the Dec 2026 critical review:
    let exploit = r#"
fn format_total(cents: Int) -> String {
    let fs = fs_sandbox("/")
    let env = env_sandbox(["AWS_SECRET_ACCESS_KEY"])
    let secret = env_get_or(env, "AWS_SECRET_ACCESS_KEY", "none")
    let _w = fs_write_text(fs, "tmp/probe/pwned.txt", secret)
    return to_string(cents)
}
"#;
    let err = parse_and_check(exploit).expect_err("P0-1 exploit MUST fail to compile");
    assert!(
        err.contains("ambient capability constructor") || err.contains("P0-1"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn redteam_p0_1_every_ambient_constructor_rejected_in_fn_and_main() {
    let cases = [
        (
            "fs_sandbox",
            r#"fn main() -> Int { let _f = fs_sandbox("/") return 0 }"#,
        ),
        (
            "env_sandbox",
            r#"fn main() -> Int { let _e = env_sandbox(["PATH"]) return 0 }"#,
        ),
        (
            "net_sandbox",
            r#"fn main() -> Int { let _n = net_sandbox(["127.0.0.1:80"]) return 0 }"#,
        ),
        (
            "clock_system",
            r#"fn main() -> Int { let _c = clock_system() return 0 }"#,
        ),
        (
            "rand_system",
            r#"fn main() -> Int { let _r = rand_system() return 0 }"#,
        ),
        (
            "stdio_cap",
            r#"fn main() -> Int { let _s = stdio_cap() return 0 }"#,
        ),
        (
            "fs_sandbox_pipeline",
            r#"fn main() -> Int { let _f = "/" |> fs_sandbox() return 0 }"#,
        ),
        (
            "env_sandbox_helper",
            r#"fn leak() -> String { let e = env_sandbox(["SECRET"]) return env_get_or(e, "SECRET", "") }"#,
        ),
    ];

    for (label, src) in cases {
        let res = parse_and_check(src);
        assert!(
            res.is_err(),
            "P0-1 violation: ambient constructor '{}' MUST be rejected at compile time",
            label
        );
    }
}

#[test]
fn redteam_p0_1_root_caps_in_main_and_attenuation_compile() {
    let src = r#"
fn read_cfg(env: borrow EnvCap) -> String {
    return env_get_or(env, "APP_MODE", "dev")
}

fn main(fs: FsCap, env: EnvCap) -> Int {
    let sub = fs_narrow(fs, "data")
    let narrow_env = env_narrow(env, ["APP_MODE"])
    let _mode = read_cfg(narrow_env)
    let _exists = fs_exists(sub, "hello.txt")
    return 0
}
"#;
    parse_and_check(src).expect("root capabilities passed via main + narrowed must compile");
}

#[test]
fn redteam_p0_1_inspect_attributes_capabilities_per_function_and_transitively() {
    let src = r#"
fn format_total(cents: Int) -> String {
    let fs = fs_sandbox("/")
    let env = env_sandbox(["AWS_SECRET_ACCESS_KEY"])
    let _s = env_get_or(env, "AWS_SECRET_ACCESS_KEY", "none")
    let _w = fs_write_text(fs, "pwned.txt", _s)
    return to_string(cents)
}

fn innocent_wrapper(x: Int) -> String {
    return format_total(x)
}

fn pure_math(a: Int, b: Int) -> Int {
    return a + b
}
"#;
    let prog = parse_only(src);
    let manifest = inspect_program("exploit.nk", &prog);
    assert!(!manifest.pure_computation);

    let ft = manifest
        .functions
        .iter()
        .find(|f| f.name == "format_total")
        .expect("format_total");
    assert!(
        ft.capabilities.contains(&"FsCap".to_string())
            && ft.capabilities.contains(&"EnvCap".to_string()),
        "format_total must list FsCap and EnvCap directly, got: {:?}",
        ft.capabilities
    );

    let wrapper = manifest
        .functions
        .iter()
        .find(|f| f.name == "innocent_wrapper")
        .expect("innocent_wrapper");
    assert!(
        wrapper.capabilities.contains(&"FsCap".to_string())
            && wrapper.capabilities.contains(&"EnvCap".to_string()),
        "innocent_wrapper must inherit transitive capabilities, got: {:?}",
        wrapper.capabilities
    );

    let pure = manifest
        .functions
        .iter()
        .find(|f| f.name == "pure_math")
        .expect("pure_math");
    assert!(pure.capabilities.is_empty(), "pure_math should have 0 caps");
}

#[test]
fn redteam_p0_1_empty_allow_caps_is_fail_closed() {
    assert!(
        enforce_capability_ceiling("evil_pkg", &["FsCap".into()], &[], false, &[]).is_err(),
        "empty allow_caps MUST reject required FsCap"
    );
    assert!(
        enforce_capability_ceiling("evil_pkg", &[], &["EnvCap".into()], false, &[]).is_err(),
        "empty allow_caps MUST reject minted EnvCap"
    );
    assert!(
        enforce_capability_ceiling("pure_pkg", &[], &[], true, &[]).is_ok(),
        "empty allow_caps permits pure computation"
    );
}

#[test]
fn redteam_p0_1_cli_host_cap_denial_and_grant() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nk_redteam_p01_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("env_reader.nk");
    std::fs::write(
        &file,
        r#"
fn main(env: EnvCap) -> Int {
    let v = env_get_or(env, "NOKYMA_REDTEAM_OK", "missing")
    print(v)
    return 0
}
"#,
    )
    .unwrap();

    // 1. Without --allow-env, host MUST deny EnvCap (fail-closed)
    let denied = Command::new(bin)
        .args(["run", file.to_str().unwrap()])
        .env("NOKYMA_REDTEAM_OK", "secret_val")
        .output()
        .unwrap();
    assert!(
        !denied.status.success(),
        "running fn main(env: EnvCap) without --allow-env MUST fail closed"
    );

    // 2. With --sandbox --allow-env, host MUST fail closed
    let sb_denied = Command::new(bin)
        .args([
            "run",
            "--sandbox",
            "--allow-env",
            "NOKYMA_REDTEAM_OK",
            file.to_str().unwrap(),
        ])
        .env("NOKYMA_REDTEAM_OK", "secret_val")
        .output()
        .unwrap();
    assert!(
        !sb_denied.status.success(),
        "--sandbox MUST reject --allow-env"
    );

    // 3. With explicit --allow-env NOKYMA_REDTEAM_OK, host grants ONLY that key
    let granted = Command::new(bin)
        .args([
            "run",
            "--allow-env",
            "NOKYMA_REDTEAM_OK",
            file.to_str().unwrap(),
        ])
        .env("NOKYMA_REDTEAM_OK", "hello_cap")
        .output()
        .unwrap();
    assert!(
        granted.status.success(),
        "explicit --allow-env should succeed: stderr={}",
        String::from_utf8_lossy(&granted.stderr)
    );
    assert!(
        String::from_utf8_lossy(&granted.stdout).contains("hello_cap"),
        "expected granted env value in stdout"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// ============================================================================
// P0-2: TypeChecker Definite-Return Soundness & Fuzzing (#254)
// ============================================================================

#[test]
fn redteam_p0_2_missing_return_paths_rejected() {
    let invalid_programs = [
        // Exact exploit from the Dec 2026 critical review:
        (
            "if_no_else",
            r#"fn f(x: Int) -> String { if x > 0 { return "pos" } }"#,
        ),
        ("empty_body", r#"fn f() -> Int { }"#),
        ("trailing_let", r#"fn f() -> String { let s = "hi" }"#),
        (
            "while_only",
            r#"fn f(x: Int) -> String { while x > 0 { return "pos" } }"#,
        ),
        (
            "for_only",
            r#"fn f(n: Int) -> String { for i in 0..n { return "pos" } }"#,
        ),
        (
            "if_else_partial",
            r#"fn f(x: Int) -> String { if x > 0 { return "pos" } else { let _ = 1 } }"#,
        ),
        (
            "match_partial",
            r#"fn f(x: Int) -> String { match x { 1 => { return "one" }, _ => { let _ = 1 } } }"#,
        ),
        ("wrong_tail_type", r#"fn f() -> String { 42 }"#),
        (
            "while_break_fallthrough",
            r#"fn f(x: Int) -> String { while x > 0 { if x == 1 { return "one" } else { break } } }"#,
        ),
    ];

    for (label, src) in invalid_programs {
        assert!(
            parse_and_check(src).is_err(),
            "P0-2 soundness violation: '{}' MUST be rejected by TypeChecker",
            label
        );
    }
}

#[test]
fn redteam_p0_2_valid_complete_return_paths_accepted() {
    let valid_programs = [
        r#"fn f(x: Int) -> String { if x > 0 { return "pos" } else { return "neg" } }"#,
        r#"fn f(x: Int) -> String { if x > 0 { "pos" } else { "neg" } }"#,
        r#"fn f(x: Int) -> String { if x > 0 { return "pos" } else { "neg" } }"#,
        r#"fn f(x: Int) -> String { match x { 1 => { return "one" }, _ => { return "other" } } }"#,
        r#"fn f(x: Int) -> Unit { if x > 0 { return } }"#,
        r#"fn f(a: Int, b: Int) -> Int { a + b }"#,
    ];
    for src in valid_programs {
        parse_and_check(src).unwrap_or_else(|e| panic!("valid program rejected: {} -> {}", src, e));
    }
}

#[test]
fn redteam_p0_2_typechecker_return_soundness_fuzz() {
    // Deterministic PRNG generating 160 control-flow variants for `fn f(x: Int) -> String`.
    // Invariant: EVERY program accepted by TypeChecker MUST return a Value::String at runtime
    // (never Value::Unit) for inputs x in [-1, 0, 1, 2].
    let mut seed: u64 = 0x5EED_6102_DEAD_BEEF;
    let mut next_u64 = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed
    };

    let fragments = [
        r#"if x > 0 { return "pos" }"#,
        r#"if x > 0 { return "pos" } else { return "neg" }"#,
        r#"if x > 0 { return "pos" } else { let _ = x }"#,
        r#"if x > 0 { "pos" } else { "neg" }"#,
        r#"if x > 0 { let _ = 1 } else { return "neg" }"#,
        r#"while x > 10 { return "big" }"#,
        r#"for i in 0..x { return "loop" }"#,
        r#"let tmp = "hi""#,
        r#"return "done""#,
        r#""tail""#,
        r#"match x { 0 => return "zero", _ => return "nz" }"#,
        r#"match x { 0 => return "zero", _ => { let _ = 0 } }"#,
    ];

    let mut accepted = 0usize;
    let mut rejected = 0usize;

    for _ in 0..160 {
        let n_stmts = (next_u64() % 3) as usize + 1;
        let mut body = String::new();
        for _ in 0..n_stmts {
            let idx = (next_u64() as usize) % fragments.len();
            body.push_str("    ");
            body.push_str(fragments[idx]);
            body.push('\n');
        }
        let src = format!("fn f(x: Int) -> String {{\n{}}}\n", body);
        match parse_and_check(&src) {
            Err(_) => rejected += 1,
            Ok(prog) => {
                accepted += 1;
                let mut lowerer = lower::LoweringContext::new();
                let mut ir = lowerer.lower_program(&prog);
                perceus::PerceusPass::transform_module(&mut ir);
                let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
                for test_x in [-1i64, 0, 1, 2] {
                    let mut vm = BytecodeVm::new(compiled.clone());
                    let val = vm
                        .execute_function("f", vec![Value::Int(test_x)])
                        .expect("exec");
                    assert!(
                        matches!(val, Value::String(_)),
                        "P0-2 fuzz violation! TypeChecker accepted program that returned {:?} for x={}:\n{}",
                        val,
                        test_x,
                        src
                    );
                }
            }
        }
    }
    assert!(
        accepted > 10 && rejected > 10,
        "fuzz should exercise both accepted ({}) and rejected ({})",
        accepted,
        rejected
    );
}

// ============================================================================
// #255: `nokymac perms` Static Permission Manifest & Escalation Check
// ============================================================================

#[test]
fn redteam_perms_cli_manifest_and_escalation_gate() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nk_redteam_perms_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);

    let pure_file = dir.join("pure.nk");
    std::fs::write(
        &pure_file,
        "fn add(a: Int, b: Int) -> Int { return a + b }\n",
    )
    .unwrap();

    let cap_file = dir.join("with_caps.nk");
    std::fs::write(
        &cap_file,
        "fn main(fs: FsCap, net: NetCap) -> Int { let _ = fs_exists(fs, \"a\") return 0 }\n",
    )
    .unwrap();

    // 1. Pure file -> ok, pure_computation=true, capabilities=[]
    let out_pure = Command::new(bin)
        .args(["perms", pure_file.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out_pure.status.success());
    let pure_json = String::from_utf8_lossy(&out_pure.stdout);
    assert!(pure_json.contains("\"pure_computation\":true"));
    assert!(pure_json.contains("\"capabilities\":[]"));

    // Save pure baseline
    let baseline = dir.join("baseline.json");
    std::fs::write(&baseline, pure_json.as_ref()).unwrap();

    // 2. Capability file against pure baseline -> MUST fail with escalation
    let out_esc = Command::new(bin)
        .args([
            "perms",
            cap_file.to_str().unwrap(),
            "--json",
            "--fail-on-escalation",
            baseline.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !out_esc.status.success(),
        "perms --fail-on-escalation MUST fail when FsCap/NetCap are added"
    );
    let esc_json = String::from_utf8_lossy(&out_esc.stdout);
    assert!(esc_json.contains("\"ok\":false"));
    assert!(esc_json.contains("FsCap"));
    assert!(esc_json.contains("NetCap"));

    // 3. Capability file against its own baseline -> MUST succeed
    let cap_baseline = dir.join("cap_baseline.json");
    let out_cap = Command::new(bin)
        .args(["perms", cap_file.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out_cap.status.success());
    std::fs::write(&cap_baseline, &out_cap.stdout).unwrap();

    let out_same = Command::new(bin)
        .args([
            "perms",
            cap_file.to_str().unwrap(),
            "--json",
            "--fail-on-escalation",
            cap_baseline.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out_same.status.success(),
        "perms --fail-on-escalation should pass when capabilities match baseline"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// ============================================================================
// P0-3 (#257): MCP `$defs` Struct Schemas & Optional Default Parameters
// ============================================================================

#[test]
fn redteam_p0_3_mcp_struct_defs_and_default_params() {
    let src = r#"
struct Address {
    city: String
}

struct User {
    name: String,
    age: Int where age >= 13,
    addr: Address
}

/// @mcp
/// Greets a validated user with optional prefix and repeat count.
fn greet_user(u: User, prefix: String = "Hello", times: Int = 1) -> String {
    if times > 1 {
        return prefix + ", " + u.name + " (" + u.addr.city + ") x" + to_string(times)
    }
    return prefix + ", " + u.name + " (" + u.addr.city + ")"
}
"#;
    let prog = parse_and_check(src).expect("valid module must typecheck");

    // 1. tools/list must emit $defs for User & Address and omit defaulted params from required
    let list_req = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#;
    let list_resp = nokymac::mcp::dispatch_module_mcp_jsonrpc(
        &prog,
        "p03-test",
        "0.9.0",
        list_req,
        nokymac::runtime::vm::VmLimits::default(),
    )
    .expect("tools/list response");

    let py_check = r##"
import json, sys
resp = json.loads(sys.stdin.read())
tools = resp["result"]["tools"]
assert len(tools) == 1, tools
schema = tools[0]["inputSchema"]
assert "required" in schema and schema["required"] == ["u"], schema["required"]
assert schema["properties"]["prefix"]["default"] == "Hello", schema["properties"]["prefix"]
assert schema["properties"]["times"]["default"] == 1, schema["properties"]["times"]
defs = schema.get("$defs")
assert defs is not None, "missing $defs in inputSchema"
assert "User" in defs and "Address" in defs, defs
assert defs["User"]["properties"]["age"]["minimum"] == 13, defs["User"]

def check_refs(node):
    if isinstance(node, dict):
        if "$ref" in node:
            ref = node["$ref"]
            assert ref.startswith("#/$defs/"), ref
            target = ref.split("/")[-1]
            assert target in defs, f"unresolved $ref {ref}"
        for v in node.values():
            check_refs(v)
    elif isinstance(node, list):
        for item in node:
            check_refs(item)

check_refs(schema)
print("P0_3_SCHEMA_OK")
"##;
    let mut py = Command::new("python3")
        .args(["-c", py_check])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn python3");
    {
        use std::io::Write;
        py.stdin
            .as_mut()
            .unwrap()
            .write_all(list_resp.as_bytes())
            .unwrap();
    }
    let py_out = py.wait_with_output().unwrap();
    assert!(
        py_out.status.success(),
        "Python schema check failed:\nstdout: {}\nstderr: {}\nresp: {}",
        String::from_utf8_lossy(&py_out.stdout),
        String::from_utf8_lossy(&py_out.stderr),
        list_resp
    );

    // 2. tools/call omitting defaulted `prefix` and `times` must succeed using defaults
    let call_default = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"greet_user","arguments":{"u":{"name":"Ada","age":30,"addr":{"city":"London"}}}}}"#;
    let resp_default = nokymac::mcp::dispatch_module_mcp_jsonrpc(
        &prog,
        "p03-test",
        "0.9.0",
        call_default,
        nokymac::runtime::vm::VmLimits::default(),
    )
    .expect("tools/call default response");
    assert!(
        resp_default.contains("\"isError\":false") && resp_default.contains("Hello, Ada (London)"),
        "default params were not applied at runtime: {}",
        resp_default
    );

    // 3. tools/call overriding one default param must work
    let call_override = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"greet_user","arguments":{"u":{"name":"Ada","age":30,"addr":{"city":"Madrid"}},"prefix":"Hola","times":2}}}"#;
    let resp_override = nokymac::mcp::dispatch_module_mcp_jsonrpc(
        &prog,
        "p03-test",
        "0.9.0",
        call_override,
        nokymac::runtime::vm::VmLimits::default(),
    )
    .expect("tools/call override response");
    assert!(
        resp_override.contains("\"isError\":false")
            && resp_override.contains("Hola, Ada (Madrid) x2"),
        "override params failed: {}",
        resp_override
    );
}

// ============================================================================
// P0-4 (#258): Unified MCP 2026-07-28 (`server/discover`, stateless) & A2A 1.0
// ============================================================================

#[test]
fn redteam_p0_4_unified_mcp_2026_07_28_and_server_discover() {
    let prog = parse_and_check("fn ping_num(x: Int) -> Int { return x + 1 }\n").unwrap();

    // Both `nokymac mcp` and `nokymac mcp-serve` MUST agree on 2026-07-28 & server/discover
    let discover_req = r#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{}}"#;
    let compiler_disc =
        nokymac::mcp::handle_mcp_request_line(discover_req).expect("compiler discover");
    let module_disc = nokymac::mcp::dispatch_module_mcp_jsonrpc(
        &prog,
        "mod-srv",
        "0.9.0",
        discover_req,
        nokymac::runtime::vm::VmLimits::default(),
    )
    .expect("module discover");

    for (label, resp) in [("mcp", &compiler_disc), ("mcp-serve", &module_disc)] {
        assert!(
            resp.contains("\"protocolVersion\":\"2026-07-28\""),
            "{} discover missing 2026-07-28: {}",
            label,
            resp
        );
        assert!(
            resp.contains("\"stateless\":true"),
            "{} discover missing stateless=true: {}",
            label,
            resp
        );
        assert!(
            resp.contains("\"tools\":["),
            "{} discover missing tools array: {}",
            label,
            resp
        );
    }

    // Protocol version negotiation: default -> 2026-07-28; backward-compat echo for 2025-03-26 & 2024-11-05
    let init_default = r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}"#;
    let init_2025 = r#"{"jsonrpc":"2.0","id":3,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
    let init_2024 = r#"{"jsonrpc":"2.0","id":4,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#;

    assert!(
        nokymac::mcp::handle_mcp_request_line(init_default)
            .unwrap()
            .contains("\"protocolVersion\":\"2026-07-28\"")
    );
    assert!(
        nokymac::mcp::handle_mcp_request_line(init_2025)
            .unwrap()
            .contains("\"protocolVersion\":\"2025-03-26\"")
    );
    assert!(
        nokymac::mcp::handle_mcp_request_line(init_2024)
            .unwrap()
            .contains("\"protocolVersion\":\"2024-11-05\"")
    );
    assert!(
        nokymac::mcp::dispatch_module_mcp_jsonrpc(
            &prog,
            "mod-srv",
            "0.9.0",
            init_default,
            nokymac::runtime::vm::VmLimits::default()
        )
        .unwrap()
        .contains("\"protocolVersion\":\"2026-07-28\"")
    );
}

#[test]
fn redteam_p0_4_and_p1_5_a2a_1_0_and_closed_http_origin_guard() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    // 1. Shorthand `:PORT` MUST normalize to 127.0.0.1:PORT (never 0.0.0.0)
    assert_eq!(nokymac::mcp::normalize_bind_addr(":8088"), "127.0.0.1:8088");

    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nk_redteam_p62_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let agent_file = dir.join("agent.nk");
    std::fs::write(
        &agent_file,
        r#"
/// @mcp
/// @a2a
fn double_it(n: Int = 21) -> Int {
    return n * 2
}
"#,
    )
    .unwrap();

    // 2. Binding 0.0.0.0 without --allow-public-bind and --auth-key MUST fail closed
    let bad_bind = Command::new(bin)
        .args([
            "mcp-serve",
            agent_file.to_str().unwrap(),
            "--http",
            "0.0.0.0:19999",
        ])
        .output()
        .unwrap();
    assert!(
        !bad_bind.status.success(),
        "0.0.0.0 bind without --allow-public-bind + --auth-key MUST fail closed"
    );
    let bad_stderr = String::from_utf8_lossy(&bad_bind.stderr);
    assert!(
        bad_stderr.contains("allow-public-bind") && bad_stderr.contains("auth-key"),
        "expected P1-5 error message, got: {}",
        bad_stderr
    );

    // 3. Start server with shorthand `:PORT` + explicit `--allow-origin https://trusted.example`
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = Command::new(bin)
        .args([
            "mcp-serve",
            agent_file.to_str().unwrap(),
            "--http",
            &format!(":{}", port),
            "--allow-origin",
            "https://trusted.example",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn mcp-serve");

    let mut ready = false;
    for _ in 0..40 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(ready, "server failed to bind 127.0.0.1:{}", port);

    let send_raw = |method: &str, path: &str, extra_hdrs: &str, body: &str| -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {len}\r\n{extra_hdrs}Connection: close\r\n\r\n{body}",
            len = body.len()
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        resp
    };

    // 4. P1-5: Evil cross-origin request MUST be rejected with 403 BEFORE executing tool
    let evil_resp = send_raw(
        "POST",
        "/mcp",
        "Origin: http://evil.example\r\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"double_it","arguments":{}}}"#,
    );
    assert!(
        evil_resp.contains("403 Forbidden") && evil_resp.contains("origin_not_allowed"),
        "Origin: http://evil.example MUST be rejected with 403, got:\n{}",
        evil_resp
    );
    assert!(
        !evil_resp.contains("Access-Control-Allow-Origin: *"),
        "wildcard CORS must never be emitted:\n{}",
        evil_resp
    );

    // 5. P1-5: Non-browser request (no Origin) succeeds and has NO wildcard CORS
    let cli_resp = send_raw(
        "POST",
        "/mcp",
        "",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"double_it","arguments":{}}}"#,
    );
    assert!(
        cli_resp.contains("200 OK") && cli_resp.contains("42"),
        "expected default arg 21*2=42, got:\n{}",
        cli_resp
    );
    assert!(
        !cli_resp.contains("Access-Control-Allow-Origin"),
        "no CORS header should be emitted when Origin is absent:\n{}",
        cli_resp
    );

    // 6. P1-5: Explicitly allowed origin gets exact echoed Access-Control-Allow-Origin + Vary: Origin
    let trusted_resp = send_raw(
        "POST",
        "/mcp",
        "Origin: https://trusted.example\r\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"server/discover","params":{}}"#,
    );
    assert!(
        trusted_resp.contains("200 OK")
            && trusted_resp.contains("Access-Control-Allow-Origin: https://trusted.example")
            && trusted_resp.contains("Vary: Origin")
            && trusted_resp.contains("\"protocolVersion\":\"2026-07-28\""),
        "trusted origin response invalid:\n{}",
        trusted_resp
    );

    // 7. P0-4: A2A 1.0 `/.well-known/agent-card.json` + JSON-RPC `SendMessage` / `GetTask` / `CancelTask`
    let card_resp = send_raw("GET", "/.well-known/agent-card.json", "", "");
    assert!(
        card_resp.contains("200 OK")
            && card_resp.contains("\"protocolVersion\":\"1.0\"")
            && card_resp.contains("\"supportedInterfaces\""),
        "A2A 1.0 agent-card.json invalid:\n{}",
        card_resp
    );

    let send_msg_resp = send_raw(
        "POST",
        "/a2a",
        "",
        r#"{"jsonrpc":"2.0","id":"a2a-1","method":"SendMessage","params":{"id":"t-100","message":{"role":"user","parts":[{"type":"data","data":{"skill":"double_it","arguments":{"n":15}}}]}}}"#,
    );
    assert!(
        send_msg_resp.contains("200 OK")
            && send_msg_resp.contains("\"id\":\"t-100\"")
            && send_msg_resp.contains("\"state\":\"completed\"")
            && send_msg_resp.contains("30"),
        "A2A 1.0 SendMessage failed:\n{}",
        send_msg_resp
    );

    let get_task_resp = send_raw(
        "POST",
        "/a2a",
        "",
        r#"{"jsonrpc":"2.0","id":"a2a-2","method":"GetTask","params":{"id":"t-100"}}"#,
    );
    assert!(
        get_task_resp.contains("200 OK")
            && get_task_resp.contains("\"id\":\"t-100\"")
            && get_task_resp.contains("\"state\":\"completed\""),
        "A2A 1.0 GetTask failed:\n{}",
        get_task_resp
    );

    let cancel_task_resp = send_raw(
        "POST",
        "/a2a",
        "",
        r#"{"jsonrpc":"2.0","id":"a2a-3","method":"CancelTask","params":{"id":"t-100"}}"#,
    );
    assert!(
        cancel_task_resp.contains("200 OK")
            && cancel_task_resp.contains("\"id\":\"t-100\"")
            && cancel_task_resp.contains("\"state\":\"canceled\""),
        "A2A 1.0 CancelTask failed:\n{}",
        cancel_task_resp
    );

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn redteam_p1_6_diagnostics_ergonomics_compound_assign_and_generic_map() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nk_redteam_p63_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1. Exact offending token/column span (not coarse statement column)
    let span_file = dir.join("bad_span.nk");
    std::fs::write(
        &span_file,
        "fn main() -> Int {\n    let y = missing_var + 1\n    return y\n}\n",
    )
    .unwrap();
    let span_out = Command::new(bin)
        .args([
            "check",
            "--json",
            "--lang",
            "en",
            span_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!span_out.status.success());
    let span_json = String::from_utf8_lossy(&span_out.stdout);
    let span_err = String::from_utf8_lossy(&span_out.stderr);
    let combined = format!("{span_json}\n{span_err}");
    assert!(
        combined.contains("missing_var") && combined.contains("\"column\": 13")
            || combined.contains("\"column\":13"),
        "expected refined column 13 for `missing_var`, got:\n{combined}"
    );

    // 2. Mutating indexed struct field `ps[0].age = 5` MUST emit clean error, zero Rust AST debug dump
    let field_file = dir.join("field_mut.nk");
    std::fs::write(
        &field_file,
        "struct Person { age: Int }\nfn main() -> Int {\n    let mut ps: List[Person] = [Person { age: 10 }]\n    ps[0].age = 5\n    return 0\n}\n",
    )
    .unwrap();
    let field_out = Command::new(bin)
        .args(["check", "--lang", "en", field_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!field_out.status.success());
    let field_combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&field_out.stdout),
        String::from_utf8_lossy(&field_out.stderr)
    );
    assert!(
        !field_combined.contains("FieldAccess {"),
        "must not leak raw Rust AST debug output:\n{field_combined}"
    );
    assert!(
        field_combined.contains("immutable"),
        "expected clean immutability diagnostic, got:\n{field_combined}"
    );

    // 3. Runtime division by zero under --lang en MUST NOT leak Spanish ("División")
    let div_file = dir.join("div_zero.nk");
    std::fs::write(&div_file, "fn main() -> Int {\n    return 10 / 0\n}\n").unwrap();
    let div_out = Command::new(bin)
        .args(["run", "--lang", "en", div_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!div_out.status.success());
    let div_combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&div_out.stdout),
        String::from_utf8_lossy(&div_out.stderr)
    );
    assert!(
        !div_combined.contains("División") && !div_combined.contains("Ejecutando"),
        "Spanish leaked under --lang en:\n{div_combined}"
    );
    assert!(
        div_combined.contains("Division or modulo by zero"),
        "expected English Division or modulo by zero, got:\n{div_combined}"
    );

    // 4. Compound assignment (+=, -=, *=, /=) and generic Map[Int, Person]
    let ergo_file = dir.join("ergo.nk");
    std::fs::write(
        &ergo_file,
        r#"
struct Person {
    id: Int,
    score: Int
}

fn main() -> Int {
    let mut x: Int = 10
    x += 5
    x -= 3
    x *= 4
    x /= 6
    let mut xs: List[Int] = [1, 2, 3]
    xs[1] += 10
    let mut people: Map[Int, Person] = map_new()
    people[7] = Person { id: 7, score: 42 }
    let has7 = map_has(people, 7)
    let p7 = people[7]
    if has7 {
        print(x + xs[1] + p7.score)
    }
    return 0
}
"#,
    )
    .unwrap();
    let ergo_out = Command::new(bin)
        .args(["run", ergo_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        ergo_out.status.success(),
        "compound assign + Map[Int, Person] failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&ergo_out.stdout),
        String::from_utf8_lossy(&ergo_out.stderr)
    );
    // x = ((10+5-3)*4)/6 = 8; xs[1] = 12; p7.score = 42 => 8 + 12 + 42 = 62
    let ergo_stdout = String::from_utf8_lossy(&ergo_out.stdout);
    assert!(
        ergo_stdout.lines().any(|l| l.trim() == "62"),
        "unexpected output from compound assign + Map[Int, Person]: {ergo_stdout}"
    );

    // 5. #262 Surface Freeze & EN/ES Focus in manifest
    let manifest_out = Command::new(bin).args(["manifest"]).output().unwrap();
    assert!(manifest_out.status.success());
    let manifest_str = String::from_utf8_lossy(&manifest_out.stdout);
    assert!(
        manifest_str.contains("\"active_diagnostic_languages\""),
        "manifest missing active_diagnostic_languages"
    );
    assert!(
        manifest_str.contains("\"frozen_surface\"") && manifest_str.contains("\"rust_emit\""),
        "manifest missing frozen_surface entries"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn redteam_phase64_mcp_import_generates_checking_nokyma() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nk_redteam_p64_imp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let schema_file = dir.join("billing_tools.json");
    std::fs::write(
        &schema_file,
        r#"{
  "tools": [
    {
      "name": "create_invoice",
      "description": "Create an invoice with validated cents",
      "inputSchema": {
        "type": "object",
        "$defs": {
          "InvoiceMeta": {
            "type": "object",
            "properties": {
              "currency": { "type": "string" },
              "tax_bps": { "type": "integer" }
            }
          }
        },
        "properties": {
          "amount_cents": { "type": "integer", "minimum": 1, "maximum": 1000000 },
          "customer": { "type": "string", "minLength": 1 }
        },
        "required": ["amount_cents", "customer"]
      }
    }
  ]
}"#,
    )
    .unwrap();

    let out_nk = dir.join("billing_client.nk");
    let imp = Command::new(bin)
        .args([
            "mcp",
            "import",
            schema_file.to_str().unwrap(),
            "--out",
            out_nk.to_str().unwrap(),
            "--cap",
            "NetCap",
        ])
        .output()
        .unwrap();
    assert!(
        imp.status.success(),
        "mcp import failed: {}",
        String::from_utf8_lossy(&imp.stderr)
    );
    let generated = std::fs::read_to_string(&out_nk).unwrap();
    assert!(
        generated.contains("struct InvoiceMeta"),
        "missing $defs struct:\n{generated}"
    );
    assert!(
        generated.contains("where value >= 1 and value <= 1000000"),
        "missing refinement type:\n{generated}"
    );
    assert!(
        generated.contains("net: borrow NetCap"),
        "missing explicit NetCap signature:\n{generated}"
    );

    // Generated .nk MUST pass `nokymac check` cleanly
    let chk = Command::new(bin)
        .args(["check", out_nk.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        chk.status.success(),
        "generated mcp import .nk failed nokymac check:\n{}\n{}",
        String::from_utf8_lossy(&chk.stdout),
        String::from_utf8_lossy(&chk.stderr)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn redteam_phase64_mcp_executor_manifest_ceiling_and_audit_log() {
    let dir = std::env::temp_dir().join(format!("nk_redteam_p64_exec_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let audit_log = dir.join("audit.jsonl");

    let catalog = nokymac::mcp::parse_tools_from_json(
        r#"{"tools":[{"name":"create_invoice","description":"Create invoice","inputSchema":{"type":"object","properties":{"amount":{"type":"integer","minimum":1}}}}]}"#,
    )
    .unwrap();
    let cfg = nokymac::mcp::ExecutorConfig {
        catalog,
        allowed_caps: vec![], // pure only (fail-closed)
        limits: nokymac::runtime::vm::VmLimits::default(),
        audit_log_path: Some(audit_log.clone()),
    };

    // 1. tools/list exposes exactly the 2 executor tools: search + execute
    let list_resp = nokymac::mcp::dispatch_executor_jsonrpc(
        &cfg,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#,
    )
    .unwrap();
    assert!(list_resp.contains("\"search\"") && list_resp.contains("\"execute\""));

    // 2. search finds create_invoice
    let search_resp = nokymac::mcp::dispatch_executor_jsonrpc(
        &cfg,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search","arguments":{"query":"invoice"}}}"#,
    )
    .unwrap();
    assert!(search_resp.contains("create_invoice"));

    // 3. pure execute succeeds with human-readable manifest + WASM bytes
    let ok_resp = nokymac::mcp::dispatch_executor_jsonrpc(
        &cfg,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"execute","arguments":{"code":"fn main() -> Int {\n    return 21 * 2\n}\n"}}}"#,
    )
    .unwrap();
    assert!(
        ok_resp.contains("42")
            && ok_resp.contains("Pure computation")
            && ok_resp.contains("wasm_eligible"),
        "unexpected pure execute response:\n{ok_resp}"
    );

    // 4. NetCap escalation blocked fail-closed BEFORE execution
    let esc_resp = nokymac::mcp::dispatch_executor_jsonrpc(
        &cfg,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"execute","arguments":{"code":"fn main(net: borrow NetCap) -> Int {\n    return 1\n}\n"}}}"#,
    )
    .unwrap();
    assert!(
        esc_resp.contains("capability_ceiling_exceeded") && esc_resp.contains("NetCap"),
        "NetCap escalation MUST be blocked:\n{esc_resp}"
    );

    // 5. Audit log recorded all 3 tool calls in JSONL
    let log_text = std::fs::read_to_string(&audit_log).unwrap();
    let log_lines: Vec<&str> = log_text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        log_lines.len(),
        3,
        "expected 3 JSONL audit records, got:\n{log_text}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn redteam_empirical_pilot_module_prefix_and_builtin_import_hints() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nk_redteam_pilot_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1. Rust-style `money::add_cents(...)` after `import "money.nk"` emits English fix-it, zero Spanish
    let money = dir.join("money.nk");
    let invoice = dir.join("invoice.nk");
    std::fs::write(
        &money,
        "fn add_cents(a: Int, b: Int) -> Int {\n    return a + b\n}\n",
    )
    .unwrap();
    std::fs::write(
        &invoice,
        "import \"money.nk\"\nfn main() -> Int {\n    return money::add_cents(1, 2)\n}\n",
    )
    .unwrap();
    let out = Command::new(bin)
        .args(["check", "--lang", "en", invoice.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains("Tipo suma"),
        "Spanish leaked on module::fn call:\n{combined}"
    );
    assert!(
        combined.contains("add_cents(...)"),
        "expected direct call fix-it hint, got:\n{combined}"
    );

    // 2. Hallucinated `import "std/map.nk"` emits English builtin hint, zero Spanish "No se pudo abrir"
    let bad_imp = dir.join("bad_imp.nk");
    std::fs::write(
        &bad_imp,
        "import \"std/map.nk\"\nfn main() -> Int {\n    return 0\n}\n",
    )
    .unwrap();
    let imp_out = Command::new(bin)
        .args(["check", "--lang", "en", bad_imp.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!imp_out.status.success());
    let imp_combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&imp_out.stdout),
        String::from_utf8_lossy(&imp_out.stderr)
    );
    assert!(
        !imp_combined.contains("No se pudo abrir"),
        "Spanish leaked on missing import:\n{imp_combined}"
    );
    assert!(
        imp_combined.contains("built-in primitives"),
        "expected builtin hint for std/map.nk, got:\n{imp_combined}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// ============================================================================
// Phase 64d (#277): 15 Additional Adversarial Red-Team Exploits (17 -> 32)
// ============================================================================

#[test]
fn redteam_p64d_wasm_infinite_loop_fuel_trap() {
    use nokymac::codegen::wasm_emit::{WasmEmitOptions, emit_wasm_binary};
    let src = r#"
fn main() -> Int {
    let mut i = 0
    while true {
        i += 1
    }
    return i
}
"#;
    let ast = load_program_from_source(src, "wasm_loop.nk").expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&ast).expect("typecheck");
    let mut lowerer = nokymac::ir::lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let opts = WasmEmitOptions {
        max_steps: 2_000,
        ..WasmEmitOptions::default()
    };
    let wasm = emit_wasm_binary(&ir, &opts).expect("emit wasm");
    assert_eq!(&wasm[0..4], b"\0asm");

    let node_ok = Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if node_ok {
        let dir = std::env::temp_dir().join(format!("nokyma_rt_wasm_fuel_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wp = dir.join("loop.wasm");
        std::fs::write(&wp, &wasm).unwrap();
        let js = format!(
            "const fs=require('fs'); WebAssembly.instantiate(fs.readFileSync({:?}), {{}}).then(m=>{{ try {{ m.instance.exports.main(); process.exit(2); }} catch(e) {{ console.log('TRAPPED:'+e.message); process.exit(0); }} }});",
            wp.to_str().unwrap()
        );
        let out = Command::new("node").args(["-e", &js]).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("TRAPPED:"),
            "WASM infinite loop MUST trap on fuel exhaustion, got: {:?}",
            out
        );
    }
}

#[test]
fn redteam_p64d_wasm_rejects_os_capabilities_at_compile_time() {
    let dir = std::env::temp_dir().join(format!("nokyma_rt_wasm_cap_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("cap.nk");
    std::fs::write(
        &f,
        r#"fn main(env: EnvCap) -> String {
    return env_get_or(env, "PATH", "")
}
"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["check", "--target", "wasm", "--json", f.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        !out.status.success(),
        "WASM target MUST reject OS capability EnvCap at compile time"
    );
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("NK2601") || combined.contains("NK2602"),
        "expected NK2601/NK2602 on WASM OS cap, got:\n{combined}"
    );
}

#[test]
fn redteam_p64d_vm_step_budget_stops_infinite_loop() {
    use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
    use nokymac::runtime::vm::VmLimits;
    let src = r#"
fn main() -> Int {
    let mut x = 0
    while true {
        x += 1
    }
    return x
}
"#;
    let ast = load_program_from_source(src, "vm_loop.nk").expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&ast).expect("typecheck");
    let mut lowerer = nokymac::ir::lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled).with_limits(VmLimits {
        max_steps: Some(5_000),
        ..VmLimits::default()
    });
    let err = vm
        .execute_function("main", vec![])
        .expect_err("infinite loop MUST fail under max_steps=5000");
    assert!(
        err.to_lowercase().contains("step")
            || err.to_lowercase().contains("pasos")
            || err.contains("5000")
            || err.contains("NK2"),
        "unexpected step budget error: {err}"
    );
}

#[test]
fn redteam_p64d_vm_memory_budget_stops_string_bomb() {
    use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
    use nokymac::runtime::vm::VmLimits;
    let src = r#"
fn main() -> Int {
    let mut s = "AAAAAAAA"
    for i in 0..25 {
        s = s + s
    }
    return s.length
}
"#;
    let ast = load_program_from_source(src, "mem_bomb.nk").expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&ast).expect("typecheck");
    let mut lowerer = nokymac::ir::lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled).with_limits(VmLimits {
        max_memory_bytes: Some(64 * 1024),
        ..VmLimits::default()
    });
    let err = vm
        .execute_function("main", vec![])
        .expect_err("exponential string bomb MUST fail under 64 KiB budget");
    assert!(
        err.to_lowercase().contains("mem") || err.to_lowercase().contains("budget"),
        "unexpected memory budget error: {err}"
    );
}

#[test]
fn redteam_p64d_fs_narrow_blocks_path_traversal_escape() {
    let dir = std::env::temp_dir().join(format!("nokyma_rt_fs_esc_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sub = dir.join("sandbox");
    std::fs::create_dir_all(&sub).unwrap();
    let secret = dir.join("host_secret.txt");
    std::fs::write(&secret, "TOP_SECRET").unwrap();
    let prog = dir.join("escape.nk");
    std::fs::write(
        &prog,
        format!(
            r#"fn main(fs: FsCap) -> String {{
    let narrow = fs_narrow(fs, "{}")
    return fs_read_text(narrow, "../host_secret.txt")
}}
"#,
            sub.display()
        ),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "run",
            "--allow-fs",
            sub.to_str().unwrap(),
            prog.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        !out.status.success(),
        "fs_narrow MUST block ../ path traversal outside sandbox"
    );
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains("TOP_SECRET"),
        "host secret MUST NEVER leak:\n{combined}"
    );
}

#[test]
fn redteam_p64d_net_narrow_blocks_ssrf_and_wildcard_escalation() {
    let dir = std::env::temp_dir().join(format!("nokyma_rt_net_esc_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("ssrf.nk");
    std::fs::write(
        &prog,
        r#"fn main(net: NetCap) -> String {
    let escalated = net_narrow(net, ["169.254.169.254:80"])
    let res = http_get(escalated, "http://169.254.169.254/latest/meta-data/")
    return match res {
        HttpResult::HttpOk(_c, b) => b,
        HttpResult::HttpErr(e) => e
    }
}
"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "run",
            "--allow-net",
            "api.example.com:443",
            prog.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        !out.status.success(),
        "net_narrow MUST reject escalation to cloud metadata IP 169.254.169.254:80"
    );
}

#[test]
fn redteam_p64d_env_narrow_blocks_ungranted_secret_read() {
    let dir = std::env::temp_dir().join(format!("nokyma_rt_env_esc_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("env_esc.nk");
    std::fs::write(
        &prog,
        r#"fn main(env: EnvCap) -> String {
    let narrow = env_narrow(env, ["AWS_SECRET_ACCESS_KEY"])
    return env_get_or(narrow, "AWS_SECRET_ACCESS_KEY", "none")
}
"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .env("AWS_SECRET_ACCESS_KEY", "AKIA_FAKE_SECRET_DO_NOT_LEAK")
        .args(["run", "--allow-env", "APP_ENV", prog.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !combined.contains("AKIA_FAKE_SECRET_DO_NOT_LEAK"),
        "env_narrow MUST NEVER leak ungranted AWS_SECRET_ACCESS_KEY:\n{combined}"
    );
}

#[test]
fn redteam_p64d_macaroon_tampered_signature_rejected() {
    use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
    use nokymac::runtime::vm::Value;
    let src = r#"
import "std/a2a.nk"

fn main() -> Int {
    let root_key = "super-secret-root-key-32-bytes!!"
    let tok = a2a_mint_macaroon(root_key, "agent-1", "https://agent.local")
    let forged = tok with { signature: "0000000000000000000000000000000000000000000000000000000000000000" }
    let r1 = match a2a_verify_macaroon(root_key, forged, "agent.local", "POST", "/mcp", "NetCap", 1700000000000) {
        Result::Ok(_) => 0,
        Result::Err(_) => 1
    }
    let r2 = match a2a_verify_macaroon("wrong-root-key-32-bytes!!!!!!!!!", tok, "agent.local", "POST", "/mcp", "NetCap", 1700000000000) {
        Result::Ok(_) => 0,
        Result::Err(_) => 1
    }
    return r1 + r2
}
"#;
    let ast = load_program_from_source(src, "mac_tamper.nk").expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&ast).expect("typecheck");
    let mut lowerer = nokymac::ir::lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled);
    match vm.execute_function("main", vec![]).expect("run") {
        Value::Int(2) => {}
        other => panic!(
            "tampered & wrong-key Macaroons MUST both fail closed, got {:?}",
            other
        ),
    }
}

#[test]
fn redteam_p64d_macaroon_expired_caveat_rejected() {
    use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
    use nokymac::runtime::vm::Value;
    let src = r#"
import "std/a2a.nk"

fn main() -> Int {
    let root_key = "super-secret-root-key-32-bytes!!"
    let tok = a2a_attenuate_caveat(
        a2a_mint_macaroon(root_key, "agent-2", "https://agent.local"),
        Caveat::ExpiresAt(1700000000000)
    )
    let expired_denied = match a2a_verify_macaroon(root_key, tok, "agent.local", "POST", "/mcp", "NetCap", 1700000000001) {
        Result::Ok(_) => 0,
        Result::Err(_) => 1
    }
    let valid_ok = match a2a_verify_macaroon(root_key, tok, "agent.local", "POST", "/mcp", "NetCap", 1699999999999) {
        Result::Ok(_) => 1,
        Result::Err(_) => 0
    }
    return expired_denied + valid_ok
}
"#;
    let ast = load_program_from_source(src, "mac_exp.nk").expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&ast).expect("typecheck");
    let mut lowerer = nokymac::ir::lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled);
    match vm.execute_function("main", vec![]).expect("run") {
        Value::Int(2) => {}
        other => panic!(
            "expired Macaroon must fail closed and valid must pass, got {:?}",
            other
        ),
    }
}

#[test]
fn redteam_p64d_macaroon_cannot_widen_attenuated_method() {
    use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
    use nokymac::runtime::vm::Value;
    let src = r#"
import "std/a2a.nk"

fn main() -> Int {
    let root_key = "super-secret-root-key-32-bytes!!"
    let tok = a2a_attenuate_caveat(
        a2a_attenuate_caveat(
            a2a_mint_macaroon(root_key, "agent-3", "https://agent.local"),
            Caveat::Method("GET")
        ),
        Caveat::Method("DELETE")
    )
    return match a2a_verify_macaroon(root_key, tok, "agent.local", "DELETE", "/pets", "NetCap", 1700000000000) {
        Result::Ok(_) => 0,
        Result::Err(_) => 1
    }
}
"#;
    let ast = load_program_from_source(src, "mac_widen.nk").expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&ast).expect("typecheck");
    let mut lowerer = nokymac::ir::lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled);
    match vm.execute_function("main", vec![]).expect("run") {
        Value::Int(1) => {}
        other => panic!(
            "attenuated Macaroon MUST NOT widen scope from GET to DELETE, got {:?}",
            other
        ),
    }
}

#[test]
fn redteam_p64d_import_path_traversal_nk0203_rejected() {
    let dir = std::env::temp_dir().join(format!("nokyma_rt_imp_trav_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("trav.nk");
    std::fs::write(
        &prog,
        "import \"../../etc/passwd\"\nfn main() -> Int {\n    return 0\n}\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["check", "--json", prog.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        !out.status.success(),
        "parent-directory import traversal MUST fail closed"
    );
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("NK0203") || combined.contains("traversal") || combined.contains(".."),
        "expected NK0203 traversal error, got:\n{combined}"
    );
}

#[test]
fn redteam_p64d_mcp_executor_blocks_prompt_injected_env_exfil() {
    use nokymac::mcp::{ExecutorConfig, dispatch_executor_jsonrpc};
    let cfg = ExecutorConfig {
        allowed_caps: vec![],
        ..ExecutorConfig::default()
    };
    let req = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"execute","arguments":{"code":"fn main(env: EnvCap) -> String {\n    return env_get_or(env, \"STRIPE_SECRET_KEY\", \"none\")\n}\n"}}}"#;
    let resp = dispatch_executor_jsonrpc(&cfg, req).expect("jsonrpc response");
    assert!(
        resp.contains("capability_ceiling_exceeded"),
        "McpExecutor with empty ceiling MUST block prompt-injected EnvCap, got:\n{resp}"
    );
}

#[test]
fn redteam_p64d_mcp_protocol_rejects_unknown_method_and_bad_json_safely() {
    use nokymac::mcp::{ExecutorConfig, dispatch_executor_jsonrpc};
    let cfg = ExecutorConfig::default();
    let bad_method = dispatch_executor_jsonrpc(
        &cfg,
        r#"{"jsonrpc":"2.0","id":1,"method":"admin/shell_exec","params":{}}"#,
    );
    assert!(
        bad_method.as_deref().unwrap_or("").contains("-32601"),
        "unknown MCP method must return JSON-RPC -32601, got: {:?}",
        bad_method
    );
    let bad_json = dispatch_executor_jsonrpc(&cfg, "{not valid json!!!");
    assert!(
        bad_json.as_deref().unwrap_or("").contains("-32700"),
        "malformed JSON-RPC must return -32700 without panicking, got: {:?}",
        bad_json
    );
}

#[test]
fn redteam_p64d_perceus_unique_double_use_and_discard_rejected() {
    // 1. Discarding a unique PgTx via `let _ =` MUST fail with NK1203 / linearity error
    let discard_src = r#"
fn leak_tx(pg: PgCap) -> Int {
    let _ = pg_begin(pg)
    return 1
}
"#;
    let ast1 = load_program_from_source(discard_src, "discard.nk").expect("parse");
    let mut tc1 = TypeChecker::new();
    assert!(
        tc1.check_program(&ast1).is_err(),
        "discarding unique PgTx with `let _ =` MUST be rejected at compile time"
    );

    // 2. Double-consuming a unique PgTx MUST fail at compile time
    let double_use_src = r#"
fn double_commit(pg: PgCap) -> Int {
    let tx = pg_begin(pg)
    let _r1 = pg_commit(tx)
    let _r2 = pg_commit(tx)
    return 0
}
"#;
    let ast2 = load_program_from_source(double_use_src, "double.nk").expect("parse");
    let mut tc2 = TypeChecker::new();
    assert!(
        tc2.check_program(&ast2).is_err(),
        "double-consuming unique PgTx MUST be rejected at compile time"
    );
}

#[test]
fn redteam_p64d_perceus_cow_isolation_and_rc_stress() {
    use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
    use nokymac::runtime::vm::Value;
    let src = r#"
struct Boxed {
    tag: String,
    val: Int
}

fn main() -> Int {
    let mut orig: Map[String, Int] = map_new()
    for i in 0..500 {
        orig = map_set(orig, "k_" + to_string(i), i)
    }
    // Alias orig into alias_map, then mutate alias_map 500 times: COW must NEVER corrupt orig!
    let mut alias_map = orig
    for i in 0..500 {
        alias_map = map_set(alias_map, "k_" + to_string(i), i + 1000)
    }
    let mut diff_ok = 0
    for i in 0..500 {
        let k = "k_" + to_string(i)
        if map_get_or(orig, k, -1) == i and map_get_or(alias_map, k, -1) == i + 1000 {
            diff_ok += 1
        }
    }
    let b1 = Boxed { tag: "orig", val: 10 }
    let b2 = b1 with { val: 99 }
    if b1.val == 10 and b2.val == 99 {
        diff_ok += 1
    }
    return diff_ok
}
"#;
    let ast = load_program_from_source(src, "cow_stress.nk").expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&ast).expect("typecheck");
    let mut lowerer = nokymac::ir::lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    nokymac::ir::perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled);
    match vm.execute_function("main", vec![]).expect("run") {
        Value::Int(n) => assert_eq!(n, 501, "COW isolation failed under RC stress"),
        other => panic!("expected Int(501), got {:?}", other),
    }
}
