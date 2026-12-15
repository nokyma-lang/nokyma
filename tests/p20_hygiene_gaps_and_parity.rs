//! Phase 20 — Engineering Hygiene, Honesty & Real Gap Closure Gate (#74–#80)
//!
//! Verifica los huecos concretos señalados en la auditoría externa:
//! 1. 20.3 (`#76`): Aislamiento real `setjmp` en trampolines `pthread` del AOT (contratos y traps aritméticos).
//! 2. 20.4 (`#77`): Credenciales URI + `BsonVal::Binary(0x05)` + `MongoConfig` SCRAM-SHA-256.
//! 3. 20.5 (`#78`): ADTs genéricos de usuario (`type Res[T] = Ok(T) | Err(String)`) tipando y ejecutando sin NK1001.
//! 4. 20.6 (`#79`): `NK0203` para import fuera de raíz, `suggested_fix` con `to_string(...)`, y `--emit-rust` `match` con ADTs/canales.

use nokyma_mongodb::bson::{BsonVal, decode_bson_doc, encode_bson_doc};
use nokyma_mongodb::{MongoConfig, split_mongo_endpoint_credentials};
use nokymac::codegen::{compile_native_binary, emit_c11_program, emit_rust_cargo_project};
use nokymac::diagnostics::Diagnostic;
use nokymac::frontend::{lexer, parser};
use nokymac::i18n::{Lang, classify_static_error};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::Value;
use nokymac::semantic::typecheck::TypeChecker;
use std::process::Command;

#[test]
fn test_p20_3_aot_pthread_setjmp_isolates_task_trap_and_propagates_to_sync() {
    let src = r#"
task bad_worker(ch: Channel[Int]) {
    let x = recv(ch)
    let _ = 100 / x
}

fn main() -> Int {
    let ch: Channel[Int] = channel_bounded(4)
    sync {
        spawn bad_worker(ch)
        let _ = send(ch, 0)
    }
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("lex");
    let program = parser::Parser::new(tokens).parse_program().expect("parse");
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let c_code = emit_c11_program(&ir).expect("emit C11");
    assert!(
        c_code.contains("nk_task_jmp_active = true;") && c_code.contains("setjmp(nk_task_jmp)"),
        "AOT pthread trampoline must activate setjmp task isolation"
    );

    let bin = std::env::temp_dir().join(format!("nokyma_p20_iso_{}", std::process::id()));
    compile_native_binary(&ir, &bin, None).expect("compile AOT");
    let out = Command::new(&bin).output().expect("run AOT");
    let _ = std::fs::remove_file(&bin);
    assert!(
        !out.status.success(),
        "sync must propagate the isolated task failure"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("Error propagado desde tarea AOT en sync"),
        "expected propagated sync error, got: {}",
        stderr
    );
}

#[test]
fn test_p20_4_mongodb_scram_credentials_and_bson_binary_roundtrip() {
    let (host, creds) =
        split_mongo_endpoint_credentials("mongodb://admin:s3cr3t@127.0.0.1:27017/petshop");
    assert_eq!(host, "127.0.0.1:27017");
    assert_eq!(creds, Some(("admin".into(), "s3cr3t".into())));

    let cfg = MongoConfig::default();
    assert_eq!(cfg.auth_source, "admin");
    assert!(cfg.username.is_none());

    let encoded = encode_bson_doc(&[
        ("saslStart".into(), BsonVal::Int32(1)),
        (
            "payload".into(),
            BsonVal::Binary(b"n,,n=admin,r=abc".to_vec()),
        ),
    ]);
    let (decoded, _) = decode_bson_doc(&encoded).expect("decode BSON with Binary");
    assert_eq!(
        decoded.get("payload"),
        Some(&nokyma_json::JsonVal::Str("n,,n=admin,r=abc".into()))
    );
}

#[test]
fn test_p20_5_user_defined_generic_adt_typechecks_and_runs() {
    let src = r#"
type Res[T] = Ok(T) | Err(String)

fn make_ok(x: Int) -> Res[Int] {
    return Res::Ok(x)
}

fn unwrap_or_zero(r: Res[Int]) -> Int {
    match r {
        Res::Ok(v) => v + 1,
        Res::Err(_) => 0,
    }
}

fn main() -> Int {
    let r = make_ok(41)
    return unwrap_or_zero(r)
}
"#;
    let tokens = lexer::tokenize(src).expect("lex");
    let program = parser::Parser::new(tokens).parse_program().expect("parse");
    let mut checker = TypeChecker::new();
    checker
        .check_program(&program)
        .expect("generic ADT Res[T] must typecheck cleanly without NK1001");

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled);
    let res = vm.execute_function("main", vec![]).expect("run");
    assert!(
        matches!(res, Value::Int(42)),
        "unexpected result: {:?}",
        res
    );
}

#[test]
fn test_p20_6_nk0203_confinement_suggested_fix_and_emit_rust_match() {
    // 1. Out-of-root import confinement classifies as NK0203, NOT NK0202 Circular import
    let (code, _) = classify_static_error(
        "module",
        "Violación de confinamiento de import: '../secret.nk' escapa la raíz del proyecto",
    )
    .expect("classified");
    assert_eq!(code, "NK0203");

    let (circ_code, _) =
        classify_static_error("module", "Dependencia circular detectada en 'a.nk'")
            .expect("circular");
    assert_eq!(circ_code, "NK0202");

    // 2. Actionable suggested_fix for Int -> String mismatch suggests to_string(...)
    let src_bad = "fn main() -> Int {\n    let s: String = 42\n    return 0\n}\n";
    let pos = src_bad.find("42").unwrap();
    let diag = Diagnostic::error_localized(
        "typecheck",
        "test.nk",
        Some("NK1001"),
        &["String".into(), "Int".into()],
        "Incompatibilidad de tipos: esperaba String, encontró Int".into(),
        None,
        Lang::En,
        Some(src_bad),
        Some(&(pos..pos + 2)),
    );
    let fix = diag
        .suggested_fix
        .expect("expected to_string suggested_fix");
    assert_eq!(fix.replacement, "to_string(42)");

    // 3. --emit-rust compiles cleanly on statement-position match with channel + ADT
    let workers_src =
        std::fs::read_to_string("benchmarks/workers_pool/bench.nk").expect("read workers_pool");
    let tokens = lexer::tokenize(&workers_src).expect("lex");
    let program = parser::Parser::new(tokens).parse_program().expect("parse");
    let out_dir = std::env::temp_dir().join(format!("nokyma_p20_rust_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    emit_rust_cargo_project(&program, "p20_workers", &out_dir).expect("emit rust");
    let check = Command::new("cargo")
        .arg("check")
        .current_dir(&out_dir)
        .output()
        .expect("cargo check");
    let _ = std::fs::remove_dir_all(&out_dir);
    assert!(
        check.status.success(),
        "--emit-rust workers_pool failed cargo check:\n{}",
        String::from_utf8_lossy(&check.stderr)
    );
}


#[test]
fn test_p28_aot_parent_failure_cancels_nested_descendant_loop() {
    let src = r#"
task spinning_child() {
    while true {
    }
}

task failing_parent() {
    spawn spinning_child()
    let _ = 1 / 0
}

fn main() -> Int {
    sync {
        spawn failing_parent()
    }
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("lex");
    let program = parser::Parser::new(tokens).parse_program().expect("parse");
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);

    let c_code = emit_c11_program(&ir).expect("emit C11");
    assert!(c_code.contains("nk_cancel_checkpoint();"));
    assert!(c_code.contains("NK_TASK_CANCELLED"));
    assert!(c_code.contains("parent_cancel = nk_current_cancel_context"));

    let bin = std::env::temp_dir().join(format!("nokyma_p28_aot_cancel_{}", std::process::id()));
    compile_native_binary(&ir, &bin, None).expect("compile AOT");
    let out = Command::new(&bin).output().expect("run AOT");
    let _ = std::fs::remove_file(&bin);

    assert!(!out.status.success(), "parent task failure must propagate");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("División por cero")
            && stderr.contains("Error propagado desde tarea AOT en sync"),
        "expected original parent failure after descendant cancellation, got: {}",
        stderr
    );
}
