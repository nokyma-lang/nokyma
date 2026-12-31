#![allow(dead_code)]

use nokymac::frontend::{lexer, parser};
use nokymac::ir::{IrModule, lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{MemoryStats, Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Compila código fuente `.nk` hasta `IrModule` optimizado con Perceus.
pub fn compile_to_ir(source: &str) -> Result<IrModule, String> {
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

pub fn host_fs_cap(root: &str) -> Value {
    let cap = nokymac::stdlib::caps::FsCapData::new_sandbox(root).expect("host_fs_cap");
    Value::handle(nokymac::stdlib::caps::NativeHandle::FsCap(
        std::sync::Arc::new(cap),
    ))
}

pub fn host_net_cap(endpoints: &[&str]) -> Value {
    let set: std::collections::HashSet<String> = endpoints.iter().map(|s| s.to_string()).collect();
    Value::handle(nokymac::stdlib::caps::NativeHandle::NetCap(
        std::sync::Arc::new(nokymac::stdlib::caps::NetCapData {
            allowed_endpoints: set,
        }),
    ))
}

pub fn host_env_cap(keys: &[&str]) -> Value {
    let set: std::collections::HashSet<String> = keys.iter().map(|s| s.to_string()).collect();
    Value::handle(nokymac::stdlib::caps::NativeHandle::EnvCap(
        std::sync::Arc::new(nokymac::stdlib::caps::EnvCapData { allowed_keys: set }),
    ))
}

/// Ejecuta `main` tanto en la `VirtualMachine` IR de referencia como en la `BytecodeVm` v1.0,
/// devolviendo ambos resultados y las `MemoryStats` de `BytecodeVm`.
pub fn run_both_vms(
    source: &str,
    args: Vec<Value>,
) -> (Result<Value, String>, Result<Value, String>, MemoryStats) {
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
    let stats = bc_vm.memory_stats().clone();

    (ir_res, bc_res, stats)
}

/// Verifica que un programa compile y produzca `Int(expected)` idéntico en ambas VMs.
pub fn assert_parity_int(source: &str, expected: i64) -> MemoryStats {
    assert_parity_int_with_args(source, vec![], expected)
}

pub fn assert_parity_int_with_args(source: &str, args: Vec<Value>, expected: i64) -> MemoryStats {
    let (ir_res, bc_res, stats) = run_both_vms(source, args);
    assert!(
        matches!(ir_res, Ok(Value::Int(v)) if v == expected),
        "IR VM esperaba Int({}), obtuvo {:?}",
        expected,
        ir_res
    );
    assert!(
        matches!(bc_res, Ok(Value::Int(v)) if v == expected),
        "Bytecode VM esperaba Int({}), obtuvo {:?}",
        expected,
        bc_res
    );
    stats
}

/// Verifica que un programa compile y produzca `String(expected)` idéntico en ambas VMs.
pub fn assert_parity_str(source: &str, expected: &str) -> MemoryStats {
    assert_parity_str_with_args(source, vec![], expected)
}

pub fn assert_parity_str_with_args(source: &str, args: Vec<Value>, expected: &str) -> MemoryStats {
    let (ir_res, bc_res, stats) = run_both_vms(source, args);
    assert!(
        matches!(ir_res, Ok(Value::String(ref s)) if s.as_str() == expected),
        "IR VM esperaba {:?}, obtuvo {:?}",
        expected,
        ir_res
    );
    assert!(
        matches!(bc_res, Ok(Value::String(ref s)) if s.as_str() == expected),
        "Bytecode VM esperaba {:?}, obtuvo {:?}",
        expected,
        bc_res
    );
    stats
}

/// Verifica que ambas VMs fallen en tiempo de ejecución conteniendo `needle`.
pub fn assert_runtime_err(source: &str, needle: &str) {
    assert_runtime_err_with_args(source, vec![], needle);
}

pub fn assert_runtime_err_with_args(source: &str, args: Vec<Value>, needle: &str) {
    let (ir_res, bc_res, _) = run_both_vms(source, args);
    let ir_err = ir_res.expect_err("IR VM debía fallar en runtime");
    let bc_err = bc_res.expect_err("Bytecode VM debía fallar en runtime");
    assert!(
        ir_err.contains(needle),
        "Error IR VM no contiene '{}': {}",
        needle,
        ir_err
    );
    assert!(
        bc_err.contains(needle),
        "Error Bytecode VM no contiene '{}': {}",
        needle,
        bc_err
    );
}

/// Verifica que el programa sea rechazado en compilación conteniendo `needle`.
pub fn assert_compile_err(source: &str, needle: &str) {
    let err = compile_to_ir(source).expect_err("El programa debía fallar en compilación");
    assert!(
        err.contains(needle),
        "Se esperaba '{}' en el error de compilación, se obtuvo: {}",
        needle,
        err
    );
}

/// Crea un directorio temporal único para pruebas aisladas de sistema de archivos / protocolos.
pub fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("nokymac_{}_{}_{}", tag, std::process::id(), nanos));
    fs::create_dir_all(&dir).expect("No se pudo crear directorio temporal");
    dir
}
