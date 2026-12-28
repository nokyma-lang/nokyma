use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::vm;
use nokymac::semantic::typecheck;

fn compile_and_run_main(source: &str) -> Result<vm::Value, String> {
    let tokens = lexer::tokenize(source).map_err(|(msg, _)| msg)?;
    let program = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|e| e.message)?;

    typecheck::TypeChecker::new()
        .check_program(&program)
        .map_err(|e| e.message)?;

    let mut ir = lower::LoweringContext::new().lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .ok_or("No se encontró la función 'main'")?;

    let mut runtime = vm::VirtualMachine::new(&ir);
    runtime.execute_function(main_fn, vec![])
}

fn typecheck_only(source: &str) -> Result<(), String> {
    let tokens = lexer::tokenize(source).map_err(|(msg, _)| msg)?;
    let program = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|e| e.message)?;
    typecheck::TypeChecker::new()
        .check_program(&program)
        .map_err(|e| e.message)
}

#[test]
fn test_operador_modulo_percent_y_precedencia() {
    let source = r#"
        fn main() -> Int {
            let resto = 17 % 5
            let combinado = 10 + 17 % 5 * 3
            if resto == 2 {
                return combinado
            }
            return 0
        }
    "#;

    let res = compile_and_run_main(source).expect("modulo ok");
    // 10 + ((17 % 5) * 3) = 10 + (2 * 3) = 16
    assert!(matches!(res, vm::Value::Int(16)));

    let invalid_float_mod = r#"
        fn main() -> Float {
            return 5.5 % 2.0
        }
    "#;
    assert!(
        typecheck_only(invalid_float_mod).is_err(),
        "El operador '%' no debe permitirse sobre Float"
    );
}

#[test]
fn test_operaciones_float_completas() {
    let source = r#"
        fn main() -> Float {
            let a = 10.5
            let b = 2.5
            let suma = a + b       // 13.0
            let resta = suma - 3.0 // 10.0
            let prod = resta * 1.5 // 15.0
            let div = prod / 3.0   // 5.0

            if div >= 5.0 and div < 5.1 and -div == -5.0 {
                return div
            }
            return 0.0
        }
    "#;

    let res = compile_and_run_main(source).expect("float ops ok");
    if let vm::Value::Float(val) = res {
        assert!((val - 5.0).abs() < 1e-9, "Esperado 5.0, obtenido {}", val);
    } else {
        panic!("Se esperaba Value::Float");
    }

    let div_zero = r#"
        fn main() -> Float {
            return 1.0 / 0.0
        }
    "#;
    let err = compile_and_run_main(div_zero).expect_err("división por cero Float debe fallar");
    assert!(err.contains("División por cero"));
}

#[test]
fn test_operaciones_string_y_length() {
    let source = r#"
        fn main() -> Int {
            let saludo = "Hola " + "Nokyma"
            let palabra = "acción"
            if saludo == "Hola Nokyma" and saludo != "Otro" {
                return saludo.length + palabra.length
            }
            return 0
        }
    "#;

    let res = compile_and_run_main(source).expect("string ops ok");
    // "Hola Nokyma".length (11) + "acción".length (6) = 17
    assert!(matches!(res, vm::Value::Int(17)));

    let invalid_sub = r#"
        fn main() -> String {
            return "a" - "b"
        }
    "#;
    assert!(
        typecheck_only(invalid_sub).is_err(),
        "Resta sobre String debe ser rechazada en TypeChecker"
    );
}

#[test]
fn test_while_con_break_y_continue_y_perceus() {
    let source = r#"
        fn main() -> Int {
            let limite = 20
            let mut i = 0
            let mut suma = 0

            while i < limite {
                i = i + 1
                if i % 3 == 0 {
                    continue
                }
                if i == 8 {
                    break
                }
                suma = suma + i
            }

            return suma
        }
    "#;

    let res = compile_and_run_main(source).expect("while con break/continue ok");
    // Suma de 1..7 excluyendo múltiplos de 3 (3 y 6): 1 + 2 + 4 + 5 + 7 = 19
    assert!(matches!(res, vm::Value::Int(19)));
}

#[test]
fn test_break_y_continue_fuera_de_bucle_fallan_typecheck() {
    let bad_break = r#"
        fn main() {
            break
        }
    "#;
    let err_b = typecheck_only(bad_break).expect_err("break fuera de bucle debe fallar");
    assert!(err_b.contains("Error de control de flujo"));

    let bad_continue = r#"
        fn main() {
            if true {
                continue
            }
        }
    "#;
    let err_c = typecheck_only(bad_continue).expect_err("continue fuera de bucle debe fallar");
    assert!(err_c.contains("Error de control de flujo"));
}

#[test]
fn test_else_if_encadenado_como_expresion() {
    let source = r#"
        fn clasificar(nota: Int) -> String {
            let grado = if nota >= 90 {
                "A"
            } else if nota >= 70 {
                "B"
            } else if nota >= 50 {
                "C"
            } else {
                "F"
            }
            return grado
        }

        fn main() -> String {
            return clasificar(95) + clasificar(75) + clasificar(55) + clasificar(20)
        }
    "#;

    let res = compile_and_run_main(source).expect("else if encadenado ok");
    assert!(matches!(res, vm::Value::String(ref s) if s.as_str() == "ABCF"));
}

#[test]
fn test_if_else_ramas_incompatibles_falla_y_divergencia_pasa() {
    let mismatched = r#"
        fn main(flag: Bool) -> Int {
            let x = if flag {
                10
            } else {
                "texto"
            }
            return x
        }
    "#;
    assert!(
        typecheck_only(mismatched).is_err(),
        "Ramas if/else de distinto tipo deben fallar en TypeChecker"
    );

    let diverging_branch = r#"
        fn probar(flag: Bool) -> Int {
            let x = if flag {
                return 100
            } else {
                25
            }
            return x + 1
        }

        fn main() -> Int {
            return probar(true) + probar(false)
        }
    "#;
    let res = compile_and_run_main(diverging_branch).expect("rama divergente ok");
    // probar(true) = 100, probar(false) = 26 -> 126
    assert!(matches!(res, vm::Value::Int(126)));
}

#[test]
fn test_contratos_requires_y_ensures_validados_en_compilacion() {
    let non_bool_requires = r#"
        fn f(x: Int) -> Int
            requires x
        {
            return x
        }
    "#;
    assert!(
        typecheck_only(non_bool_requires).is_err(),
        "requires con expresión Int debe fallar en TypeChecker"
    );

    let invalid_ensures_tensor = r#"
        fn f(unique data: Tensor) -> unique Tensor
            ensures result > 0
        {
            return data
        }
    "#;
    assert!(
        typecheck_only(invalid_ensures_tensor).is_err(),
        "ensures comparando Tensor > Int debe fallar en TypeChecker"
    );

    let unknown_var_requires = r#"
        fn f(x: Int) -> Int
            requires fantasma > 0
        {
            return x
        }
    "#;
    assert!(
        typecheck_only(unknown_var_requires).is_err(),
        "requires con variable inexistente debe fallar en TypeChecker"
    );
}

#[test]
fn test_ensures_cubre_return_temprano_y_expresion_implicita() {
    // 1. Return temprano que viola ensures debe abortar en la VM
    let early_return_violation = r#"
        fn buscar(objetivo: Int) -> Int
            ensures result >= 0
        {
            let mut i = 0
            while i < 5 {
                if i == objetivo {
                    return -42
                }
                i = i + 1
            }
            return 10
        }

        fn main() -> Int {
            return buscar(2)
        }
    "#;
    let err = compile_and_run_main(early_return_violation)
        .expect_err("ensures debe atrapar un return temprano negativo");
    assert!(err.contains("VIOLACIÓN DE CONTRATO"));

    // 2. Expresión implícita final (sin 'return') también pasa por ensures
    let implicit_valid = r#"
        fn doble(x: Int) -> Int
            requires x > 0
            ensures result >= 2
        {
            x * 2
        }

        fn main() -> Int {
            doble(5)
        }
    "#;
    let ok = compile_and_run_main(implicit_valid).expect("expresión implícita con ensures ok");
    assert!(matches!(ok, vm::Value::Int(10)));

    let implicit_invalid = r#"
        fn doble_malo(x: Int) -> Int
            ensures result > 100
        {
            x * 2
        }

        fn main() -> Int {
            doble_malo(5)
        }
    "#;
    let err2 = compile_and_run_main(implicit_invalid)
        .expect_err("ensures en expresión implícita violada debe fallar");
    assert!(err2.contains("VIOLACIÓN DE CONTRATO"));
}
