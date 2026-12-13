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
fn try_rejects_ambiguous_error_protocol_before_lowering() {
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

fn main() -> Int {
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    let err = TypeChecker::new()
        .check_program(&ast)
        .expect_err("ambiguous error variants must be rejected");
    assert!(
        err.message.contains("exactly") || err.message.contains("unambiguous"),
        "unexpected protocol diagnostic: {}",
        err.message
    );
}

#[test]
fn try_rejects_multi_payload_builtin_http_result() {
    let src = r#"
fn fetch() -> HttpResult {
    return HttpResult::HttpErr("offline")
}

fn service() -> HttpResult {
    let response = fetch()?
    return HttpResult::HttpOk(200, response)
}

fn main() -> Int {
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    let err = TypeChecker::new()
        .check_program(&ast)
        .expect_err("HttpResult's two-payload success variant is not supported by '?'");
    assert!(
        err.message.contains("exactly one payload"),
        "unexpected protocol diagnostic: {}",
        err.message
    );
}

#[test]
fn chained_try_uses_the_success_payload_protocol_after_intermediate_propagation() {
    let src = r#"
type FetchResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(JsonDoc) | Err(String)

fn fetch() -> FetchResult[JsonParseResult, String] {
    return FetchResult::Ok(json_parse("{\"answer\":42}"))
}

fn service() -> ServiceResult {
    let parsed = fetch()?
    let document = parsed?
    return ServiceResult::Ok(document)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(document) => jdoc_to_json(document),
        ServiceResult::Err(error) => error
    }
}
"#;
    assert!(matches!(
        run_both_vms(src),
        Value::String(value) if value.contains("\"answer\":42")
    ));
}

#[test]
fn try_propagates_into_alias_of_result_return_type() {
    let src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String)
type PublicServiceResult = ServiceResult

fn fetch() -> ApiResult[Int, String] {
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> PublicServiceResult {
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
    assert!(matches!(
        run_both_vms(src),
        Value::String(value) if value == "upstream_unavailable"
    ));
}

fn run_both_vms_with_stdout(src: &str) -> (Value, Vec<String>, Vec<String>) {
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

    nokymac::stdlib::core::begin_stdout_capture();
    let mut tree_vm = VirtualMachine::new(&ir);
    let tree_value = tree_vm.execute_function(main_fn, vec![]).expect("tree VM");
    let tree_stdout = nokymac::stdlib::core::finish_stdout_capture();

    let bytecode = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    nokymac::stdlib::core::begin_stdout_capture();
    let mut bytecode_vm = BytecodeVm::new(bytecode);
    let bytecode_value = bytecode_vm
        .execute_function("main", vec![])
        .expect("bytecode VM");
    let bytecode_stdout = nokymac::stdlib::core::finish_stdout_capture();

    assert_eq!(
        format!("{:?}", tree_value),
        format!("{:?}", bytecode_value),
        "VM parity"
    );
    (bytecode_value, tree_stdout, bytecode_stdout)
}

#[test]
fn try_evaluates_side_effecting_operand_exactly_once_on_both_paths() {
    let success_src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String)

fn probe() -> ApiResult[Int, String] {
    print("probe-called")
    return ApiResult::Ok(7)
}

fn service() -> ServiceResult {
    let value = probe()?
    return ServiceResult::Ok(value)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(value) => to_string(value),
        ServiceResult::Err(error) => error
    }
}
"#;

    let (success_value, success_tree_stdout, success_bytecode_stdout) =
        run_both_vms_with_stdout(success_src);
    assert!(matches!(success_value, Value::String(ref value) if value == "7"));
    assert_eq!(success_tree_stdout, vec!["probe-called"]);
    assert_eq!(success_bytecode_stdout, vec!["probe-called"]);

    let error_src = r#"
type ApiResult[T, E] = Ok(T) | Err(E)
type ServiceResult = Ok(Int) | Err(String)

fn probe() -> ApiResult[Int, String] {
    print("probe-called")
    return ApiResult::Err("upstream_unavailable")
}

fn service() -> ServiceResult {
    let value = probe()?
    return ServiceResult::Ok(value)
}

fn main() -> String {
    return match service() {
        ServiceResult::Ok(value) => to_string(value),
        ServiceResult::Err(error) => error
    }
}
"#;

    let (error_value, error_tree_stdout, error_bytecode_stdout) =
        run_both_vms_with_stdout(error_src);
    assert!(matches!(error_value, Value::String(ref value) if value == "upstream_unavailable"));
    assert_eq!(error_tree_stdout, vec!["probe-called"]);
    assert_eq!(error_bytecode_stdout, vec!["probe-called"]);
}
