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
fn builtin_option_supports_some_none_and_exhaustive_matching_on_both_vms() {
    let src = r#"
fn describe(value: Option[Int]) -> String {
    return match value {
        Option::Some(number) => "some:" + to_string(number),
        Option::None => "none"
    }
}

fn main() -> String {
    return describe(Option::Some(42)) + "|" + describe(Option::None)
}
"#;

    assert!(matches!(
        run_both_vms(src),
        Value::String(value) if value.as_str() == "some:42|none"
    ));
}

#[test]
fn builtin_option_nests_inside_generic_result_on_both_vms() {
    let src = r#"
fn lookup(found: Bool) -> Result[Option[Int], String] {
    if found {
        return Result::Ok(Option::Some(42))
    }
    return Result::Ok(Option::None)
}

fn main() -> String {
    let present = lookup(true)
    let absent = lookup(false)
    return match present {
        Result::Ok(Option::Some(number)) => "present:" + to_string(number),
        Result::Ok(Option::None) => "present:none",
        Result::Err(_) => "error"
    } + "|" + match absent {
        Result::Ok(Option::Some(number)) => "absent:" + to_string(number),
        Result::Ok(Option::None) => "absent:none",
        Result::Err(_) => "error"
    }
}
"#;

    assert!(matches!(
        run_both_vms(src),
        Value::String(value) if value.as_str() == "present:42|absent:none"
    ));
}

#[test]
fn builtin_option_rejects_non_exhaustive_match() {
    let src = r#"
fn describe(value: Option[Int]) -> String {
    return match value {
        Option::Some(number) => to_string(number)
    }
}

fn main() -> Int {
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    let error = TypeChecker::new()
        .check_program(&ast)
        .expect_err("Option match must cover Some and None");
    assert!(
        error.message.contains("None"),
        "unexpected diagnostic: {}",
        error.message
    );
}
