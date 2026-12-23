use nokymac::diagnostics::{Diagnostic, apply_suggested_fix};
use nokymac::frontend::{lexer, parser};
use nokymac::i18n::{Lang, classify_static_error};
use nokymac::semantic::typecheck::TypeChecker;

fn check_and_patch(src: &str, expected_code: &str) -> (Diagnostic, String) {
    let tokens = lexer::tokenize(src).expect("should lex");
    let prog = parser::Parser::new(tokens)
        .parse_program()
        .expect("should parse");
    let mut checker = TypeChecker::new();
    let err = checker
        .check_program(&prog)
        .expect_err("broken program should fail typecheck");
    let (code, args) = match classify_static_error("typecheck", &err.message) {
        Some((c, a)) => (Some(c), a),
        None => (None, vec![]),
    };
    assert_eq!(
        code,
        Some(expected_code),
        "unexpected diagnostic code for '{}'",
        err.message
    );
    let diag = Diagnostic::error_localized(
        "typecheck",
        "broken.nk",
        code,
        &args,
        err.message,
        None,
        Lang::En,
        Some(src),
        Some(&err.span),
    );
    let fix = diag
        .suggested_fix
        .as_ref()
        .unwrap_or_else(|| panic!("expected suggested_fix for:\n{}\n{}", src, diag.to_json()));
    let patched = apply_suggested_fix(src, fix).expect("apply_suggested_fix must succeed");
    let tokens2 = lexer::tokenize(&patched).expect("patched source should lex");
    let prog2 = parser::Parser::new(tokens2)
        .parse_program()
        .expect("patched source should parse");
    let mut checker2 = TypeChecker::new();
    checker2.check_program(&prog2).unwrap_or_else(|e| {
        panic!(
            "patched source failed typecheck: {}\nOriginal:\n{}\nPatched:\n{}\nFix: {:?}",
            e.message, src, patched, fix
        )
    });
    (diag, patched)
}

#[test]
fn test_machine_applicable_fixits_make_broken_programs_compile_cleanly() {
    // 1. Immutability (NK1205) with shadowing/earlier binding in another fn
    let immut_src = r#"fn helper() -> Int {
    let counter = 10
    return counter
}
fn main() -> Int {
    let counter = 1
    counter = 2
    return counter
}
"#;
    let (d1, p1) = check_and_patch(immut_src, "NK1205");
    assert!(p1.contains("fn main() -> Int {\n    let mut counter = 1"));
    assert!(d1.format_human().contains("= fix (machine_applicable):"));
    assert!(
        d1.to_json()
            .contains("\"applicability\":\"machine_applicable\"")
    );

    // 2. NK1001: expecting String, got Int (let RHS extraction)
    let str_src = r#"fn main() -> String {
    let msg: String = 42
    return msg
}
"#;
    let (_, p2) = check_and_patch(str_src, "NK1001");
    assert!(p2.contains("let msg: String = to_string(42)"));

    // 3. NK1001: expecting Float, got Int (return RHS extraction)
    let float_src = r#"fn ratio() -> Float {
    return 7
}
"#;
    let (_, p3) = check_and_patch(float_src, "NK1001");
    assert!(p3.contains("return to_float(7)"));

    // 4. NK1001: expecting Int, got Float
    let int_src = r#"fn whole() -> Int {
    let n: Int = 3.5
    return n
}
"#;
    let (_, p4) = check_and_patch(int_src, "NK1001");
    assert!(p4.contains("let n: Int = to_int(3.5)"));

    // 5. NK1002: unknown variable typo (Levenshtein distance 1)
    let var_typo = r#"fn main() -> Int {
    let counter = 5
    return couter
}
"#;
    let (d5, p5) = check_and_patch(var_typo, "NK1002");
    assert!(p5.contains("return counter"));
    assert!(
        d5.to_json()
            .contains("\"applicability\":\"machine_applicable\"")
    );

    // 6. NK1003: unknown function typo (Levenshtein distance 1)
    let fn_typo = r#"fn double_val(x: Int) -> Int {
    return x * 2
}
fn main() -> Int {
    return doble_val(21)
}
"#;
    let (_, p6) = check_and_patch(fn_typo, "NK1003");
    assert!(p6.contains("return double_val(21)"));
}
