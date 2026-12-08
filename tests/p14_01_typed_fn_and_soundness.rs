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
