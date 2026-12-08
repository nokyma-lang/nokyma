use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::vm;
use nokymac::semantic::typecheck;

/// Helper que lanza el pipeline completo de Nokyma para los tests
fn run_nokyma(source: &str, input_tensor: i64) -> Result<vm::Value, String> {
    // 1. Lexer & Parser
    let tokens = lexer::tokenize(source).map_err(|(msg, _)| msg)?;
    let mut parser = parser::Parser::new(tokens);
    let ast = parser.parse_program().map_err(|e| e.message)?;

    // 2. Type Checker
    let mut checker = typecheck::TypeChecker::new();
    checker.check_program(&ast).map_err(|e| e.message)?;

    // 3. Lowering
    let mut lowerer = lower::LoweringContext::new();
    let mut ir_module = lowerer.lower_program(&ast);

    // 4. Perceus Memory Pass
    perceus::PerceusPass::transform_module(&mut ir_module);

    // 5. Virtual Machine Execution
    let mut runtime = vm::VirtualMachine::new(&ir_module);
    let main_func = ir_module
        .functions
        .iter()
        .find(|f| f.name == "process")
        .ok_or("No se encontró la función 'process'")?;

    runtime.execute_function(main_func, vec![vm::Value::Tensor(input_tensor)])
}

#[test]
fn test_camino_feliz_ejecucion_matematica() {
    let code = r#"
        fn process(unique data: Tensor) -> unique Tensor
            requires data.length > 0
        {
            let res = data |> normalize |> compute(42)
            return res
        }
    "#;

    // Ejecutamos con un Tensor válido (100)
    let result = run_nokyma(code, 100).expect("El pipeline falló en un caso válido");

    // Verificamos que la VM calculó matemáticamente (100 + 10) * 42 = 4620
    if let vm::Value::Tensor(val) = result {
        assert_eq!(val, 4620, "El cálculo del pipeline en la VM es incorrecto");
    } else {
        panic!("El tipo de retorno no es un Tensor");
    }
}

#[test]
fn test_error_concurrencia_share_nothing() {
    let code = r#"
        fn process(borrow data: Tensor) -> unique Tensor {
            // Intentar lanzar un hilo con memoria prestada debe romper la compilación
            spawn data |> calculate_metrics
            return data
        }
    "#;

    let err = run_nokyma(code, 100).expect_err("Debería haber fallado el Type Checker");
    assert!(
        err.contains("Concurrencia Share-Nothing violada"),
        "El TypeChecker no bloqueó el acceso concurrente inseguro"
    );
}

#[test]
fn test_error_contrato_design_by_contract() {
    let code = r#"
        fn process(unique data: Tensor) -> unique Tensor
            requires data.length > 0
        {
            return data
        }
    "#;

    // Ejecutamos con un Tensor inválido (0)
    let err = run_nokyma(code, 0).expect_err("Debería haber fallado en la VM");
    assert!(
        err.contains("VIOLACIÓN DE CONTRATO"),
        "La VM no abortó la ejecución al violar la precondición"
    );
}

#[test]
fn test_memoria_perceus_reutilizacion_y_move() {
    // Aquí obligamos al compilador a lidiar con 'data' dos veces.
    // Además, guardamos el primer resultado en 'a' pero nunca lo usamos.
    let code = r#"
        fn process(unique data: Tensor) -> unique Tensor
            requires data.length > 0
        {
            let a = data |> calculate_metrics
            let b = data |> normalize |> compute(42)
            return b
        }
    "#;

    // Ejecutamos con un Tensor válido (100)
    let result = run_nokyma(code, 100).expect("El pipeline falló en la ejecución del test Dup");

    // El cálculo del pipeline b = normalize(data) |> compute(42)
    // => (100 + 10) * 42 = 4620
    if let vm::Value::Tensor(val) = result {
        assert_eq!(
            val, 4620,
            "El valor final tras reutilizar memoria no es correcto"
        );
    } else {
        panic!("El tipo de retorno no es un Tensor");
    }
}

#[test]
fn test_struct_init_and_field_access_in_vm() {
    let source = r#"
        struct Pet {
            id: Int,
            active: Bool,
        }

        fn main() -> Int {
            let p = Pet { id: 42, active: true }
            return p.id
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let mut parser = parser::Parser::new(tokens);
    let program = parser.parse_program().expect("parse ok");

    let mut checker = typecheck::TypeChecker::new();
    checker.check_program(&program).expect("typecheck ok");

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main exists");
    let mut vm = vm::VirtualMachine::new(&ir);
    let result = vm.execute_function(main_fn, vec![]).expect("vm ok");

    assert!(matches!(result, vm::Value::Int(42)));
}

#[test]
fn test_if_else_branches_and_condition_typecheck() {
    let valid_source = r#"
        fn pick(flag: Bool) -> Int {
            let x = if flag {
                return 10
            } else {
                return 20
            }
            return x
        }
    "#;

    let tokens = lexer::tokenize(valid_source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    typecheck::TypeChecker::new()
        .check_program(&program)
        .expect("typecheck ok");

    let invalid_cond = r#"
        fn bad() -> Int {
            if 123 {
                return 1
            }
            return 0
        }
    "#;

    let bad_tokens = lexer::tokenize(invalid_cond).expect("lex ok");
    let bad_prog = parser::Parser::new(bad_tokens)
        .parse_program()
        .expect("parse ok");
    let err = typecheck::TypeChecker::new().check_program(&bad_prog);
    assert!(err.is_err(), "condición no Bool debe fallar en TypeChecker");
}

#[test]
fn test_struct_init_missing_field_fails_typecheck() {
    let source = r#"
        struct Pet {
            id: Int,
            name: String,
        }

        fn main() {
            let p = Pet { id: 1 }
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let err = typecheck::TypeChecker::new().check_program(&program);
    assert!(
        err.is_err(),
        "faltar un campo obligatorio en StructInit debe fallar"
    );
}

#[test]
fn test_spawn_rejects_borrow_inside_struct_init() {
    let source = r#"
        struct Wrapper {
            ref_val: Int,
        }

        fn run(borrow item: Int) {
            spawn Wrapper { ref_val: item }
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let err = typecheck::TypeChecker::new().check_program(&program);
    assert!(
        err.is_err(),
        "spawn no puede capturar una variable borrow dentro de StructInit"
    );
}

#[test]
fn test_contrato_ensures_postcondicion() {
    let valid_code = r#"
        fn process(unique data: Tensor) -> unique Tensor
            ensures result.length > 0
        {
            return data
        }
    "#;
    let res = run_nokyma(valid_code, 50).expect("ensures válido debe pasar");
    assert!(matches!(res, vm::Value::Tensor(50)));

    let invalid_code = r#"
        fn process(unique data: Tensor) -> unique Tensor
            ensures result.length > 100
        {
            return data
        }
    "#;
    let err = run_nokyma(invalid_code, 50).expect_err("ensures violado debe fallar");
    assert!(err.contains("VIOLACIÓN DE CONTRATO"));
}

#[test]
fn test_if_else_como_expresion_sin_return() {
    let code = r#"
        fn process(unique data: Tensor) -> unique Tensor
            requires data.length > 0
        {
            // El if actúa como expresión que retorna un valor al vuelo
            let step = if data.length > 50 {
                10
            } else {
                20
            }
            
            // Si data = 100, step será 10.
            // normalize(100) = 110. compute(110, 10) = 1100.
            let res = data |> normalize |> compute(step)
            return res
        }
    "#;

    let res = run_nokyma(code, 100).expect("El if como expresión falló");
    if let vm::Value::Tensor(val) = res {
        assert_eq!(
            val, 1100,
            "El cálculo final con el valor del if es incorrecto"
        );
    } else {
        panic!("El tipo de retorno no es un Tensor");
    }
}

#[test]
fn test_operadores_aritmeticos_y_logicos() {
    let source = r#"
        fn main() -> Int {
            let a = 10 + 5 * 2    // 20
            let b = a - 4 / 2     // 18
            
            if b >= 18 and b != 20 {
                return b
            } else {
                return 0
            }
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let mut parser = parser::Parser::new(tokens);
    let program = parser.parse_program().expect("parse ok");

    let mut checker = typecheck::TypeChecker::new();
    checker.check_program(&program).expect("typecheck ok");

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main exists");
    let mut vm = vm::VirtualMachine::new(&ir);
    let result = vm.execute_function(main_fn, vec![]).expect("vm ok");

    // Verifica que 10 + (5*2) = 20, 20 - (4/2) = 18, (18 >= 18 and 18 != 20) = true
    assert!(matches!(result, vm::Value::Int(18)));
}

#[test]
fn test_llamadas_a_funciones_y_stack_frames() {
    let source = r#"
        fn sumar_y_multiplicar(a: Int, b: Int, factor: Int) -> Int {
            let suma = a + b
            return suma * factor
        }

        fn main() -> Int {
            let x = 10
            let y = 5
            
            // Llama a la función y el entorno de main() debe quedar intacto
            let resultado = sumar_y_multiplicar(x, y, 2)
            
            if x == 10 and y == 5 {
                return resultado
            } else {
                return 0 // Fallaría si las variables de main se sobrescribieran
            }
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    typecheck::TypeChecker::new()
        .check_program(&program)
        .expect("typecheck ok");

    let mut ir = lower::LoweringContext::new().lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main exists");

    let mut vm = vm::VirtualMachine::new(&ir);
    let result = vm.execute_function(main_fn, vec![]).expect("vm ok");

    // (10 + 5) * 2 = 30
    assert!(matches!(result, vm::Value::Int(30)));
}

#[test]
fn test_bucle_while_acumulador_y_perceus() {
    let source = r#"
        fn main() -> Int {
            let limite = 5
            let mut i = 1
            let mut suma = 0

            while i <= limite {
                let doble = i * 2
                suma = suma + doble
                i = i + 1
            }

            return suma
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    typecheck::TypeChecker::new()
        .check_program(&program)
        .expect("typecheck ok");

    let mut ir = lower::LoweringContext::new().lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main exists");
    let mut vm = vm::VirtualMachine::new(&ir);
    let result = vm.execute_function(main_fn, vec![]).expect("vm ok");

    // 2 + 4 + 6 + 8 + 10 = 30
    assert!(matches!(result, vm::Value::Int(30)));
}

#[test]
fn test_bucle_while_cero_iteraciones() {
    let source = r#"
        fn main() -> Int {
            let mut acc = 99
            while false {
                acc = 0
            }
            return acc
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    typecheck::TypeChecker::new()
        .check_program(&program)
        .expect("typecheck ok");

    let mut ir = lower::LoweringContext::new().lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main exists");
    let mut vm = vm::VirtualMachine::new(&ir);
    let result = vm.execute_function(main_fn, vec![]).expect("vm ok");

    assert!(matches!(result, vm::Value::Int(99)));
}

#[test]
fn test_bucle_while_con_return_temprano_y_not() {
    let source = r#"
        fn buscar_objetivo(objetivo: Int) -> Int {
            let mut i = 0
            let mut terminado = false
            while not terminado {
                if i == objetivo {
                    return i * 10
                }
                i = i + 1
                if i > 100 {
                    terminado = true
                }
            }
            return -1
        }

        fn main() -> Int {
            return buscar_objetivo(7)
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    typecheck::TypeChecker::new()
        .check_program(&program)
        .expect("typecheck ok");

    let mut ir = lower::LoweringContext::new().lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main exists");
    let mut vm = vm::VirtualMachine::new(&ir);
    let result = vm.execute_function(main_fn, vec![]).expect("vm ok");

    assert!(matches!(result, vm::Value::Int(70)));
}

#[test]
fn test_bucle_while_condicion_no_bool_falla_typecheck() {
    let source = r#"
        fn main() -> Int {
            while 123 {
                return 1
            }
            return 0
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let err = typecheck::TypeChecker::new().check_program(&program);
    assert!(
        err.is_err(),
        "La condición de 'while' no Bool debe fallar en TypeChecker"
    );
}

#[test]
fn test_inmutabilidad_estricta_rechaza_reasignacion() {
    let source = r#"
        fn main() -> Int {
            let x = 10
            x = 20
            return x
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let err = typecheck::TypeChecker::new()
        .check_program(&program)
        .expect_err("Reasignar una variable inmutable debe abortar la compilación");
    assert!(
        err.message.contains("Error de inmutabilidad"),
        "Mensaje inesperado: {}",
        err.message
    );
}

#[test]
fn test_inmutabilidad_parametro_rechaza_reasignacion() {
    let source = r#"
        fn tocar(x: Int) -> Int {
            x = x + 1
            return x
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let err = typecheck::TypeChecker::new()
        .check_program(&program)
        .expect_err("Reasignar un parámetro sin mut debe abortar la compilación");
    assert!(
        err.message.contains("Error de inmutabilidad"),
        "Mensaje inesperado: {}",
        err.message
    );
}

#[test]
fn test_mutabilidad_valida_tipo_en_reasignacion() {
    let source = r#"
        fn main() -> Int {
            let mut x = 10
            x = true
            return x
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let err = typecheck::TypeChecker::new().check_program(&program);
    assert!(
        err.is_err(),
        "Asignar Bool a una variable Int mutable debe fallar"
    );
}

#[test]
fn test_shadowing_y_mutabilidad_en_expresion_duplicada() {
    let source = r#"
        fn main() -> Int {
            let x = 10
            let x = x + 5
            let mut y = x
            y = y + y
            return y
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    typecheck::TypeChecker::new()
        .check_program(&program)
        .expect("typecheck ok");

    let mut ir = lower::LoweringContext::new().lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main exists");
    let mut vm = vm::VirtualMachine::new(&ir);
    let result = vm.execute_function(main_fn, vec![]).expect("vm ok");

    // (10 + 5) * 2 = 30
    assert!(matches!(result, vm::Value::Int(30)));
}

#[test]
fn test_spawn_dentro_de_while_rechaza_borrow() {
    let source = r#"
        fn run(borrow data: Tensor) {
            let mut i = 0
            while i < 3 {
                spawn data |> calculate_metrics
                i = i + 1
            }
        }
    "#;

    let tokens = lexer::tokenize(source).expect("lex ok");
    let program = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse ok");
    let err = typecheck::TypeChecker::new()
        .check_program(&program)
        .expect_err("spawn con borrow dentro de while debe fallar");
    assert!(err.message.contains("Concurrencia Share-Nothing violada"));
}
