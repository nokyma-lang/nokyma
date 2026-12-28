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
fn test_lista_literal_indexacion_y_iteracion_while() {
    let source = r#"
        fn main() -> Int {
            let nums = [10, 20, 30, 40]
            let mut i = 0
            let mut suma = 0

            while i < nums.length {
                suma = suma + nums[i]
                i = i + 1
            }

            return suma
        }
    "#;

    let res = compile_and_run_main(source).expect("lista e iteración ok");
    assert!(matches!(res, vm::Value::Int(100)));
}

#[test]
fn test_lista_vacia_tipada_y_push_mutable() {
    let source = r#"
        fn main() -> Int {
            let mut xs: List[Int] = []
            let mut n = 1
            while n <= 4 {
                xs.push(n * 10)
                n = n + 1
            }
            return xs.length + xs[0] + xs[3]
        }
    "#;

    let res = compile_and_run_main(source).expect("lista vacía + push ok");
    // length (4) + xs[0] (10) + xs[3] (40) = 54
    assert!(matches!(res, vm::Value::Int(54)));
}

#[test]
fn test_lista_inmutable_rechaza_push_y_errores_de_tipo() {
    let immutable_push = r#"
        fn main() {
            let xs = [1, 2, 3]
            xs.push(4)
        }
    "#;
    let err = typecheck_only(immutable_push).expect_err("push en lista inmutable debe fallar");
    assert!(err.contains("Error de inmutabilidad"));

    let heterogeneous = r#"
        fn main() {
            let xs = [1, "dos"]
        }
    "#;
    assert!(
        typecheck_only(heterogeneous).is_err(),
        "Lista con tipos mixtos debe fallar"
    );

    let wrong_push_type = r#"
        fn main() {
            let mut xs: List[Int] = []
            xs.push("texto")
        }
    "#;
    assert!(
        typecheck_only(wrong_push_type).is_err(),
        "push de String en List[Int] debe fallar"
    );

    let non_int_index = r#"
        fn main() -> Int {
            let xs = [10, 20]
            return xs["cero"]
        }
    "#;
    assert!(
        typecheck_only(non_int_index).is_err(),
        "Índice no entero debe fallar"
    );
}

#[test]
fn test_lista_indice_fuera_de_rango_en_vm() {
    let oob = r#"
        fn main() -> Int {
            let xs = [10, 20]
            return xs[5]
        }
    "#;
    let err = compile_and_run_main(oob).expect_err("índice fuera de rango debe fallar en VM");
    assert!(err.contains("Índice fuera de rango"));

    let neg = r#"
        fn main() -> Int {
            let xs = [10, 20]
            return xs[-1]
        }
    "#;
    let err2 = compile_and_run_main(neg).expect_err("índice negativo debe fallar en VM");
    assert!(err2.contains("Índice fuera de rango"));
}

#[test]
fn test_tipo_suma_result_y_match_exhaustivo() {
    let source = r#"
        type Resultado = Ok(Int) | Err(String)

        fn dividir(a: Int, b: Int) -> Resultado {
            if b == 0 {
                return Resultado::Err("div0")
            }
            return Resultado::Ok(a / b)
        }

        fn evaluar(r: Resultado) -> Int {
            return match r {
                Resultado::Ok(v) => v * 2,
                Err(msg) => {
                    let penalizacion = msg.length
                    0 - penalizacion
                }
            }
        }

        fn main() -> Int {
            let a = evaluar(dividir(20, 4)) // 5 * 2 = 10
            let b = evaluar(dividir(20, 0)) // -4
            return a + b
        }
    "#;

    let res = compile_and_run_main(source).expect("ADT Resultado + match ok");
    assert!(matches!(res, vm::Value::Int(6)));
}

#[test]
fn test_tipo_suma_variantes_unitarias_multi_payload_y_shadowing() {
    let source = r#"
        type Evento = Inicio | Dato(Int, String) | Fin

        fn procesar(ev: Evento) -> Int {
            let x = 100
            let delta = match ev {
                Evento::Inicio => 1,
                Dato(x, texto) => x + texto.length,
                Fin => 0,
            }
            // 'x' exterior (100) debe permanecer intacto pese al shadowing del patrón Dato(x, ...)
            return x + delta
        }

        fn main() -> Int {
            let a = procesar(Evento::Inicio)            // 101
            let b = procesar(Evento::Dato(10, "hola"))  // 114
            let c = procesar(Evento::Fin)               // 100
            return a + b + c
        }
    "#;

    let res = compile_and_run_main(source).expect("variantes unitarias y multi-payload ok");
    assert!(matches!(res, vm::Value::Int(315)));
}

#[test]
fn test_match_no_exhaustivo_falla_en_compilacion() {
    let missing_variant = r#"
        type Semaforo = Rojo | Amarillo | Verde

        fn accion(s: Semaforo) -> Int {
            return match s {
                Rojo => 0,
                Verde => 1,
            }
        }
    "#;
    let err = typecheck_only(missing_variant).expect_err("match sin Amarillo debe fallar");
    assert!(err.contains("Match no exhaustivo"));

    let missing_bool = r#"
        fn f(b: Bool) -> Int {
            return match b {
                true => 1,
            }
        }
    "#;
    let err_b = typecheck_only(missing_bool).expect_err("match Bool sin false debe fallar");
    assert!(err_b.contains("Match no exhaustivo"));

    let missing_wildcard_int = r#"
        fn f(n: Int) -> Int {
            return match n {
                0 => 10,
                1 => 20,
            }
        }
    "#;
    let err_i = typecheck_only(missing_wildcard_int).expect_err("match Int sin '_' debe fallar");
    assert!(err_i.contains("Match no exhaustivo"));
}

#[test]
fn test_match_literales_y_return_temprano_con_ensures() {
    let source = r#"
        fn describir(n: Int) -> String
            ensures result.length > 0
        {
            match n {
                0 => { return "cero" }
                -1 => { return "menos" }
                _ => "otro",
            }
        }

        fn main() -> String {
            return describir(0) + "-" + describir(-1) + "-" + describir(99)
        }
    "#;

    let res = compile_and_run_main(source).expect("match literales + ensures ok");
    assert!(matches!(res, vm::Value::String(ref s) if s.as_str() == "cero-menos-otro"));

    let violated_ensures = r#"
        fn malo(n: Int) -> String
            ensures result.length > 0
        {
            match n {
                0 => { return "" }
                _ => "ok",
            }
        }

        fn main() -> String {
            return malo(0)
        }
    "#;
    let err = compile_and_run_main(violated_ensures)
        .expect_err("ensures debe atrapar return vacío dentro de match");
    assert!(err.contains("VIOLACIÓN DE CONTRATO"));
}

#[test]
fn test_spawn_rechaza_borrow_dentro_de_lista_y_adt() {
    let borrow_in_list = r#"
        fn run(borrow item: Int) {
            spawn [item]
        }
    "#;
    let err1 = typecheck_only(borrow_in_list).expect_err("spawn con borrow en List debe fallar");
    assert!(err1.contains("Concurrencia Share-Nothing violada"));

    let borrow_in_enum = r#"
        type Caja = Llena(Int) | Vacia

        fn run(borrow item: Int) {
            spawn Caja::Llena(item)
        }
    "#;
    let err2 = typecheck_only(borrow_in_enum).expect_err("spawn con borrow en ADT debe fallar");
    assert!(err2.contains("Concurrencia Share-Nothing violada"));
}
