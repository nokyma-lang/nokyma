//! Issue #162: Option[T] `?` propagation, `std/option.nk`, canonical `std/result.nk`
//! helpers, and `?`-compatible `std/auth.nk`.

use nokymac::codegen::c_emit;
use nokymac::frontend::{lexer, loader, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::process::Command;

fn parse_and_check(src: &str) -> Result<nokymac::frontend::ast::Program, String> {
    let tokens = lexer::tokenize(src).map_err(|e| format!("{:?}", e))?;
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|e| format!("{:?}", e))?;
    TypeChecker::new()
        .check_program(&ast)
        .map_err(|e| e.message)?;
    Ok(ast)
}

fn compile_and_run_c(src: &str, name: &str) -> String {
    let ast = parse_and_check(src).expect("typecheck");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    let c_code = c_emit::emit_c11_program(&ir).expect("c_emit");
    let dir = std::env::temp_dir().join(format!("nokyma_p28_06_{}", name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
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
        .expect("invoke cc");
    assert!(
        cc.status.success(),
        "C compile failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
    let run = Command::new(&bin_path).output().expect("run binary");
    assert!(
        run.status.success(),
        "C run failed ({}):\n{}",
        run.status,
        String::from_utf8_lossy(&run.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&run.stdout).to_string()
}

#[test]
fn option_try_operator_matches_across_vm_bytecode_and_c_aot() {
    let src = r#"
fn safe_div(a: Int, b: Int) -> Option[Int] {
    if b == 0 {
        return Option::None
    }
    return Option::Some(a / b)
}

fn compute(a: Int, b: Int, c: Int) -> Option[Int] {
    let x = safe_div(a, b)?
    let y = safe_div(x, c)?
    return Option::Some(y + 1)
}

fn unwrap_or(o: Option[Int], fallback: Int) -> Int {
    return match o {
        Option::Some(v) => v,
        Option::None => fallback
    }
}

fn main() -> Int {
    let ok = unwrap_or(compute(100, 5, 2), -1)
    let div0 = unwrap_or(compute(100, 0, 2), -9)
    let div0_second = unwrap_or(compute(100, 5, 0), -7)
    let total = ok * 100 + div0 * 10 + div0_second
    return total
}
"#;
    let ast = parse_and_check(src).expect("Option ? should typecheck");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let expected = 11 * 100 + (-9) * 10 + (-7);
    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main fn");
    let vm_res = VirtualMachine::new(&ir)
        .execute_function(main_fn, vec![])
        .expect("ref VM");
    assert!(
        matches!(vm_res, Value::Int(v) if v == expected),
        "ref VM got {vm_res:?}"
    );

    let bc_prog = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    let bc_res = BytecodeVm::new(bc_prog)
        .execute_function("main", vec![])
        .expect("bytecode VM");
    assert!(
        matches!(bc_res, Value::Int(v) if v == expected),
        "bytecode VM got {bc_res:?}"
    );

    let c_out = compile_and_run_c(src, "option_try");
    assert_eq!(c_out.trim(), expected.to_string());
}

#[test]
fn try_rejects_option_inside_result_and_result_inside_option() {
    let opt_in_res = r#"
fn get_opt() -> Option[Int] { return Option::Some(1) }
fn caller() -> Result[Int, String] {
    let x = get_opt()?
    return Result::Ok(x)
}
"#;
    let err = parse_and_check(opt_in_res).expect_err("Option? inside Result fn must fail");
    assert!(
        err.contains("cannot propagate 'Option'") && err.contains("'Result'"),
        "unexpected error: {err}"
    );

    let res_in_opt = r#"
fn get_res() -> Result[Int, String] { return Result::Ok(1) }
fn caller() -> Option[Int] {
    let x = get_res()?
    return Option::Some(x)
}
"#;
    let err = parse_and_check(res_in_opt).expect_err("Result? inside Option fn must fail");
    assert!(
        err.contains("cannot propagate 'Result'") && err.contains("'Option'"),
        "unexpected error: {err}"
    );
}

#[test]
fn std_option_result_and_auth_inline_tests_pass() {
    for module in ["std/option.nk", "std/result.nk", "std/auth.nk"] {
        let tmp = std::env::temp_dir().join(format!(
            "nokyma_p28_06_{}.nk",
            module.replace(['/', '.'], "_")
        ));
        let src = format!("import \"{}\"\n", module);
        fs::write(&tmp, src).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
            .args(["test", tmp.to_str().unwrap()])
            .output()
            .expect("nokymac test");
        let _ = fs::remove_file(&tmp);
        assert!(
            out.status.success(),
            "{module} tests failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(loader::EMBEDDED_STD_MODULES.contains(&"std/option.nk"));
}
