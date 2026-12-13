use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;

fn run_both_vms(src: &str) -> Value {
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");

    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main fn");
    let mut tree_vm = VirtualMachine::new(&ir);
    let tree_value = tree_vm.execute_function(main_fn, vec![]).expect("tree VM");

    let bytecode = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    let mut bytecode_vm = BytecodeVm::new(bytecode);
    let bytecode_value = bytecode_vm
        .execute_function("main", vec![])
        .expect("bytecode VM");

    assert_eq!(
        format!("{:?}", tree_value),
        format!("{:?}", bytecode_value),
        "VM parity"
    );
    bytecode_value
}

#[test]
fn generic_try_substitutes_concrete_error_payload_before_propagation() {
    let src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String)

fn fetch() -> ApiResult[Int, String] {
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> ServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(value) => to_string(value),
        ServiceResult::Err(error) => error
    }
}
"#;
    assert!(matches!(run_both_vms(src), Value::String(value) if value == "upstream_unavailable"));
}

#[test]
fn generic_try_rejects_incompatible_concrete_error_payload() {
    let src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(Int)

fn fetch() -> ApiResult[Int, String] {
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> ServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> Int {
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    let err = TypeChecker::new()
        .check_program(&ast)
        .expect_err("String error payload must not propagate into Err(Int)");
    assert!(
        err.message.contains("String") && err.message.contains("Int"),
        "unexpected type error: {}",
        err.message
    );
}

#[test]
fn try_propagates_the_same_error_variant_selected_by_typechecking() {
    let src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String) | JsonErr(String)

fn fetch() -> ApiResult[Int, String] {
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> ServiceResult {
    let value = fetch()?
    return ServiceResult::Ok(value)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(value) => to_string(value),
        ServiceResult::Err(error) => "ordinary_error",
        ServiceResult::JsonErr(error) => "json_error"
    }
}
"#;
    assert!(
        matches!(run_both_vms(src), Value::String(value) if value == "ordinary_error"),
        "the lowering must preserve the Err variant selected by the typechecker"
    );
}
