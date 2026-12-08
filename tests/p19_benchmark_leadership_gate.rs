//! Phase 19 — Zero-Cost Benchmark Leadership Gate (#69–#73)
//!
//! Verifica las 4 optimizaciones de la Fase 19 sin comprometer seguridad ni paridad:
//! 1. 19.1 (`#69`): `NK_SINGLE_THREADED` + literales inmortales en programas sin `spawn`,
//!    y RC atómico obligatorio cuando el módulo usa `spawn`/`channel`.
//! 2. 19.2 (`#70`): `NkEnum` con `inline_arg` + slab pool + `NkChan` con contadores de waiters.
//! 3. 19.3 (`#71`): Motor JSON RFC 8259 zero-copy nativo en C11 AOT (válido, inválido y escapes).
//! 4. 19.4 (`#72`): Strength reduction segura (`& 1LL`, `>> 1`) manteniendo `nk_i64_mul`/`nk_i64_add` overflow-safe.

use nokymac::codegen::{compile_native_binary, emit_c11_program};
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::Value;
use std::process::Command;

fn lower_to_ir(src: &str) -> nokymac::ir::IrModule {
    let tokens = lexer::tokenize(src).expect("lex");
    let program = parser::Parser::new(tokens).parse_program().expect("parse");
    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir);
    ir
}

fn run_aot(src: &str, name: &str) -> String {
    let ir = lower_to_ir(src);
    let bin = std::env::temp_dir().join(format!("nokyma_p19_{}_{}", name, std::process::id()));
    compile_native_binary(&ir, &bin, None).expect("compile AOT");
    let out = Command::new(&bin).output().expect("run AOT");
    let _ = std::fs::remove_file(&bin);
    assert!(
        out.status.success(),
        "AOT '{}' failed: {}",
        name,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn test_p19_1_and_19_4_single_thread_and_provably_safe_strength_reduction() {
    let src = r#"
fn collatz_steps(n0: Int) -> Int {
    let mut n = n0
    let mut steps = 0
    while n > 1 {
        if (n % 2) == 0 {
            n = n / 2
        } else {
            n = n * 3 + 1
        }
        steps = steps + 1
    }
    return steps
}

fn main() -> Int {
    let mut total = 0
    let mut i = 1
    while i <= 1000 {
        total = total + collatz_steps(i)
        i = i + 1
    }
    return total
}
"#;
    let ir = lower_to_ir(src);
    let c_code = emit_c11_program(&ir).expect("emit C11");

    // 19.1: Single-threaded module gets non-atomic RC macro
    assert!(c_code.contains("#define NK_SINGLE_THREADED 1"));
    // 19.4: Provably-safe strength reduction for n > 1 while preserving overflow checks on *3 + 1
    assert!(c_code.contains("& 1LL"), "expected bitwise & 1LL");
    assert!(c_code.contains(">> 1"), "expected bitwise >> 1");
    assert!(
        c_code.contains("nk_i64_mul"),
        "must preserve signed overflow check on *"
    );
    assert!(
        c_code.contains("nk_i64_add"),
        "must preserve signed overflow check on +"
    );

    // Differential parity VM vs AOT
    let compiled = BytecodeCompiler::compile_module(&ir).expect("bytecode");
    let mut vm = BytecodeVm::new(compiled);
    let vm_res = vm.execute_function("main", vec![]).expect("vm run");
    let aot_out = run_aot(src, "collatz");
    if let Value::Int(n) = vm_res {
        assert_eq!(aot_out, n.to_string());
    } else {
        panic!("expected Value::Int from VM");
    }
}

#[test]
fn test_p19_2_multithreaded_disables_single_thread_rc_and_runs_workers_pool() {
    let src =
        std::fs::read_to_string("benchmarks/workers_pool/bench.nk").expect("read workers_pool");
    let ir = lower_to_ir(&src);
    let c_code = emit_c11_program(&ir).expect("emit C11");

    // Multi-threaded module MUST NOT define NK_SINGLE_THREADED
    assert!(
        !c_code.contains("#define NK_SINGLE_THREADED 1"),
        "multi-threaded module must use atomic RC"
    );

    let out = run_aot(&src, "workers_pool");
    assert!(
        out.lines().any(|l| l.trim() == "400000000"),
        "unexpected workers_pool AOT output: {}",
        out
    );
}

#[test]
fn test_p19_3_zero_copy_c11_json_aot_valid_invalid_and_escaped() {
    let src = r#"
fn main() -> Int {
    let ok_payload = "{\"id\":\"pet-42\",\"name\":\"Luna \\\"Star\\\"\",\"price_cents\":12500,\"neg\":-7,\"ok\":true}"
    let mut score = 0
    match json_parse(ok_payload) {
        JsonParseResult::JsonOk(doc) => {
            score = score + jdoc_int(doc, "price_cents")
            score = score + jdoc_int(doc, "neg")
            let name = jdoc_str(doc, "name")
            if name == "Luna \"Star\"" {
                score = score + 100
            }
        },
        JsonParseResult::JsonInvalid(_) => {
            score = -999
        },
    }
    match json_parse("{\"broken\": ") {
        JsonParseResult::JsonOk(_) => {
            score = -888
        },
        JsonParseResult::JsonInvalid(_) => {
            score = score + 7
        },
    }
    return score
}
"#;
    let ir = lower_to_ir(src);
    let c_code = emit_c11_program(&ir).expect("emit C11");
    // 19.3: Pure JSON AOT does not need FFI CABI bridge
    assert!(!c_code.contains("nk_cabi_json_parse"));

    let compiled = BytecodeCompiler::compile_module(&ir).expect("bytecode");
    let mut vm = BytecodeVm::new(compiled);
    let vm_res = vm.execute_function("main", vec![]).expect("vm run");
    let aot_out = run_aot(src, "json_zero_copy");
    assert!(
        matches!(vm_res, Value::Int(12600)),
        "VM result: {:?}",
        vm_res
    );
    assert_eq!(aot_out, "12600");
}
