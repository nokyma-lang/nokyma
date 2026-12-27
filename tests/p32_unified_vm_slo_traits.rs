//! Phase 32 (`#179`–`#181`) integration tests:
//! - `#179`: Unified fast BytecodeVm with fused superinstructions (`IncLocal`, `JumpIfLocalGeInt`, `JumpIfLocalGeLocal`) & retired `--ir` CLI path
//! - `#180`: Full-stack HTTP + `json_decode[T]` + transactional storage Gate E benchmark smoke check
//! - `#181`: Generic trait constraints (`Eq`, `Ord`, `Hash`) on user-defined generic functions

use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm, OpCode};
use nokymac::runtime::vm::Value;
use nokymac::semantic::typecheck::TypeChecker;

fn run_ok(src: &str) -> Value {
    let tokens = lexer::tokenize(src).expect("lex");
    let prog = parser::Parser::new(tokens).parse_program().expect("parse");
    let mut tc = TypeChecker::new();
    tc.check_program(&prog).expect("typecheck");
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&prog);
    perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("bytecode");
    let mut vm = BytecodeVm::new(compiled);
    vm.execute_function("main", vec![]).expect("exec")
}

fn typecheck_result(src: &str) -> Result<(), String> {
    let tokens = lexer::tokenize(src).map_err(|e| format!("{:?}", e))?;
    let prog = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|e| e.message)?;
    let mut tc = TypeChecker::new();
    tc.check_program(&prog).map_err(|e| e.message)
}

#[test]
fn p32_179_peephole_superinstructions_emit_and_execute_identically() {
    let src = r#"
fn sum_loop(n: Int) -> Int {
    let mut i = 0
    let mut acc = 0
    while i < n {
        acc = acc + i
        i = i + 1
    }
    return acc
}

fn main() -> Int {
    return sum_loop(1000)
}
"#;
    let tokens = lexer::tokenize(src).unwrap();
    let prog = parser::Parser::new(tokens).parse_program().unwrap();
    let mut tc = TypeChecker::new();
    tc.check_program(&prog).unwrap();
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&prog);
    perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).unwrap();

    let sum_fn = compiled.functions.get("sum_loop").unwrap();
    assert!(
        sum_fn
            .code
            .iter()
            .any(|op| matches!(op, OpCode::IncLocal(_, 1))),
        "expected IncLocal superinstruction in hot loop: {:?}",
        sum_fn.code
    );
    assert!(
        sum_fn
            .code
            .iter()
            .any(|op| matches!(op, OpCode::JumpIfLocalGeLocal(_, _, _))),
        "expected JumpIfLocalGeLocal superinstruction in hot loop: {:?}",
        sum_fn.code
    );

    let mut vm = BytecodeVm::new(compiled);
    assert!(matches!(
        vm.execute_function("main", vec![]).unwrap(),
        Value::Int(499500)
    ));
}

#[test]
fn p32_181_generic_ord_eq_hash_bounds_polymorphic_algorithms() {
    let src = r#"
fn min_of[T: Ord](a: T, b: T) -> T {
    if a < b {
        return a
    }
    return b
}

fn contains_eq[T: Eq](xs: List[T], needle: T) -> Bool {
    let mut i = 0
    while i < xs.length {
        if xs[i] == needle {
            return true
        }
        i = i + 1
    }
    return false
}

fn fingerprint[T: Eq + Hash](a: T, b: T) -> Int {
    if a == b {
        return hash(a)
    }
    return hash(a) + hash(b)
}

fn main() -> Int {
    let m_int = min_of(42, 17)
    let m_str = min_of("zebra", "alpha")
    assert(m_int == 17, "Ord Int")
    assert(m_str == "alpha", "Ord String")
    assert(contains_eq(["cat", "dog"], "dog"), "Eq String")
    let h1 = fingerprint("nokyma", "nokyma")
    let h2 = hash("nokyma")
    assert(h1 == h2, "Hash deterministic")
    return m_int
}
"#;
    assert!(matches!(run_ok(src), Value::Int(17)));
}

#[test]
fn p32_181_rejects_missing_ord_or_hash_bound_at_compile_time() {
    // 1. Using `<` on unconstrained generic T must fail
    let missing_in_body = r#"
fn bad_min[T](a: T, b: T) -> T {
    if a < b { return a }
    return b
}
"#;
    assert!(
        typecheck_result(missing_in_body).is_err(),
        "unconstrained generic T must not allow '<'"
    );

    // 2. Calling [T: Ord] with a struct that does not implement Ord must fail
    let missing_at_callsite = r#"
struct OpaqueBox {
    tag: String
}

fn min_of[T: Ord](a: T, b: T) -> T {
    if a < b { return a }
    return b
}

fn main() -> Int {
    let x = OpaqueBox { tag: "a" }
    let y = OpaqueBox { tag: "b" }
    let _z = min_of(x, y)
    return 0
}
"#;
    let err = typecheck_result(missing_at_callsite).unwrap_err();
    assert!(
        err.contains("Ord"),
        "expected unsatisfied Ord trait bound error, got: {}",
        err
    );
}
