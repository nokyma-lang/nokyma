//! Phase 28 (#110) — canonical `Result[T, E]`, `ErrorKind` and `DriverError`.
//!
//! Normative source: `docs/architecture/recoverable_failure_semantics_v1.1.2.md` §3, §4, §9.
//! Every executable program here runs in both the Tree VM and the Bytecode VM.

use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::{TypeChecker, TypeError};

fn typecheck(src: &str) -> Result<(), TypeError> {
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast)
}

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

fn expect_string(v: Value, expected: &str) {
    match v {
        Value::String(s) => assert_eq!(s.as_str(), expected),
        other => panic!("expected String({expected:?}), got {other:?}"),
    }
}

#[test]
fn builtin_channel_outcomes_are_generic_and_available_to_all_backends() {
    let src = r#"
fn receive(flag: Bool) -> ChannelRecvOutcome[Int] {
    if flag {
        return ChannelRecvOutcome::Received(42)
    }
    return ChannelRecvOutcome::Cancelled
}

fn send_outcome(flag: Bool) -> ChannelSendOutcome {
    if flag {
        return ChannelSendOutcome::Sent
    }
    return ChannelSendOutcome::Cancelled
}

fn main() -> Int {
    let sent = match send_outcome(true) {
        ChannelSendOutcome::Sent => 1,
        ChannelSendOutcome::Cancelled => 0
    }
    let timed_out: ChannelRecvOutcome[Int] = ChannelRecvOutcome::TimedOut
    let received = match receive(true) {
        ChannelRecvOutcome::Received(value) => value + sent,
        ChannelRecvOutcome::Cancelled => 0,
        ChannelRecvOutcome::TimedOut => 0 - 1
    }
    return received
}
"#;
    assert!(matches!(run_both_vms(src), Value::Int(43)));

    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");

    let rust = nokymac::codegen::emit_rust_source(&ast).expect("Rust emission");
    assert!(rust.contains("pub enum ChannelSendOutcome {"));
    assert!(rust.contains("pub enum ChannelRecvOutcome<T> {"));
    assert!(rust.contains("Received(T),"));

    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    let c = nokymac::codegen::emit_c11_program(&ir).expect("C11 emission");
    assert!(c.contains("nk_enum_new(\"ChannelRecvOutcome\", \"Received\""));
    assert!(c.contains("nk_enum_new(\"ChannelSendOutcome\", \"Sent\""));
}

#[test]
fn builtin_generic_result_is_available_without_declaration() {
    let src = r#"
fn parse(raw: String) -> Result[Int, String] {
    if raw == "42" {
        return Result::Ok(42)
    }
    return Result::Err("not a number: " + raw)
}

fn main() -> String {
    let a = match parse("42") {
        Result::Ok(n) => to_string(n),
        Result::Err(e) => e
    }
    let b = match parse("x") {
        Result::Ok(n) => to_string(n),
        Result::Err(e) => e
    }
    return a + "|" + b
}
"#;
    expect_string(run_both_vms(src), "42|not a number: x");
}

#[test]
fn try_propagates_driver_error_through_builtin_result() {
    let src = r#"
fn connect() -> Result[Int, DriverError] {
    return Result::Err(DriverError::Failure(ErrorKind::Unavailable, "pg_connect: connection refused"))
}

fn load() -> Result[String, DriverError] {
    let handle = connect()?
    return Result::Ok(to_string(handle))
}

fn main() -> String {
    return match load() {
        Result::Ok(v) => v,
        Result::Err(DriverError::Failure(ErrorKind::Unavailable, detail)) => "retry later: " + detail,
        Result::Err(DriverError::Failure(_, detail)) => "fatal: " + detail
    }
}
"#;
    expect_string(
        run_both_vms(src),
        "retry later: pg_connect: connection refused",
    );
}

#[test]
fn try_propagates_builtin_result_into_user_result_adt() {
    let src = r#"
type ServiceResult = Ok(Int) | Err(DriverError)

fn fetch() -> Result[Int, DriverError] {
    return Result::Ok(41)
}

fn service() -> ServiceResult {
    let v = fetch()?
    return ServiceResult::Ok(v + 1)
}

fn main() -> Int {
    return match service() {
        ServiceResult::Ok(v) => v,
        ServiceResult::Err(_) => 0 - 1
    }
}
"#;
    assert!(matches!(run_both_vms(src), Value::Int(42)));
}

#[test]
fn try_rejects_driver_error_into_string_error_channel() {
    // No implicit stringification of a structured DriverError (spec §4.2 rule 5).
    let src = r#"
fn fetch() -> Result[Int, DriverError] {
    return Result::Ok(1)
}

fn service() -> Result[Int, String] {
    let v = fetch()?
    return Result::Ok(v)
}

fn main() -> Int {
    return 0
}
"#;
    let err = typecheck(src).expect_err("DriverError must not silently become String");
    assert!(
        err.message.contains("DriverError") && err.message.contains("String"),
        "unexpected diagnostic: {}",
        err.message
    );
}

#[test]
fn error_kind_match_must_be_exhaustive() {
    let src = r#"
fn classify(k: ErrorKind) -> String {
    return match k {
        ErrorKind::Timeout => "t",
        ErrorKind::Unavailable => "u"
    }
}

fn main() -> Int {
    return 0
}
"#;
    let err = typecheck(src).expect_err("non-exhaustive ErrorKind match");
    assert!(
        err.message.contains("ErrorKind") && err.message.contains("AmbiguousWrite"),
        "unexpected diagnostic: {}",
        err.message
    );
}

#[test]
fn error_kind_is_closed() {
    let src = r#"
fn main() -> Int {
    let k = ErrorKind::Cancelled
    return 0
}
"#;
    assert!(
        typecheck(src).is_err(),
        "cancellation is not a recoverable ErrorKind (spec §2)"
    );
}

#[test]
fn user_declarations_shadow_builtin_result() {
    // Non-generic user `Result` must fully replace the builtin, including its generics.
    let src = r#"
type Result = Ok(Int) | Err(String)

fn half(n: Int) -> Result {
    if n % 2 == 0 {
        return Result::Ok(n / 2)
    }
    return Result::Err("odd")
}

fn twice_half(n: Int) -> Result {
    let h = half(n)?
    return Result::Ok(h * 2)
}

fn main() -> String {
    return match twice_half(7) {
        Result::Ok(v) => to_string(v),
        Result::Err(e) => e
    }
}
"#;
    expect_string(run_both_vms(src), "odd");

    let generic_src = r#"
type Result[A, B] = Ok(A) | Err(B)

fn main() -> Int {
    let r: Result[Int, String] = Result::Ok(5)
    return match r {
        Result::Ok(v) => v,
        Result::Err(_) => 0
    }
}
"#;
    assert!(matches!(run_both_vms(generic_src), Value::Int(5)));
}

#[test]
fn generic_result_error_payload_mismatch_is_rejected() {
    let src = r#"
fn parse() -> Result[Int, String] {
    return Result::Err("bad")
}

fn load() -> Result[String, Int] {
    let n = parse()?
    return Result::Ok(to_string(n))
}

fn main() -> Int {
    return 0
}
"#;
    let err = typecheck(src).expect_err("String error must not propagate into Err(Int)");
    assert!(
        err.message.contains("String") && err.message.contains("Int"),
        "unexpected diagnostic: {}",
        err.message
    );
}

#[test]
fn std_result_legacy_type_still_works() {
    let src = r#"
type StdResult = Ok(String) | Err(String)

fn step() -> StdResult {
    return StdResult::Err("legacy")
}

fn wrap() -> StdResult {
    let v = step()?
    return StdResult::Ok(v)
}

fn main() -> String {
    return match wrap() {
        StdResult::Ok(v) => v,
        StdResult::Err(e) => e
    }
}
"#;
    expect_string(run_both_vms(src), "legacy");
}

#[test]
fn runtime_driver_failure_values_match_declared_adt_shape() {
    use nokymac::stdlib::builtin_enums;
    use nokymac::stdlib::failure::{DriverFailure, ErrorKind, result_err};

    let enums = builtin_enums();
    let error_kind_variants: Vec<String> = enums
        .iter()
        .find(|(n, _)| *n == "ErrorKind")
        .expect("ErrorKind builtin")
        .1
        .iter()
        .map(|v| v.name.clone())
        .collect();
    let expected: Vec<String> = ErrorKind::ALL
        .iter()
        .map(|k| k.variant_name().to_string())
        .collect();
    assert_eq!(error_kind_variants, expected);

    let failure = DriverFailure::new(
        ErrorKind::AuthFailed,
        "mongo_connect",
        "dial mongodb://app:hunter2@db:27017 password=hunter2 rejected",
    );
    let rendered = format!("{:?}", result_err(&failure));
    assert!(!rendered.contains("hunter2"), "secret leaked: {rendered}");
    assert!(rendered.contains("AuthFailed") && rendered.contains("DriverError"));
}

#[test]
fn rust_emitter_preserves_direct_and_nested_linear_ownership_without_cloning() {
    let programs = [
        r#"
fn main(unique data: Tensor) -> Int {
    return data.length
}
"#,
        r#"
fn main(unique data: Tensor) -> Int {
    let wrapped: Option[unique Tensor] = Option::Some(data)
    return match wrapped {
        Option::Some(item) => item.length,
        Option::None => 0
    }
}
"#,
        r#"
type Envelope[T] = Empty | Full(T)

fn main(unique data: Tensor) -> Int {
    let wrapped: Envelope[unique Tensor] = Envelope::Full(data)
    return match wrapped {
        Envelope::Full(item) => item.length,
        Envelope::Empty => 0
    }
}
"#,
    ];

    for src in programs {
        let tokens = lexer::tokenize(src).expect("tokenize");
        let ast = parser::Parser::new(tokens).parse_program().expect("parse");
        TypeChecker::new().check_program(&ast).expect("typecheck");

        let rust = nokymac::codegen::emit_rust_source(&ast)
            .expect("Rust emitter must preserve linear ownership via shared Perceus IR (#150)");
        assert!(rust.contains("NkTensor"), "missing NkTensor in:\n{rust}");
        assert!(
            !rust.contains("data.clone()") && !rust.contains("wrapped.clone()"),
            "must never clone linear values:\n{rust}"
        );
        assert!(
            !rust.contains("pub enum ErrorKind"),
            "ErrorKind must live solely in nokyma_rt.rs:\n{rust}"
        );
        assert!(
            !rust.contains("pub enum DriverError"),
            "DriverError must live solely in nokyma_rt.rs:\n{rust}"
        );
    }
}

#[test]
fn rust_emitter_still_accepts_programs_without_linear_ownership() {
    let src = r#"
fn main() -> Int {
    return 42
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");

    let rust = nokymac::codegen::emit_rust_source(&ast)
        .expect("non-linear programs should remain supported");
    assert!(rust.contains("fn nokyma_main() -> i64"));
}
