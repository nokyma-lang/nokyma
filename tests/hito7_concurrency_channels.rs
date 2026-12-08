use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::vm;
use nokymac::semantic::typecheck;

fn compile_and_run(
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
fn test_task_channel_spawn_sync_bidireccional() {
    let source = r#"
        task duplicador(entrada: Channel[Int], salida: Channel[Int]) {
            let v = recv(entrada)
            send(salida, v * 2)
        }

        fn main() -> Int {
            let ch_in: Channel[Int] = channel()
            let ch_out: Channel[Int] = channel()

            sync {
                spawn duplicador(ch_in, ch_out)
                send(ch_in, 21)
            }

            return recv(ch_out)
        }
    "#;

    let (val, stats) = compile_and_run(source, vec![]).expect("concurrencia bidireccional ok");
    assert!(matches!(val, vm::Value::Int(42)));
    assert_eq!(
        stats.spawns, 1,
        "Debe haberse lanzado exactamente 1 hilo real"
    );
}

#[test]
fn test_fan_out_fan_in_multiples_hilos_concurrentes() {
    let source = r#"
        task trabajador(id: Int, salida: Channel[Int]) {
            let resultado = (id + 1) * 10
            send(salida, resultado)
        }

        fn main() -> Int {
            let ch_out: Channel[Int] = channel()

            sync {
                let mut i = 0
                while i < 4 {
                    spawn trabajador(i, ch_out)
                    i = i + 1
                }
            }

            // Los 4 hilos ya terminaron tras la barrera `sync`; recolectamos los 4 resultados
            let mut total = 0
            let mut k = 0
            while k < 4 {
                total = total + recv(ch_out)
                k = k + 1
            }

            return total
        }
    "#;

    let (val, stats) = compile_and_run(source, vec![]).expect("fan-out/fan-in ok");
    // 10 + 20 + 30 + 40 = 100 (invariante al orden de llegada entre hilos)
    assert!(matches!(val, vm::Value::Int(100)));
    assert_eq!(stats.spawns, 4, "Deben haberse lanzado 4 hilos reales");
}

#[test]
fn test_canal_con_adts_entre_hilos() {
    let source = r#"
        type Respuesta = Ok(Int) | Fallo(String)

        task procesador(n: Int, salida: Channel[Respuesta]) {
            if n > 0 {
                send(salida, Respuesta::Ok(n * 3))
            } else {
                send(salida, Respuesta::Fallo("negativo"))
            }
        }

        fn main() -> Int {
            let ch: Channel[Respuesta] = channel()

            sync {
                spawn procesador(10, ch)
                spawn procesador(-2, ch)
            }

            let mut acc = 0
            let mut k = 0
            while k < 2 {
                let msg = recv(ch)
                let delta = match msg {
                    Respuesta::Ok(v) => v,
                    Respuesta::Fallo(s) => s.length,
                }
                acc = acc + delta
                k = k + 1
            }

            return acc
        }
    "#;

    let (val, stats) = compile_and_run(source, vec![]).expect("canal con ADT ok");
    // 30 + "negativo".length (8) = 38
    assert!(matches!(val, vm::Value::Int(38)));
    assert_eq!(stats.spawns, 2);
}

#[test]
fn test_error_contrato_en_hilo_hijo_se_propaga_en_sync() {
    let source = r#"
        fn validar(n: Int) -> Int
            requires n > 0
        {
            return n
        }

        task worker_malo(n: Int) {
            let _ok = validar(n)
        }

        fn main() -> Int {
            sync {
                spawn worker_malo(-5)
            }
            return 0
        }
    "#;

    let err = compile_and_run(source, vec![])
        .expect_err("Violación de contrato dentro de spawn debe propagarse al salir de sync");
    assert!(
        err.contains("VIOLACIÓN DE CONTRATO"),
        "Error inesperado: {}",
        err
    );
}

#[test]
fn test_task_rechaza_parametro_borrow_en_compilacion() {
    let source = r#"
        task ilegal(borrow data: Tensor) {
            let _n = data.length
        }

        fn main() {}
    "#;

    let err = typecheck_only(source).expect_err("task con parámetro borrow debe fallar");
    assert!(err.contains("Concurrencia Share-Nothing violada"));
}

#[test]
fn test_channel_rechaza_send_borrow_y_errores_de_tipo() {
    let borrow_send = r#"
        fn f(borrow data: Tensor) {
            let ch: Channel[Tensor] = channel()
            send(ch, data)
        }
    "#;
    let err1 = typecheck_only(borrow_send).expect_err("send de borrow debe fallar");
    assert!(err1.contains("Concurrencia Share-Nothing violada"));

    let wrong_elem_type = r#"
        fn main() {
            let ch: Channel[Int] = channel()
            send(ch, "no soy entero")
        }
    "#;
    assert!(
        typecheck_only(wrong_elem_type).is_err(),
        "send con tipo incompatible debe fallar"
    );

    let recv_non_channel = r#"
        fn main() -> Int {
            return recv(42)
        }
    "#;
    assert!(
        typecheck_only(recv_non_channel).is_err(),
        "recv sobre Int debe fallar"
    );
}

#[test]
fn test_channel_send_consume_unique_y_bloquea_use_after_move() {
    let source = r#"
        fn main(unique data: Tensor) -> Int {
            let ch: Channel[Tensor] = channel()
            send(ch, data)
            return data.length
        }
    "#;

    let err = typecheck_only(source)
        .expect_err("usar variable unique tras enviarla por Channel debe fallar");
    assert!(
        err.contains("use-after-move"),
        "Mensaje inesperado: {}",
        err
    );
}

#[test]
fn test_cuerpo_de_task_valida_inmutabilidad_y_tipos() {
    let source = r#"
        task rota(ch: Channel[Int]) {
            let x = 10
            x = 20
            send(ch, x)
        }

        fn main() {}
    "#;

    let err = typecheck_only(source).expect_err("task con mutación ilegal debe fallar");
    assert!(err.contains("Error de inmutabilidad"));
}
