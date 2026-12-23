//! Fase 28 (#150) — Paridad de ownership lineal, `borrow`/`borrow mut`, ADTs genéricos
//! y operador `?` (`Option[T]`, `Result[T, DriverError]`) entre los 4 backends:
//!   Reference VM, Bytecode VM, C AOT y Rust emitter (`cargo clippy -- -D warnings` + `cargo run`).

mod common;

use common::make_temp_dir;
use nokymac::codegen::{emit_c11_program, emit_rust_cargo_project_with_ir};
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower::LoweringContext, perceus::PerceusPass};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::process::Command;

fn parse_check_lower(src: &str) -> (nokymac::frontend::ast::Program, nokymac::ir::IrModule) {
    let tokens = lexer::tokenize(src).expect("lex");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");
    let mut ir = LoweringContext::new().lower_program(&ast);
    PerceusPass::transform_module(&mut ir);
    (ast, ir)
}

fn compile_and_run_rust(
    name: &str,
    ast: &nokymac::frontend::ast::Program,
    ir: &nokymac::ir::IrModule,
) -> String {
    let dir = make_temp_dir(&format!("p28_05_rust_{name}"));
    let rep = emit_rust_cargo_project_with_ir(ast, ir, name, &dir).expect("emit rust project");
    let main_rs = fs::read_to_string(&rep.main_rs_path).unwrap();

    let clippy = Command::new("cargo")
        .args(["clippy", "--all-targets", "--", "-D", "warnings"])
        .current_dir(&dir)
        .output()
        .expect("cargo clippy");
    assert!(
        clippy.status.success(),
        "clippy failed for {name}:\n{}\n--- src/main.rs ---\n{}",
        String::from_utf8_lossy(&clippy.stderr),
        main_rs
    );

    let run = Command::new("cargo")
        .arg("run")
        .current_dir(&dir)
        .output()
        .expect("cargo run");
    assert!(
        run.status.success(),
        "cargo run failed for {name}:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&run.stdout).to_string()
}

fn compile_and_run_c(name: &str, ir: &nokymac::ir::IrModule) -> String {
    let c_code = emit_c11_program(ir).expect("c_emit");
    let dir = make_temp_dir(&format!("p28_05_c_{name}"));
    let c_path = dir.join("prog.c");
    let bin_path = dir.join("prog");
    fs::write(&c_path, c_code).unwrap();
    let cc = Command::new("cc")
        .args([
            "-std=c11",
            "-O0",
            c_path.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
            "-lm",
        ])
        .output()
        .expect("cc");
    assert!(
        cc.status.success(),
        "C compile failed for {name}:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
    let run = Command::new(&bin_path).output().expect("run c binary");
    assert!(run.status.success());
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&run.stdout).to_string()
}

#[test]
fn parity_4_backends_option_try_and_result_driver_error_try() {
    let src = r#"
fn safe_div(a: Int, b: Int) -> Option[Int] {
    if b == 0 {
        return Option::None
    }
    return Option::Some(a / b)
}

fn opt_chain(a: Int, b: Int, c: Int) -> Option[Int] {
    let x = safe_div(a, b)?
    let y = safe_div(x, c)?
    return Option::Some(y + 10)
}

fn fetch_score(ok: Bool) -> Result[Int, DriverError] {
    if not ok {
        return Result::Err(DriverError::Failure(ErrorKind::Timeout, "pg_query_json_try: timeout"))
    }
    return Result::Ok(32)
}

fn compute_score(ok: Bool) -> Result[Int, DriverError] {
    let base = fetch_score(ok)?
    return Result::Ok(base + 10)
}

fn main() -> Int {
    let o1 = match opt_chain(100, 5, 2) {
        Option::Some(v) => v,
        Option::None => -1
    }
    let o2 = match opt_chain(100, 0, 2) {
        Option::Some(v) => v,
        Option::None => 7
    }
    let r1 = match compute_score(true) {
        Result::Ok(v) => v,
        Result::Err(_) => -1
    }
    let r2 = match compute_score(false) {
        Result::Ok(v) => v,
        Result::Err(DriverError::Failure(kind, _)) => match kind {
            ErrorKind::Timeout => 5,
            _ => -2
        }
    }
    let ans = o1 * 1000 + o2 * 100 + r1 * 10 + r2
    print("PARITY_OK=" + to_string(ans))
    return ans
}
"#;
    let (ast, ir) = parse_check_lower(src);
    let expected_int = 20 * 1000 + 7 * 100 + 42 * 10 + 5;
    let expected_marker = format!("PARITY_OK={expected_int}");

    let main_fn = ir.functions.iter().find(|f| f.name == "main").unwrap();
    let vm_res = VirtualMachine::new(&ir)
        .execute_function(main_fn, vec![])
        .expect("ref VM");
    assert!(matches!(vm_res, Value::Int(v) if v == expected_int));

    let bc = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    let bc_res = BytecodeVm::new(bc)
        .execute_function("main", vec![])
        .expect("bytecode VM");
    assert!(matches!(bc_res, Value::Int(v) if v == expected_int));

    let c_out = compile_and_run_c("try_opt_res", &ir);
    assert!(c_out.contains(&expected_marker), "C stdout: {c_out}");

    let rs_out = compile_and_run_rust("try_opt_res", &ast, &ir);
    assert!(rs_out.contains(&expected_marker), "Rust stdout: {rs_out}");
}

#[test]
fn parity_4_backends_borrow_and_borrow_mut_and_generic_adt() {
    let src = r#"
type Envelope[T] = Empty | Full(T)

fn read_borrowed(x: borrow Int) -> Int {
    return 15
}

fn forward_mut_to_shared(x: borrow mut Int) -> Int {
    return read_borrowed(x)
}

fn unwrap_env(e: Envelope[Int]) -> Int {
    return match e {
        Envelope::Full(v) => v,
        Envelope::Empty => 0
    }
}

fn main() -> Int {
    let mut n = 10
    let a = read_borrowed(n)
    let b = forward_mut_to_shared(n)
    let env: Envelope[Int] = Envelope::Full(a + b)
    let ans = unwrap_env(env)
    print("BORROW_OK=" + to_string(ans))
    return ans
}
"#;
    let (ast, ir) = parse_check_lower(src);
    let expected_int = 30;
    let expected_marker = "BORROW_OK=30";

    let main_fn = ir.functions.iter().find(|f| f.name == "main").unwrap();
    let vm_res = VirtualMachine::new(&ir)
        .execute_function(main_fn, vec![])
        .expect("ref VM");
    assert!(matches!(vm_res, Value::Int(v) if v == expected_int));

    let bc = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    let bc_res = BytecodeVm::new(bc)
        .execute_function("main", vec![])
        .expect("bytecode VM");
    assert!(matches!(bc_res, Value::Int(v) if v == expected_int));

    let c_out = compile_and_run_c("borrow_env", &ir);
    assert!(c_out.contains(expected_marker), "C stdout: {c_out}");

    let rs_out = compile_and_run_rust("borrow_env", &ast, &ir);
    assert!(rs_out.contains(expected_marker), "Rust stdout: {rs_out}");
}

#[test]
fn rust_emitter_compiles_linear_tensor_in_generic_adts_and_no_duplicate_driver_error() {
    let src = r#"
type Envelope[T] = Empty | Full(T)

fn unwrap_opt_tensor(opt: Option[unique Tensor]) -> Int {
    return match opt {
        Option::Some(t) => t.length,
        Option::None => 0
    }
}

fn unwrap_env_tensor(env: Envelope[unique Tensor]) -> Int {
    return match env {
        Envelope::Full(t) => t.length,
        Envelope::Empty => 0
    }
}

fn main() -> Int {
    return 0
}
"#;
    let (ast, ir) = parse_check_lower(src);
    let dir = make_temp_dir("p28_05_linear_tensor");
    let rep =
        emit_rust_cargo_project_with_ir(&ast, &ir, "linear_tensor", &dir).expect("emit rust");
    let main_rs = fs::read_to_string(&rep.main_rs_path).unwrap();
    assert!(!main_rs.contains("pub enum ErrorKind"));
    assert!(!main_rs.contains("pub enum DriverError"));
    assert!(!main_rs.contains(".clone()"));

    let clippy = Command::new("cargo")
        .args(["clippy", "--all-targets", "--", "-D", "warnings"])
        .current_dir(&dir)
        .output()
        .expect("cargo clippy");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        clippy.status.success(),
        "clippy failed:\n{}\n--- src/main.rs ---\n{}",
        String::from_utf8_lossy(&clippy.stderr),
        main_rs
    );
}

#[test]
fn negative_use_after_move_and_borrow_escape_rejected_before_rust_emit() {
    let use_after_move = r#"
fn consume(unique t: Tensor) -> Int { return t.length }
fn bad(unique t: Tensor) -> Int {
    let _a = consume(t)
    return consume(t)
}
"#;
    let tokens = lexer::tokenize(use_after_move).unwrap();
    let ast = parser::Parser::new(tokens).parse_program().unwrap();
    assert!(
        TypeChecker::new().check_program(&ast).is_err(),
        "use-after-move must be rejected before codegen"
    );

    let borrow_escape = r#"
fn leak(borrow t: Tensor) -> Tensor {
    return t
}
"#;
    let tokens = lexer::tokenize(borrow_escape).unwrap();
    let ast = parser::Parser::new(tokens).parse_program().unwrap();
    assert!(
        TypeChecker::new().check_program(&ast).is_err(),
        "escaping borrow must be rejected before codegen"
    );
}
