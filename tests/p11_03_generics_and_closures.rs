use nokymac::fmt::format_source;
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
    let tree_res = tree_vm
        .execute_function(main_fn, vec![])
        .expect("tree VM run");

    let compiled = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    let mut bc_vm = BytecodeVm::new(compiled);
    let bc_res = bc_vm
        .execute_function("main", vec![])
        .expect("bytecode VM run");

    assert_eq!(format!("{:?}", tree_res), format!("{:?}", bc_res));
    bc_res
}

#[test]
fn p11_03_generic_structs_enums_and_functions() {
    let src = r#"
struct Page[T] {
    items: List[T],
    total: Int
}

type ApiResult[T, E] = Ok(T) | Err(E)

fn first_or[T](xs: List[T], fallback: T) -> T {
    if xs.length == 0 {
        return fallback
    }
    return xs[0]
}

fn unwrap_or[T, E](res: ApiResult[T, E], fallback: T) -> T {
    return match res {
        Ok(v) => v,
        Err(_) => fallback
    }
}

fn main() -> Int {
    let p: Page[Int] = Page { items: [40, 2], total: 2 }
    let a = first_or(p.items, 0)
    let ok_res: ApiResult[Int, String] = ApiResult::Ok(2)
    let err_res: ApiResult[Int, String] = ApiResult::Err("boom")
    let b = unwrap_or(ok_res, 0)
    let c = unwrap_or(err_res, 0)
    return a + b + c
}
"#;
    assert!(matches!(run_both_vms(src), Value::Int(42)));
}

#[test]
fn p11_03_generic_type_mismatch_is_rejected_statically() {
    let bad_src = r#"
fn first_or[T](xs: List[T], fallback: T) -> T {
    if xs.length == 0 {
        return fallback
    }
    return xs[0]
}

fn main() -> Int {
    return first_or([1, 2, 3], "wrong_type")
}
"#;
    let tokens = lexer::tokenize(bad_src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    let err = TypeChecker::new()
        .check_program(&ast)
        .expect_err("generic mismatch must fail typecheck");
    assert!(
        err.message.contains("Int") && err.message.contains("String"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn p11_03_closures_with_lexical_captures_and_higher_order_generics() {
    let src = r#"
fn list_map[A, B](xs: List[A], f: Fn(A) -> B) -> List[B] {
    let mut out: List[B] = []
    let mut i = 0
    while i < xs.length {
        out.push(f(xs[i]))
        i = i + 1
    }
    return out
}

fn list_filter[T](xs: List[T], pred: Fn(T) -> Bool) -> List[T] {
    let mut out: List[T] = []
    let mut i = 0
    while i < xs.length {
        if pred(xs[i]) {
            out.push(xs[i])
        }
        i = i + 1
    }
    return out
}

fn main() -> Int {
    let base = 10
    let add_base = (x: Int) => x + base
    let mapped: List[Int] = list_map([1, 2, 3, 4], add_base)
    let min_val = 12
    let filtered: List[Int] = list_filter(mapped, (v: Int) => v >= min_val)
    // mapped = [11, 12, 13, 14] -> filtered = [12, 13, 14] -> sum = 39 + 3 = 42
    return filtered[0] + filtered[1] + filtered[2] + filtered.length
}
"#;
    assert!(matches!(run_both_vms(src), Value::Int(42)));
}

#[test]
fn p11_03_formatter_preserves_generics_and_lambdas_idempotently() {
    let src = r#"struct Box[T] { value: T }
type Maybe[T] = Some(T) | None
fn apply[T](x: T, f: Fn(T) -> T) -> T {
    let g = (v: T) => f(v)
    return g(x)
}
"#;
    let fmt1 = format_source(src).expect("format 1");
    let fmt2 = format_source(&fmt1).expect("format 2");
    assert_eq!(fmt1, fmt2, "formatter must be idempotent");
    assert!(fmt1.contains("struct Box[T]"));
    assert!(fmt1.contains("type Maybe[T] = Some(T) | None"));
    assert!(fmt1.contains("fn apply[T](x: T, f: Fn(T) -> T) -> T"));
    assert!(fmt1.contains("(v: T) => f(v)"));
}
