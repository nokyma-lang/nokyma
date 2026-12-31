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
