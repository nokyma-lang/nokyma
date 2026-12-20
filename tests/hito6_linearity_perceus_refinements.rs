use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::vm;
use nokymac::semantic::typecheck;

fn compile_and_run_with_stats(
    source: &str,
    args: Vec<vm::Value>,
) -> Result<(vm::Value, vm::MemoryStats), String> {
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
    let val = runtime.execute_function(main_fn, args)?;
    Ok((val, runtime.memory_stats().clone()))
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
fn test_linealidad_use_after_move_en_llamada_y_pipeline() {
    let double_consume = r#"
        fn consumir(unique t: Tensor) -> Int {
            return t.length
        }

        fn main(unique data: Tensor) -> Int {
            let a = consumir(data)
            let b = consumir(data)
            return a + b
        }
    "#;
    let err = typecheck_only(double_consume).expect_err("use-after-move debe fallar");
    assert!(
        err.contains("use-after-move"),
        "Mensaje inesperado: {}",
        err
    );

    let after_pipeline = r#"
        fn main(unique data: Tensor) -> Int {
            let res = data |> normalize
            return data.length + res.length
        }
    "#;
    let err2 =
        typecheck_only(after_pipeline).expect_err("uso tras pipeline consumidor debe fallar");
    assert!(
        err2.contains("use-after-move"),
        "Mensaje inesperado: {}",
        err2
    );
}

#[test]
fn test_linealidad_use_after_move_tras_spawn() {
    let source = r#"
        fn main(unique data: Tensor) -> Int {
            spawn data |> calculate_metrics
            return data.length
        }
    "#;
    let err = typecheck_only(source).expect_err("usar variable unique tras spawn debe fallar");
    assert!(
        err.contains("use-after-move"),
        "Mensaje inesperado: {}",
        err
    );
}

#[test]
fn test_linealidad_borrow_vs_unique() {
    let borrow_to_unique_call = r#"
        fn consumir(unique t: Tensor) -> Int {
            return t.length
        }

        fn main(borrow data: Tensor) -> Int {
            return consumir(data)
        }
    "#;
    let err = typecheck_only(borrow_to_unique_call)
        .expect_err("pasar borrow a parámetro unique debe fallar");
    assert!(err.contains("Error de linealidad"));

    let borrow_as_unique_return = r#"
        fn robar(borrow data: Tensor) -> unique Tensor {
            return data
        }
    "#;
    let err2 = typecheck_only(borrow_as_unique_return)
        .expect_err("devolver borrow como unique debe fallar");
    assert!(err2.contains("Error de linealidad"));

    // Prestar una variable unique (`borrow`) NO la consume, por lo que luego puede moverse
    let borrow_then_move = r#"
        fn observar(borrow t: Tensor) -> Int {
            return t.length
        }

        fn consumir(unique t: Tensor) -> Int {
            return t.length * 2
        }

        fn main(unique data: Tensor) -> Int {
            let a = observar(data)
            let b = consumir(data)
            return a + b
        }
    "#;
    let (val, _) = compile_and_run_with_stats(borrow_then_move, vec![vm::Value::Tensor(10)])
        .expect("borrow seguido de unique move debe ser válido");
    assert!(matches!(val, vm::Value::Int(30)));
}

#[test]
fn test_linealidad_while_y_guard_con_return_temprano() {
    let move_in_loop = r#"
        fn consumir(unique t: Tensor) -> Int {
            return t.length
        }

        fn main(unique data: Tensor) -> Int {
            let mut i = 0
            while i < 3 {
                let _x = consumir(data)
                i = i + 1
            }
            return i
        }
    "#;
    let err = typecheck_only(move_in_loop)
        .expect_err("consumir variable unique externa dentro de while debe fallar");
    assert!(err.contains("Error de linealidad"));

    // Patrón de guarda temprana: la rama `then` diverge (`return`), así que `data` sigue viva después del `if`
    let early_return_guard = r#"
        fn consumir(unique t: Tensor) -> Int {
            return t.length
        }

        fn ejecutar(unique data: Tensor, abortar: Bool) -> Int {
            if abortar {
                let c = consumir(data)
                return c + 1
            }
            return consumir(data) * 2
        }

        fn main(unique data: Tensor) -> Int {
            return ejecutar(data, false)
        }
    "#;
    let (val, _) = compile_and_run_with_stats(early_return_guard, vec![vm::Value::Tensor(15)])
        .expect("guarda con return temprano debe mantener linealidad válida");
    assert!(matches!(val, vm::Value::Int(30)));
}

#[test]
fn test_perceus_emite_dup_en_lecturas_compartidas() {
    let source = r#"
        fn main() -> Int {
            let x = 10
            let y = x + x
            return y
        }
    "#;

    let (val, stats) = compile_and_run_with_stats(source, vec![]).expect("ejecución ok");
    assert!(matches!(val, vm::Value::Int(20)));
    assert!(stats.dups >= 1, "Perceus debe emitir Dup al compartir 'x'");
    assert!(
        stats.duped_vars.iter().any(|v| v == "x"),
        "Dup debe registrarse para 'x', encontrado: {:?}",
        stats.duped_vars
    );
    assert!(stats.moves >= 1, "El último uso debe traducirse a Move");
}

#[test]
fn test_perceus_drop_automatico_en_rama_early_return_y_parametro_no_usado() {
    // 1. Patrón rollback automático: `tx` solo se usa tras el `if`; si la rama `then` retorna antes,
    //    Perceus inyecta `Drop(tx)` automáticamente al entrar en `then`.
    let rollback_true = r#"
        fn main() -> Int {
            let tx = 777
            let abortar = true
            if abortar {
                return 0
            }
            return tx
        }
    "#;
    let (val1, stats1) = compile_and_run_with_stats(rollback_true, vec![]).expect("rollback ok");
    assert!(matches!(val1, vm::Value::Int(0)));
    assert!(
        stats1.dropped_vars.iter().any(|v| v == "tx"),
        "Perceus debe inyectar Drop('tx') en la rama de salida temprana, drops: {:?}",
        stats1.dropped_vars
    );

    let rollback_false = r#"
        fn main() -> Int {
            let tx = 777
            let abortar = false
            if abortar {
                return 0
            }
            return tx
        }
    "#;
    let (val2, stats2) = compile_and_run_with_stats(rollback_false, vec![]).expect("commit ok");
    assert!(matches!(val2, vm::Value::Int(777)));
    assert!(
        !stats2.dropped_vars.iter().any(|v| v == "tx"),
        "En la rama normal 'tx' se mueve, no debe dropearse: {:?}",
        stats2.dropped_vars
    );

    // 2. Parámetro propio no utilizado debe dropearse automáticamente al inicio de la función
    let unused_param = r#"
        fn main(unique tx: Tensor) -> Int {
            return 42
        }
    "#;
    let (val3, stats3) =
        compile_and_run_with_stats(unused_param, vec![vm::Value::Tensor(99)]).expect("ok");
    assert!(matches!(val3, vm::Value::Int(42)));
    assert!(
        stats3.dropped_vars.iter().any(|v| v == "tx"),
        "Parámetro unique sin usar debe liberar memoria con Drop('tx'): {:?}",
        stats3.dropped_vars
    );
}

#[test]
fn test_tipos_refinados_en_let_param_return_y_reasignacion() {
    let valid = r#"
        type PositiveInt = Int where value > 0
        type NonEmptyString = String where value.length > 0

        fn doble(n: PositiveInt) -> PositiveInt {
            return n * 2
        }

        fn main() -> Int {
            let etiqueta: NonEmptyString = "ok"
            let mut x: PositiveInt = 5
            x = doble(x)
            return x + etiqueta.length
        }
    "#;
    let (val, _) = compile_and_run_with_stats(valid, vec![]).expect("refinamientos válidos ok");
    assert!(matches!(val, vm::Value::Int(12)));

    // 1. Violación en `let`
    let bad_let = r#"
        type PositiveInt = Int where value > 0
        fn main() -> Int {
            let x: PositiveInt = 0
            return x
        }
    "#;
    let err1 = compile_and_run_with_stats(bad_let, vec![]).expect_err("let inválido debe fallar");
    assert!(err1.contains("VIOLACIÓN DE CONTRATO") && err1.contains("PositiveInt"));

    // 2. Violación en parámetro
    let bad_param = r#"
        type PositiveInt = Int where value > 0
        fn doble(n: PositiveInt) -> Int { return n * 2 }
        fn main() -> Int { return doble(-4) }
    "#;
    let err2 =
        compile_and_run_with_stats(bad_param, vec![]).expect_err("param inválido debe fallar");
    assert!(err2.contains("VIOLACIÓN DE CONTRATO") && err2.contains("PositiveInt"));

    // 3. Violación en tipo de retorno
    let bad_ret = r#"
        type PositiveInt = Int where value > 0
        fn restar(n: Int) -> PositiveInt { return n - 100 }
        fn main() -> Int { return restar(10) }
    "#;
    let err3 =
        compile_and_run_with_stats(bad_ret, vec![]).expect_err("retorno inválido debe fallar");
    assert!(err3.contains("VIOLACIÓN DE CONTRATO") && err3.contains("PositiveInt"));

    // 4. Violación al reasignar `let mut`
    let bad_assign = r#"
        type PositiveInt = Int where value > 0
        fn main() -> Int {
            let mut x: PositiveInt = 5
            x = -2
            return x
        }
    "#;
    let err4 = compile_and_run_with_stats(bad_assign, vec![])
        .expect_err("reasignación inválida debe fallar");
    assert!(err4.contains("VIOLACIÓN DE CONTRATO") && err4.contains("PositiveInt"));

    // 5. Violación en NonEmptyString
    let bad_str = r#"
        type NonEmptyString = String where value.length > 0
        fn main() -> Int {
            let s: NonEmptyString = ""
            return s.length
        }
    "#;
    let err5 = compile_and_run_with_stats(bad_str, vec![]).expect_err("string vacío debe fallar");
    assert!(err5.contains("VIOLACIÓN DE CONTRATO") && err5.contains("NonEmptyString"));
}

#[test]
fn test_tipo_refinado_con_predicado_no_bool_falla_en_compilacion() {
    let source = r#"
        type Malo = Int where value + 1
        fn main() -> Int { return 1 }
    "#;
    assert!(
        typecheck_only(source).is_err(),
        "Predicado `where` que no evalúa a Bool debe fallar en TypeChecker"
    );
}

#[test]
fn test_generic_adt_payload_linearity_moves_container_and_payload() {
    let valid = r#"
        fn main(unique data: Tensor) -> Int {
            let wrapped: Option[unique Tensor] = Option::Some(data)
            return match wrapped {
                Option::Some(item) => item.length,
                Option::None => 0
            }
        }
    "#;
    let err = typecheck_only(valid);
    assert!(
        err.is_ok(),
        "moving a linear payload through Option should work: {:?}",
        err
    );

    let reuse_container = r#"
        fn main(unique data: Tensor) -> Int {
            let wrapped: Option[unique Tensor] = Option::Some(data)
            let first = match wrapped {
                Option::Some(item) => item.length,
                Option::None => 0
            }
            return first + match wrapped {
                Option::Some(item) => item.length,
                Option::None => 0
            }
        }
    "#;
    let err = typecheck_only(reuse_container)
        .expect_err("matching an ADT that owns a unique payload must consume the container");
    assert!(
        err.contains("use-after-move"),
        "unexpected diagnostic: {}",
        err
    );
}

#[test]
fn test_generic_option_unique_payload_executes_through_move_match() {
    let source = r#"
        fn consume(unique item: Tensor) -> Int {
            return item.length
        }

        fn main(unique data: Tensor) -> Int {
            let wrapped: Option[unique Tensor] = Option::Some(data)
            return match wrapped {
                Option::Some(item) => consume(item),
                Option::None => 0
            }
        }
    "#;
    let (value, stats) = compile_and_run_with_stats(source, vec![vm::Value::Tensor(42)])
        .expect("Option payload should move into the selected match arm");
    assert!(matches!(value, vm::Value::Int(42)));
    assert!(stats.moves >= 1, "the ownership path should record a move");
}

#[test]
fn test_result_generic_unique_payload_is_linear_through_match() {
    let source = r#"
        fn main(unique data: Tensor) -> Int {
            let wrapped: Result[unique Tensor, String] = Result::Ok(data)
            return match wrapped {
                Result::Ok(item) => item.length,
                Result::Err(_) => 0
            }
        }
    "#;
    assert!(
        typecheck_only(source).is_ok(),
        "Result must transfer ownership of its unique payload through pattern matching"
    );
}

#[test]
fn test_generic_adt_unique_payload_cannot_be_reused_after_extraction() {
    let source = r#"
        fn consume(unique item: Tensor) -> Int {
            return item.length
        }

        fn main(unique data: Tensor) -> Int {
            let wrapped: Option[unique Tensor] = Option::Some(data)
            return match wrapped {
                Option::Some(item) => consume(item) + consume(item),
                Option::None => 0
            }
        }
    "#;
    let err = typecheck_only(source)
        .expect_err("a unique payload extracted from an ADT must not be reused");
    assert!(
        err.contains("use-after-move"),
        "unexpected diagnostic: {}",
        err
    );
}

#[test]
fn test_try_consumes_result_with_generic_unique_payload() {
    let valid = r#"
        fn unwrap(unique wrapped: Result[unique Tensor, String]) -> Result[Int, String] {
            let item = wrapped?
            return Result::Ok(item.length)
        }
    "#;
    assert!(
        typecheck_only(valid).is_ok(),
        "the '?' operator should transfer the unique success payload"
    );

    let reuse = r#"
        fn unwrap(unique wrapped: Result[unique Tensor, String]) -> Result[Int, String] {
            let item = wrapped?
            let again = wrapped?
            return Result::Ok(item.length + again.length)
        }
    "#;
    let err = typecheck_only(reuse).expect_err("'?' must consume its linear Result operand");
    assert!(
        err.contains("use-after-move"),
        "unexpected diagnostic: {}",
        err
    );
}
