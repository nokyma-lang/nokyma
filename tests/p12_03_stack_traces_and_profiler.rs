use nokymac::codegen;
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::process::Command;

#[test]
fn p12_03_bytecode_vm_stack_trace_in_json_and_human_mode() {
    let dir = std::env::temp_dir().join(format!("nokyma_p12_03_st_{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let file = dir.join("boom.nk");
    fs::write(
        &file,
        r#"
fn leaf(x: Int) -> Int
    requires x > 0
{
    return x * 2
}

fn middle(x: Int) -> Int {
    return leaf(x)
}

fn main() -> Int {
    return middle(-5)
}
"#,
    )
    .expect("write boom.nk");

    // 1. JSON mode includes structured stack_trace (innermost -> outermost or outermost -> innermost)
    let out_json = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", "--json", file.to_str().unwrap()])
        .output()
        .expect("run --json");
    assert!(!out_json.status.success());
    let stdout = String::from_utf8_lossy(&out_json.stdout);
    assert!(stdout.contains("\"stack_trace\":["), "stdout: {}", stdout);
    assert!(
        stdout.contains("\"leaf\""),
        "missing leaf frame: {}",
        stdout
    );
    assert!(
        stdout.contains("\"middle\""),
        "missing middle frame: {}",
        stdout
    );
    assert!(
        stdout.contains("\"main\""),
        "missing main frame: {}",
        stdout
    );

    // 2. Human mode prints Stack trace on stderr
    let out_human = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", file.to_str().unwrap()])
        .output()
        .expect("run human");
    assert!(!out_human.status.success());
    let stderr = String::from_utf8_lossy(&out_human.stderr);
    assert!(stderr.contains("Stack trace:"), "stderr: {}", stderr);
    assert!(stderr.contains("at leaf()"), "stderr: {}", stderr);
    assert!(stderr.contains("at middle()"), "stderr: {}", stderr);
    assert!(stderr.contains("at main()"), "stderr: {}", stderr);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p12_03_aot_native_binary_prints_stack_trace_on_contract_failure() {
    // Use String parameter so functions go through GeneralEmitter (nk_trace_push/pop)
    let src = r#"
fn validate_leaf(tag: String) -> String {
    assert(tag.length > 0, "tag must not be empty")
    return tag
}

fn process_middle(tag: String) -> String {
    return validate_leaf(tag)
}

fn main() -> String {
    return process_middle("")
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let tmp_bin = std::env::temp_dir().join("nokyma_p12_03_aot_trace");
    codegen::compile_native_binary(&ir, &tmp_bin, None).expect("AOT compile");
    let out = Command::new(&tmp_bin).output().expect("exec AOT");
    assert!(
        !out.status.success(),
        "AOT contract failure must exit non-zero"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Stack trace:"), "AOT stderr: {}", stderr);
    assert!(
        stderr.contains("at validate_leaf()"),
        "AOT stderr: {}",
        stderr
    );
    assert!(
        stderr.contains("at process_middle()"),
        "AOT stderr: {}",
        stderr
    );
    assert!(stderr.contains("at main()"), "AOT stderr: {}", stderr);
    let _ = fs::remove_file(&tmp_bin);
}

#[test]
fn p12_03_run_profile_reports_function_timings_and_perceus_stats() {
    let dir = std::env::temp_dir().join(format!("nokyma_p12_03_prof_{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let file = dir.join("prof.nk");
    fs::write(
        &file,
        r#"
fn square(x: Int) -> Int {
    return x * x
}

fn main() -> Int {
    let mut s = 0
    let mut i = 1
    while i <= 5 {
        s = s + square(i)
        i = i + 1
    }
    return s
}
"#,
    )
    .expect("write prof.nk");

    let out_json = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", "--profile", "--json", file.to_str().unwrap()])
        .output()
        .expect("run --profile --json");
    assert!(out_json.status.success());
    let stdout = String::from_utf8_lossy(&out_json.stdout);
    assert!(stdout.contains("\"ok\":true"), "stdout: {}", stdout);
    assert!(stdout.contains("\"result\":\"55\""), "stdout: {}", stdout);
    assert!(stdout.contains("\"profile\":{"), "stdout: {}", stdout);
    assert!(
        stdout.contains("\"name\":\"square\",\"calls\":5"),
        "stdout: {}",
        stdout
    );
    assert!(stdout.contains("\"perceus\":{"), "stdout: {}", stdout);

    let out_human = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", "--profile", file.to_str().unwrap()])
        .output()
        .expect("run --profile");
    assert!(out_human.status.success());
    let stdout_h = String::from_utf8_lossy(&out_human.stdout);
    assert!(
        stdout_h.contains("Profile Report"),
        "stdout_h: {}",
        stdout_h
    );
    assert!(stdout_h.contains("square"), "stdout_h: {}", stdout_h);
    assert!(stdout_h.contains("Perceus:"), "stdout_h: {}", stdout_h);

    let _ = fs::remove_dir_all(&dir);
}
