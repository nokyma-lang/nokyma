use nokymac::diagnostics::{Diagnostic, span_to_location};
use nokymac::frontend::{lexer, loader, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm, disassemble};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn compile_to_ir(source: &str) -> Result<nokymac::ir::IrModule, String> {
    let tokens = lexer::tokenize(source).map_err(|(m, _)| m)?;
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|e| e.message)?;
    let mut checker = TypeChecker::new();
    checker.check_program(&ast).map_err(|e| e.message)?;

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    Ok(ir)
}

fn run_ir_and_bytecode(
    source: &str,
    args: Vec<Value>,
) -> (Result<Value, String>, Result<Value, String>) {
    let ir = compile_to_ir(source).expect("La compilación a IR debería pasar");
    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("Debe existir main")
        .clone();

    let mut ir_vm = VirtualMachine::new(&ir);
    let ir_res = ir_vm.execute_function(&main_fn, args.clone());

    let compiled =
        BytecodeCompiler::compile_module(&ir).expect("La compilación a bytecode debería pasar");
    let mut bc_vm = BytecodeVm::new(compiled);
    let bc_res = bc_vm.execute_function("main", args);

    (ir_res, bc_res)
}

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "nokymac_hito8_{}_{}_{}",
        tag,
        std::process::id(),
        nanos
    ));
    fs::create_dir_all(&dir).expect("No se pudo crear directorio temporal");
    dir
}

#[test]
fn test_bytecode_paridad_bucles_listas_adts_match_y_break_en_match() {
    let source = r#"
        type Evento = Dato(Int) | Saltar | Detener

        fn main() -> Int {
            let mut eventos: List[Evento] = [
                Evento::Dato(10),
                Evento::Saltar,
                Evento::Dato(25),
                Evento::Detener,
                Evento::Dato(999)
            ]
            let mut i = 0
            let mut suma = 0
            let x = 7

            while i < eventos.length {
                let ev = eventos[i]
                i = i + 1
                match ev {
                    Evento::Dato(x) => {
                        suma = suma + x
                    }
                    Evento::Saltar => {
                        continue
                    }
                    Evento::Detener => {
                        break
                    }
                }
            }

            // Verifica que el shadowing de 'x' en el match fue restaurado incluso tras break
            return suma + x
        }
    "#;

    let (ir_res, bc_res) = run_ir_and_bytecode(source, vec![]);
    assert!(matches!(ir_res, Ok(Value::Int(42))), "IR VM: {:?}", ir_res);
    assert!(
        matches!(bc_res, Ok(Value::Int(42))),
        "Bytecode VM: {:?}",
        bc_res
    );
}

#[test]
fn test_bytecode_paridad_contratos_y_tipos_refinados() {
    let ok_source = r#"
        type Positivo = Int where value > 0

        fn doble(n: Positivo) -> Positivo
            requires n < 1000
            ensures result == n * 2
        {
            return n * 2
        }

        fn main() -> Int {
            let p: Positivo = 21
            return doble(p)
        }
    "#;

    let (ir_res, bc_res) = run_ir_and_bytecode(ok_source, vec![]);
    assert!(matches!(ir_res, Ok(Value::Int(42))));
    assert!(matches!(bc_res, Ok(Value::Int(42))));

    let fail_source = r#"
        type Positivo = Int where value > 0

        fn main() -> Int {
            let mut p: Positivo = 5
            p = 0
            return p
        }
    "#;

    let (ir_err, bc_err) = run_ir_and_bytecode(fail_source, vec![]);
    assert!(ir_err.is_err());
    assert!(bc_err.is_err());
    assert!(bc_err.unwrap_err().contains("VIOLACIÓN DE CONTRATO"));
}

#[test]
fn test_bytecode_perceus_memory_stats_y_disasm() {
    let source = r#"
        fn procesar(unique t: Tensor) -> unique Tensor {
            let len = t.length
            let a = normalize(t)
            let b = compute(a, len)
            return b
        }

        fn main(unique entrada: Tensor) -> unique Tensor {
            let r = procesar(entrada)
            return r
        }
    "#;

    let ir = compile_to_ir(source).expect("Debe compilar");
    let compiled = BytecodeCompiler::compile_module(&ir).expect("Debe compilar bytecode");
    let listing = disassemble(&compiled);

    assert!(listing.contains("fn procesar(t):"), "Listado:\n{}", listing);
    assert!(
        listing.contains("MOVE_VAR") || listing.contains("MOVE_LOCAL"),
        "Debe emitir MOVE_VAR o MOVE_LOCAL:\n{}",
        listing
    );
    assert!(
        listing.contains("CALL normalize(1)"),
        "Listado:\n{}",
        listing
    );

    let mut vm = BytecodeVm::new(compiled);
    let res = vm
        .execute_function("main", vec![Value::Tensor(10)])
        .expect("Debe ejecutar");
    assert!(matches!(res, Value::Tensor(200)), "Resultado: {:?}", res);
    assert!(
        vm.memory_stats().moves >= 2,
        "Debe contabilizar moves Perceus"
    );
}

#[test]
fn test_bytecode_concurrencia_share_nothing_y_propagacion_errores() {
    let source = r#"
        task trabajador(canal: Channel[Int], base: Int, factor: Int) {
            let resultado = base * factor
            send(canal, resultado)
        }

        fn main() -> Int {
            let ch: Channel[Int] = channel()
            sync {
                spawn trabajador(ch, 10, 3)
                spawn trabajador(ch, 12, 5)
                spawn trabajador(ch, 7, 10)
            }
            let a = recv(ch)
            let b = recv(ch)
            let c = recv(ch)
            return a + b + c
        }
    "#;

    let ir = compile_to_ir(source).expect("Debe compilar");
    let compiled = BytecodeCompiler::compile_module(&ir).expect("Debe compilar bytecode");
    let listing = disassemble(&compiled);
    assert!(listing.contains("task trabajador("));
    assert!(listing.contains("ENTER_SYNC"));
    assert!(listing.contains("SPAWN"));
    assert!(listing.contains("EXIT_SYNC"));

    let mut vm = BytecodeVm::new(compiled);
    let res = vm.execute_function("main", vec![]).expect("Debe ejecutar");
    assert!(
        matches!(res, Value::Int(160)),
        "Esperado 30+60+70=160, obtenido {:?}",
        res
    );
    assert_eq!(vm.memory_stats().spawns, 3);

    // Propagación de violación de contrato dentro de un hilo hijo
    let fail_task_source = r#"
        fn exigir_positivo(n: Int) -> Int
            requires n > 0
        {
            return n + 1
        }

        task validar(n: Int) {
            let x = exigir_positivo(n)
        }

        fn main() -> Int {
            sync {
                spawn validar(0)
            }
            return 1
        }
    "#;

    let (_, bc_err) = run_ir_and_bytecode(fail_task_source, vec![]);
    assert!(bc_err.is_err());
    assert!(bc_err.unwrap_err().contains("VIOLACIÓN DE CONTRATO"));
}

#[test]
fn test_stdlib_print_y_conversiones_tipos() {
    let source = r#"
        fn main() -> String {
            let n = to_int("42")
            let f = to_float(n) + 0.5
            let trunc = to_int(f)
            let texto = "Valor=" + to_string(trunc) + ", Float=" + to_string(f)
            print(texto)
            return texto
        }
    "#;

    let (ir_res, bc_res) = run_ir_and_bytecode(source, vec![]);
    assert!(matches!(ir_res, Ok(Value::String(ref s)) if s.as_str() == "Valor=42, Float=42.5"));
    assert!(matches!(bc_res, Ok(Value::String(ref s)) if s.as_str() == "Valor=42, Float=42.5"));

    // Error de conversión en tiempo de ejecución
    let bad_parse = r#"
        fn main() -> Int {
            return to_int("no_es_numero")
        }
    "#;
    let (_, bc_err) = run_ir_and_bytecode(bad_parse, vec![]);
    assert!(bc_err.is_err());
    assert!(bc_err.unwrap_err().contains("No se pudo convertir"));

    // Error de tipo estático al pasar Bool a to_float
    let bad_type = r#"
        fn main() -> Float {
            return to_float(true)
        }
    "#;
    assert!(compile_to_ir(bad_type).is_err());
}

#[test]
fn test_modulos_import_multifile_diamante_y_deteccion_ciclos() {
    let dir = make_temp_dir("modules");

    // Grafo diamante: main -> a, main -> b, a -> base, b -> base
    fs::write(
        dir.join("base.nk"),
        r#"
            type Positivo = Int where value > 0
            fn constante() -> Positivo { return 10 }
        "#,
    )
    .unwrap();
    fs::write(
        dir.join("a.nk"),
        r#"
            import "base.nk"
            fn desde_a() -> Int { return constante() + 5 }
        "#,
    )
    .unwrap();
    fs::write(
        dir.join("b.nk"),
        r#"
            import "base.nk"
            fn desde_b() -> Int { return constante() * 2 }
        "#,
    )
    .unwrap();
    fs::write(
        dir.join("main.nk"),
        r#"
            import "a.nk"
            import "b.nk"
            fn main() -> Int { return desde_a() + desde_b() }
        "#,
    )
    .unwrap();

    let (program, _src) =
        loader::load_program_from_file(&dir.join("main.nk")).expect("Debe cargar grafo diamante");
    let mut checker = TypeChecker::new();
    checker
        .check_program(&program)
        .expect("El programa multi-archivo debe pasar typecheck");

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("Debe compilar bytecode");
    let mut vm = BytecodeVm::new(compiled);
    let res = vm.execute_function("main", vec![]).expect("Debe ejecutar");
    assert!(
        matches!(res, Value::Int(35)),
        "Esperado 15 + 20 = 35, obtenido {:?}",
        res
    );

    // Ciclo de importación: c1 -> c2 -> c1
    fs::write(
        dir.join("c1.nk"),
        "import \"c2.nk\"\nfn f1() -> Int { return 1 }\n",
    )
    .unwrap();
    fs::write(
        dir.join("c2.nk"),
        "import \"c1.nk\"\nfn f2() -> Int { return 2 }\n",
    )
    .unwrap();

    let cycle_err = loader::load_program_from_file(&dir.join("c1.nk"))
        .expect_err("Debe detectar ciclo de importación");
    assert_eq!(cycle_err.phase, "module");
    assert!(cycle_err.message.contains("Ciclo de importación"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_diagnosticos_linea_columna_humano_y_json() {
    let source = "fn main() -> Int {\n    let x = \"hola\"\n    return x\n}\n";
    let offset = source.find("return x").unwrap();
    let span = offset..(offset + 8);
    let (line, col, snippet) = span_to_location(source, &span);

    assert_eq!(line, 3);
    assert_eq!(col, 5);
    assert_eq!(snippet, "    return x");

    let diag = Diagnostic::error(
        "typecheck",
        "tests/fixtures/test.nk",
        "Se esperaba \"Int\", encontrado \"String\"".into(),
        Some(source),
        Some(&span),
    );

    let human = diag.format_human();
    assert!(human.contains("tests/fixtures/test.nk:3:5"));
    assert!(human.contains("return x"));
    assert!(human.contains("^"));

    let json = diag.to_json();
    assert!(json.contains("\"ok\":false"));
    assert!(json.contains("\"phase\":\"typecheck\""));
    assert!(json.contains("\"file\":\"tests/fixtures/test.nk\""));
    assert!(json.contains("\"line\":3"));
    assert!(json.contains("\"column\":5"));
    assert!(json.contains("\\\"Int\\\""));

    let ok_json = Diagnostic::ok("tests/fixtures/test.nk", "Todo OK").to_json();
    assert!(ok_json.contains("\"ok\":true"));
    assert!(ok_json.contains("\"line\":null"));
}

#[test]
fn test_cli_check_json_run_y_disasm() {
    let bin = env!("CARGO_BIN_EXE_nokymac");

    // 1. check --json OK sobre fixture multi-archivo
    let check_ok = std::process::Command::new(bin)
        .args(["check", "--json", "tests/fixtures/modular_app/main.nk"])
        .output()
        .expect("Fallo ejecutando CLI check --json");
    assert!(check_ok.status.success());
    let stdout = String::from_utf8_lossy(&check_ok.stdout);
    assert!(stdout.contains("\"ok\":true"), "stdout: {}", stdout);

    // 2. check --json ERROR con línea y columna en un archivo temporal con error de tipos
    let dir = make_temp_dir("cli_err");
    let bad_file = dir.join("bad.nk");
    fs::write(&bad_file, "fn main() -> Int {\n    return \"mal\"\n}\n").unwrap();

    let check_err = std::process::Command::new(bin)
        .args(["check", "--json", bad_file.to_str().unwrap()])
        .output()
        .expect("Fallo ejecutando CLI check --json en archivo inválido");
    assert!(!check_err.status.success());
    let err_out = String::from_utf8_lossy(&check_err.stdout);
    assert!(err_out.contains("\"ok\":false"), "out: {}", err_out);
    assert!(
        err_out.contains("\"phase\":\"typecheck\""),
        "out: {}",
        err_out
    );
    assert!(err_out.contains("\"line\":2"), "out: {}", err_out);

    let _ = fs::remove_dir_all(&dir);

    // 3. run (Bytecode VM) y run --ir (IR VM) sobre tests/fixtures/modular_app/main.nk
    let run_bc = std::process::Command::new(bin)
        .args(["run", "tests/fixtures/modular_app/main.nk"])
        .output()
        .expect("Fallo ejecutando CLI run");
    assert!(run_bc.status.success());
    let bc_out = String::from_utf8_lossy(&run_bc.stdout);
    assert!(
        bc_out.contains("Exitos=2, Vacios=1, Media=70"),
        "bc_out: {}",
        bc_out
    );

    let run_ir = std::process::Command::new(bin)
        .args(["run", "--ir", "tests/fixtures/modular_app/main.nk"])
        .output()
        .expect("Fallo ejecutando CLI run --ir");
    assert!(run_ir.status.success());
    let ir_out = String::from_utf8_lossy(&run_ir.stdout);
    assert!(
        ir_out.contains("Exitos=2, Vacios=1, Media=70"),
        "ir_out: {}",
        ir_out
    );

    // 4. disasm
    let dis = std::process::Command::new(bin)
        .args(["disasm", "tests/fixtures/modular_app/main.nk"])
        .output()
        .expect("Fallo ejecutando CLI disasm");
    assert!(dis.status.success());
    let dis_out = String::from_utf8_lossy(&dis.stdout);
    assert!(dis_out.contains("fn calcular_media(valores):"));
    assert!(dis_out.contains("task procesar_lote("));
    assert!(dis_out.contains("ENTER_SYNC"));
}
