use nokymac::diagnostics::Diagnostic;
use nokymac::frontend::{lexer, parser};
use nokymac::i18n::{self, Lang};
use nokymac::mcp::introspect::inspect_program;
use nokymac::semantic::typecheck::TypeChecker;

fn check_err_diag(src: &str, lang: Lang) -> Diagnostic {
    let tokens = lexer::tokenize(src).expect("lex ok");
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let mut tc = TypeChecker::new();
    let err = tc.check_program(&ast).expect_err("expected type error");
    let classified = i18n::classify_static_error("typecheck", &err.message);
    let (code, args) = match classified {
        Some((c, a)) => (Some(c), a),
        None => (None, vec![]),
    };
    Diagnostic::error_localized(
        "typecheck",
        "diag.nk",
        code,
        &args,
        err.message,
        None,
        lang,
        Some(src),
        Some(&err.span),
    )
}

#[test]
fn p30_d6_nk1211_aliasing_and_nk1401_uniform_across_8_languages() {
    let aliasing_src = r#"
fn collide(borrow mut a: Matrix, borrow b: Matrix) -> Int { return 0 }
fn main(unique m: Matrix) -> Int {
    return collide(m, m)
}
"#;
    let non_exhaustive_src = r#"
type Color = Red | Green | Blue
fn label(c: Color) -> String {
    return match c {
        Color::Red => "r"
    }
}
"#;
    let borrow_upgrade_src = r#"
fn take_mut(borrow mut t: Tensor) -> Int { return t.length }
fn bad(borrow t: Tensor) -> Int { return take_mut(t) }
"#;
    let discard_linear_src = r#"
fn bad(unique reply: HttpReply) {
    let _ = reply
}
"#;

    let spanish_leak_markers = [
        "Conflicto de ownership",
        "faltan las variantes",
        "o un comodín",
        "Error de ownership:",
        "Error de linealidad",
        "no se puede",
    ];

    for (src, expected_code) in [
        (aliasing_src, "NK1211"),
        (non_exhaustive_src, "NK1401"),
        (borrow_upgrade_src, "NK1207"),
        (discard_linear_src, "NK1203"),
    ] {
        for lang in Lang::ALL {
            let d = check_err_diag(src, lang);
            assert_eq!(
                d.code.as_deref(),
                Some(expected_code),
                "code for {:?}",
                lang
            );
            assert!(
                d.help.is_some(),
                "help must be present for {} in {:?}",
                expected_code,
                lang
            );
            if lang == Lang::En {
                for leak in spanish_leak_markers {
                    assert!(
                        !d.message.contains(leak),
                        "Spanish leak '{}' found in --lang en diagnostic for {}: {}",
                        leak,
                        expected_code,
                        d.message
                    );
                }
            }
        }
    }
}

#[test]
fn p30_d2_inspect_emits_implicit_drops_for_linear_handles_and_omits_on_pure_modules() {
    let linear_src = r#"
fn leak_tx(pg: borrow PgCap) -> Int {
    let tx = pg_begin(pg)
    return 1
}
"#;
    let linear_ast = parser::Parser::new(lexer::tokenize(linear_src).unwrap())
        .parse_program()
        .unwrap();
    let linear_json = inspect_program("leak.nk", &linear_ast).to_json();
    assert!(
        linear_json.contains("\"implicit_drops\""),
        "expected implicit_drops in inspect output: {}",
        linear_json
    );
    assert!(
        linear_json.contains("PgTx"),
        "expected PgTx drop detail: {}",
        linear_json
    );
    assert!(
        linear_json.to_ascii_lowercase().contains("rollback"),
        "expected automatic rollback action: {}",
        linear_json
    );

    let pure_src = r#"
fn add(a: Int, b: Int) -> Int {
    return a + b
}
"#;
    let pure_ast = parser::Parser::new(lexer::tokenize(pure_src).unwrap())
        .parse_program()
        .unwrap();
    let pure_json = inspect_program("pure.nk", &pure_ast).to_json();
    assert!(
        !pure_json.contains("\"implicit_drops\""),
        "pure modules must omit implicit_drops to preserve context-overhead budget"
    );
}
