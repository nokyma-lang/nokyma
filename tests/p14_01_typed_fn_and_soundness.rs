use nokymac::frontend::{lexer, parser};
use nokymac::semantic::typecheck::TypeChecker;

fn check_src(src: &str) -> Result<(), String> {
    let tokens = lexer::tokenize(src).map_err(|(m, _)| m)?;
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|e| e.message)?;
    TypeChecker::new()
        .check_program(&ast)
        .map_err(|e| e.message)
}

#[test]
fn p14_01_closure_type_mismatch_and_return_type_rejected() {
    // 1. Passing wrong argument type to typed closure must fail (no Unknown wildcard)
    let bad_arg = r#"
fn main() -> Int {
    let inc = (x: Int) => x + 1
    return inc("not_an_int")
}
"#;
    let err = check_src(bad_arg).expect_err("must reject String passed to Fn(Int) -> Int");
    assert!(
        err.contains("Incompatibilidad de tipos"),
        "unexpected error: {}",
        err
    );

    // 2. Assigning closure returning String to Int variable must fail
    let bad_ret = r#"
fn main() -> Int {
    let greet = (name: String) => "hi " + name
    let n: Int = greet("world")
    return n
}
"#;
    let err2 = check_src(bad_ret).expect_err("must reject String return assigned to Int");
    assert!(
        err2.contains("Incompatibilidad de tipos"),
        "unexpected error: {}",
        err2
    );

    // 3. Wrong arity on closure call must fail
    let bad_arity = r#"
fn main() -> Int {
    let add = (a: Int, b: Int) => a + b
    return add(1)
}
"#;
    let err3 = check_src(bad_arity).expect_err("must reject wrong closure arity");
    assert!(err3.contains("argumentos"), "unexpected error: {}", err3);
}

#[test]
fn p14_01_closure_capturing_unique_value_is_rejected() {
    let bad_unique_capture = r#"
fn leak_tx(pg: PgCap) -> Int {
    let tx = pg_begin(pg)
    let bad = (x: Int) => {
        let _ = pg_commit(tx)
        return x
    }
    return bad(1)
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad_unique_capture)
        .expect_err("must reject multi-call closure capturing unique PgTx");
    assert!(
        err.contains("unique") || err.contains("linealidad"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn p14_01_closure_crossing_spawn_cannot_capture_borrow() {
    let bad_borrow_spawn = r#"
fn spawn_borrow(borrow s: String) -> Int {
    sync {
        spawn ((x: Int) => s.length + x)(1)
    }
    return 0
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad_borrow_spawn)
        .expect_err("must reject borrow captured inside lambda crossing spawn");
    assert!(
        err.contains("Share-Nothing") || err.contains("borrow"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn p14_01_eliding_generic_args_on_user_struct_is_rejected() {
    let bad_elision = r#"
struct Page[T] {
    item: T
}

fn take_raw(p: Page) -> Int {
    return 1
}

fn main() -> Int {
    let p: Page[Int] = Page { item: 42 }
    return take_raw(p)
}
"#;
    let err = check_src(bad_elision)
        .expect_err("must reject unifying Page[Int] with elided generic Page");
    assert!(
        err.contains("Incompatibilidad de tipos"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn p14_01_borrow_block_a_allows_scoped_read_only_use() {
    let valid = r#"
fn string_length(borrow s: String) -> Int {
    return s.length
}
fn main() -> Int { return 0 }
"#;
    check_src(valid).expect("a borrow parameter must remain usable within its call");
}

#[test]
fn p14_01_borrow_block_a_rejects_return_as_owned() {
    let bad = r#"
fn leak(borrow s: String) -> String {
    return s
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("must reject returning a borrowed value as owned");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_block_a_rejects_local_promotion() {
    let bad = r#"
fn promote(borrow s: String) -> Int {
    let owned: String = s
    return owned.length
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("must reject assigning a borrow to an owned binding");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_block_a_rejects_borrow_in_struct_field() {
    let bad = r#"
struct Holder {
    item: borrow String
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("must reject borrow in persistent struct storage");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_block_a_rejects_nested_borrow_in_generic_field() {
    let bad = r#"
struct Holder {
    items: List[borrow String]
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("must reject nested borrow in generic storage");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_block_a_rejects_borrow_in_adt_payload() {
    let bad = r#"
type BorrowedValue = Present(borrow String) | Missing
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("must reject borrow in persistent ADT payload");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_block_a_rejects_closure_capture() {
    let bad = r#"
fn make_reader(borrow s: String) -> Fn(Int) -> Int {
    return (x: Int) => s.length + x
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("must reject closure capturing a borrowed parameter");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_block_a_rejects_duplicate_parameter_qualifiers() {
    let bad = r#"
fn contradictory(borrow s: borrow String) -> Int {
    return s.length
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("must reject duplicate parameter qualifiers");
    assert!(
        err.contains("calificador") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_block_a_rejects_borrowed_interface_return() {
    let bad = r#"
interface BorrowLeak {
    fn leak() -> borrow String
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("must reject borrowed return in interface contract");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_block_a_allows_borrowed_container_parameter() {
    let valid = r#"
fn list_length(borrow items: List[String]) -> Int {
    return items.length
}
fn main() -> Int { return 0 }
"#;
    check_src(valid).expect("borrowing a container itself must remain valid");
}

#[test]
fn p14_01_borrow_block_a_rejects_borrow_nested_in_parameter_container() {
    let bad = r#"
fn retain_borrowed_items(items: List[borrow String]) -> Int {
    return items.length
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad)
        .expect_err("must reject a container parameter whose element type is borrowed");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_mut_allows_exclusive_call_and_preserves_owner() {
    let valid = r#"
fn mutate(borrow mut matrix: Matrix) {}
fn inspect(borrow matrix: Matrix) {}
fn use_again(unique matrix: Matrix) {
    mutate(matrix)
    inspect(matrix)
}
fn main() -> Int { return 0 }
"#;
    check_src(valid).expect("borrow mut is temporary and must not consume its owner");
}

#[test]
fn p14_01_borrow_mut_rejects_shared_to_mutable_upgrade() {
    let bad = r#"
fn mutate(borrow mut matrix: Matrix) {}
fn bad(borrow matrix: Matrix) { mutate(matrix) }
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("shared borrow cannot be upgraded to mutable");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_mut_rejects_aliasing_with_shared_and_mutable_loans() {
    let shared_alias = r#"
fn conflict(borrow mut first: Matrix, borrow second: Matrix) {}
fn bad(unique matrix: Matrix) { conflict(matrix, matrix) }
fn main() -> Int { return 0 }
"#;
    let err =
        check_src(shared_alias).expect_err("mutable and shared loans of one root must conflict");
    assert!(err.contains("ownership"), "unexpected error: {err}");
    let mutable_alias = r#"
fn conflict(borrow mut first: Matrix, borrow mut second: Matrix) {}
fn bad(unique matrix: Matrix) { conflict(matrix, matrix) }
fn main() -> Int { return 0 }
"#;
    let err = check_src(mutable_alias).expect_err("two mutable loans of one root must conflict");
    assert!(err.contains("ownership"), "unexpected error: {err}");
}

#[test]
fn p14_01_borrow_mut_supports_call_scoped_reborrow() {
    let valid = r#"
fn inspect(borrow value: Matrix) {}
fn mutate_child(borrow mut value: Matrix) { inspect(value) }
fn mutate_again(borrow mut value: Matrix) { mutate_child(value) }
fn main() -> Int { return 0 }
"#;
    check_src(valid).expect("a mutable parent may be temporarily reborrowed");
}

#[test]
fn p14_01_borrow_mut_cannot_escape_or_cross_concurrency() {
    let stored = r#"
struct Holder { value: borrow mut Matrix }
fn main() -> Int { return 0 }
"#;
    let err = check_src(stored).expect_err("mutable loans cannot be stored");
    assert!(
        err.contains("ownership") || err.contains("borrow"),
        "unexpected error: {err}"
    );
    let captured = r#"
fn matrix_length(borrow matrix: Matrix) -> Int { return 0 }
fn make_reader(borrow mut matrix: Matrix) -> Fn(Int) -> Int {
    return (x: Int) => matrix_length(matrix) + x
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(captured).expect_err("mutable loans cannot escape through closures");
    assert!(
        err.contains("ownership") || err.contains("borrow"),
        "unexpected error: {err}"
    );
    let spawned = r#"
fn matrix_length(borrow matrix: Matrix) -> Int { return 0 }
fn spawn_borrow(borrow mut matrix: Matrix) {
    sync { spawn ((x: Int) => matrix_length(matrix) + x)(1) }
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(spawned).expect_err("mutable loans cannot cross task boundaries");
    assert!(
        err.contains("borrow") || err.contains("Share-Nothing"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_mut_exclusivity_also_applies_to_value_places() {
    let bad = r#"
fn conflict(borrow mut first: Int, borrow mut second: Int) {}
fn bad() {
    let value = 7
    conflict(value, value)
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("mutable loans of the same scalar place must conflict");
    assert!(err.contains("ownership"), "unexpected error: {err}");
}

#[test]
fn p14_01_borrow_mut_cannot_be_returned_as_a_loan() {
    let bad = r#"
fn leak(borrow mut value: Matrix) -> borrow mut Matrix {
    return value
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(bad).expect_err("mutable loans cannot escape through function returns");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_mut_survives_ir_lowering_and_perceus() {
    use nokymac::ir::{IrType, lower::LoweringContext, perceus::PerceusPass};

    let source = r#"
fn inspect(value: borrow mut Matrix) {}
fn inspect_prefix(borrow mut value: Matrix) {}
fn main() -> Int { return 0 }
"#;
    let tokens = lexer::tokenize(source).expect("lex");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new()
        .check_program(&ast)
        .expect("static check");

    let mut ir = LoweringContext::new().lower_program(&ast);
    assert_eq!(
        ir.functions[0].params[0].ty,
        IrType::BorrowMut(Box::new(IrType::Named("Matrix".into())))
    );
    assert_eq!(
        ir.functions[1].params[0].qualifier,
        Some(nokymac::frontend::ast::LinearQualifier::MutableBorrow)
    );
    PerceusPass::transform_module(&mut ir);
    for function in &ir.functions[..2] {
        assert!(
            !function
                .body
                .iter()
                .any(|stmt| matches!(stmt, nokymac::ir::IrStmt::Drop(name) if name == "value")),
            "a borrowed parameter must never be dropped as an owned value"
        );
    }
}

#[test]
fn p14_01_generic_borrow_mut_preserves_exclusive_intent() {
    let valid = r#"
fn inspect[T](borrow mut value: T) {}
fn good(unique matrix: Matrix) {
    inspect(matrix)
    inspect(matrix)
}
fn main() -> Int { return 0 }
"#;
    check_src(valid).expect("generic mutable borrow may be reused after each call");

    let invalid = r#"
fn inspect[T](borrow mut value: T) {}
fn bad(borrow matrix: Matrix) { inspect(matrix) }
fn main() -> Int { return 0 }
"#;
    let err =
        check_src(invalid).expect_err("generic mutable borrow must not upgrade shared borrow");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_mut_is_preserved_in_type_formatting_and_ast_hash() {
    use nokymac::frontend::ast::{LinearQualifier, TypeExpr};

    let ty = TypeExpr::Simple {
        qualifier: Some(LinearQualifier::MutableBorrow),
        name: "Matrix".into(),
        generics: vec![],
    };
    assert_eq!(nokymac::i18n::type_to_string(&ty), "borrow mut Matrix");
    assert_eq!(
        nokymac::mcp::introspect::format_type_expr(&ty),
        "borrow mut Matrix"
    );

    let shared = r#"
fn inspect(value: borrow Matrix) {}
fn main() -> Int { return 0 }
"#;
    let mutable = r#"
fn inspect(value: borrow mut Matrix) {}
fn main() -> Int { return 0 }
"#;
    let shared_ast = parser::Parser::new(lexer::tokenize(shared).expect("lex"))
        .parse_program()
        .expect("parse");
    let mutable_ast = parser::Parser::new(lexer::tokenize(mutable).expect("lex"))
        .parse_program()
        .expect("parse");
    assert_ne!(
        nokymac::pkg::canonical_ast_sha256(&shared_ast),
        nokymac::pkg::canonical_ast_sha256(&mutable_ast),
        "the canonical AST hash must include the loan mutability contract"
    );
}

#[test]
fn p14_01_borrow_mut_cannot_cross_task_or_channel_boundaries() {
    let task = r#"
task process(value: borrow mut Matrix) {}
fn main() -> Int { return 0 }
"#;
    let err = check_src(task).expect_err("tasks cannot receive mutable loans");
    assert!(
        err.contains("Share-Nothing") || err.contains("borrow"),
        "unexpected error: {err}"
    );

    let channel = r#"
fn send_borrow(ch: Channel[Matrix], borrow mut matrix: Matrix) {
    send(ch, matrix)
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(channel).expect_err("mutable loans cannot be transferred into channels");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrow_mut_backend_contracts_are_preserved_or_fail_closed() {
    use nokymac::codegen::{emit_c11_program, emit_rust_source};
    use nokymac::ir::{lower::LoweringContext, perceus::PerceusPass};
    use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
    use nokymac::runtime::vm::{Value, VirtualMachine};

    let source = r#"
fn inspect(value: borrow mut Int) -> Int { return 7 }
fn main() -> Int { return inspect(5) }
"#;
    let tokens = lexer::tokenize(source).expect("lex");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new()
        .check_program(&ast)
        .expect("static check");

    let mut ir = LoweringContext::new().lower_program(&ast);
    PerceusPass::transform_module(&mut ir);

    let c_source = emit_c11_program(&ir).expect("C AOT emission must preserve borrow mut metadata");
    assert!(c_source.contains("inspect"));

    let main_ir = ir
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main IR function");
    let mut reference_vm = VirtualMachine::new(&ir);
    let reference_result = reference_vm
        .execute_function(main_ir, vec![])
        .expect("reference VM execution");
    assert!(matches!(reference_result, Value::Int(7)));

    let bytecode = BytecodeCompiler::compile_module(&ir).expect("bytecode compilation");
    let mut bytecode_vm = BytecodeVm::new(bytecode);
    let bytecode_result = bytecode_vm
        .execute_function("main", vec![])
        .expect("bytecode VM execution");
    assert!(matches!(bytecode_result, Value::Int(7)));

    let rust_source = emit_rust_source(&ast)
        .expect("Rust emitter must preserve borrow mut via shared Perceus IR (#150)");
    assert!(
        rust_source.contains("value: &mut i64"),
        "expected &mut i64 param in:\n{rust_source}"
    );
    assert!(
        rust_source.contains("inspect(&mut {"),
        "expected call-site &mut borrow in:\n{rust_source}"
    );
}

#[test]
fn p14_01_borrows_cannot_be_materialized_as_local_values() {
    let mutable = r#"
fn bad(borrow mut matrix: Matrix) {
    let alias = matrix
}
fn main() -> Int { return 0 }
"#;
    let err =
        check_src(mutable).expect_err("mutable loans cannot be duplicated into local bindings");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );

    let shared = r#"
fn bad(borrow matrix: Matrix) {
    let alias = matrix
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(shared)
        .expect_err("shared loans remain call-scoped and cannot be stored locally");
    assert!(
        err.contains("borrow") || err.contains("ownership"),
        "unexpected error: {err}"
    );
}

#[test]
fn p14_01_borrowed_identity_cannot_escape_through_projection_or_match() {
    let projection = r#"
struct Holder { item: Matrix, count: Int }
fn bad(borrow mut holder: Holder) {
    let alias = holder.item
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(projection)
        .expect_err("identity-bearing projections of a borrowed root cannot be stored locally");
    assert!(
        err.contains("ownership") || err.contains("borrow"),
        "unexpected error: {err}"
    );

    let matched = r#"
type Boxed = Item(Matrix)
fn bad(borrow mut boxed: Boxed) -> Int {
    return match boxed {
        Item(item) => 0
    }
}
fn main() -> Int { return 0 }
"#;
    let err =
        check_src(matched).expect_err("borrowed identity-bearing ADTs cannot be destructured");
    assert!(
        err.contains("ownership") || err.contains("borrow"),
        "unexpected error: {err}"
    );

    let scalar_match = r#"
fn inspect(borrow flag: Bool) -> Int {
    return match flag {
        true => 1,
        false => 0
    }
}
fn main() -> Int { return inspect(true) }
"#;
    check_src(scalar_match).expect("value-only borrowed matches remain safe");
}

#[test]
fn p14_01_borrowed_identity_cannot_be_promoted_or_returned() {
    let passed_to_owner = r#"
struct Holder { item: Matrix }
fn take(unique item: Matrix) {}
fn bad(borrow mut holder: Holder) {
    take(holder.item)
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(passed_to_owner)
        .expect_err("a borrowed projection cannot be promoted to unique ownership");
    assert!(
        err.contains("ownership") || err.contains("borrow"),
        "unexpected error: {err}"
    );

    let returned = r#"
struct Holder { item: Matrix }
fn leak(borrow mut holder: Holder) -> Matrix {
    return holder.item
}
fn main() -> Int { return 0 }
"#;
    let err = check_src(returned)
        .expect_err("an identity-bearing projection cannot escape through a return");
    assert!(
        err.contains("ownership") || err.contains("borrow") || err.contains("linealidad"),
        "unexpected error: {err}"
    );
}
