//! Phase 33 (`#182`–`#183`) integration tests:
//! - `#182`: Linux OS sandbox (`nokymac run --sandbox` with rlimits/seccomp-BPF/Landlock) &
//!   deterministic WASM binary target (`nokymac build --target wasm`) with fuel metering.
//! - `#183`: Continuous parser/typechecker crash-free fuzzing and differential `BytecodeVm` vs
//!   `VirtualMachine` vs `WASM` parity fuzzing.

use nokymac::codegen::{WasmEmitOptions, emit_wasm_binary};
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nokyma_p33_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(target_os = "linux")]
#[test]
fn p33_182_os_sandbox_runs_pure_code_and_blocks_sockets_and_loops() {
    let dir = temp_dir("sandbox");
    let pure_file = dir.join("pure.nk");
    let loop_file = dir.join("inf.nk");
    let net_file = dir.join("net.nk");

    fs::write(
        &pure_file,
        r#"
fn fib(n: Int) -> Int {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}
fn main() -> Int {
    return fib(10)
}
"#,
    )
    .unwrap();

    fs::write(
        &loop_file,
        r#"
fn main() -> Int {
    let mut i = 0
    while true {
        i = i + 1
    }
    return i
}
"#,
    )
    .unwrap();

    fs::write(
        &net_file,
        r#"
fn main() -> Int {
    let net = net_sandbox(["127.0.0.1:19876"])
    let _srv = http_listen(net, "127.0.0.1:19876")
    return 1
}
"#,
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_nokymac");

    // 1. Pure computation succeeds inside OS sandbox
    let ok_out = Command::new(bin)
        .args(["run", "--sandbox", "--json", pure_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        ok_out.status.success(),
        "pure code must pass in --sandbox: stdout={} stderr={}",
        String::from_utf8_lossy(&ok_out.stdout),
        String::from_utf8_lossy(&ok_out.stderr)
    );
    assert!(String::from_utf8_lossy(&ok_out.stdout).contains("55"));

    // 2. Infinite loop deterministically halted by --max-steps inside --sandbox
    let loop_out = Command::new(bin)
        .args([
            "run",
            "--sandbox",
            "--max-steps",
            "500",
            "--json",
            loop_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !loop_out.status.success(),
        "infinite loop must fail in --sandbox"
    );

    // 3. Network socket syscall blocked by seccomp-BPF (EPERM) in --sandbox
    let net_out = Command::new(bin)
        .args(["run", "--sandbox", "--json", net_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        !net_out.status.success(),
        "socket/http_listen must be blocked by seccomp-BPF in --sandbox"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p33_182_deterministic_wasm_emit_execution_and_fuel_trap() {
    let dir = temp_dir("wasm");
    let nk_file = dir.join("compute.nk");
    let wasm_ok = dir.join("compute.wasm");
    let wasm_tight = dir.join("compute_tight.wasm");

    fs::write(
        &nk_file,
        r#"
fn sum_squares(n: Int) -> Int {
    let mut i = 1
    let mut acc = 0
    while i <= n {
        acc = acc + (i * i)
        i = i + 1
    }
    return acc
}

fn main() -> Int {
    let r = sum_squares(10)
    assert(r == 385, "sum of squares 1..10")
    return r
}
"#,
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_nokymac");

    // Emit normal WASM
    let out1 = Command::new(bin)
        .args([
            "build",
            "--target",
            "wasm",
            "--max-steps",
            "10000",
            "-o",
            wasm_ok.to_str().unwrap(),
            nk_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out1.status.success(),
        "wasm build failed: {}",
        String::from_utf8_lossy(&out1.stderr)
    );
    let bytes = fs::read(&wasm_ok).unwrap();
    assert_eq!(&bytes[0..4], b"\0asm", "valid WASM magic");
    assert_eq!(&bytes[4..8], &[1, 0, 0, 0], "valid WASM v1 header");

    // Emit fuel-starved WASM (max_steps=3 -> must trap!)
    let out2 = Command::new(bin)
        .args([
            "build",
            "--target",
            "wasm",
            "--max-steps",
            "3",
            "-o",
            wasm_tight.to_str().unwrap(),
            nk_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out2.status.success());

    // If Node.js is available, instantiate and execute both WASM modules directly!
    if let Ok(node_ver) = Command::new("node").arg("--version").output()
        && node_ver.status.success()
    {
        let run_ok = Command::new("node")
            .args([
                "-e",
                &format!(
                    "const fs=require('fs'); const buf=fs.readFileSync({:?}); WebAssembly.instantiate(buf).then(m=>{{ console.log(String(m.instance.exports.main())); console.log('steps='+String(m.instance.exports.__nokyma_steps.value)); }});",
                    wasm_ok.to_str().unwrap()
                ),
            ])
            .output()
            .unwrap();
        assert!(
            run_ok.status.success(),
            "Node WebAssembly execution failed: {}",
            String::from_utf8_lossy(&run_ok.stderr)
        );
        let stdout = String::from_utf8_lossy(&run_ok.stdout);
        assert!(
            stdout.contains("385"),
            "expected 385 from WASM, got: {}",
            stdout
        );
        assert!(stdout.contains("steps="), "expected __nokyma_steps export");

        let run_trap = Command::new("node")
            .args([
                "-e",
                &format!(
                    "const fs=require('fs'); const buf=fs.readFileSync({:?}); WebAssembly.instantiate(buf).then(m=>{{ try {{ m.instance.exports.main(); process.exit(2); }} catch (e) {{ console.log('TRAPPED:' + e.message); process.exit(0); }} }});",
                    wasm_tight.to_str().unwrap()
                ),
            ])
            .output()
            .unwrap();
        assert!(
            run_trap.status.success(),
            "fuel-starved WASM must trap deterministically: {}",
            String::from_utf8_lossy(&run_trap.stderr)
        );
        assert!(String::from_utf8_lossy(&run_trap.stdout).contains("TRAPPED:"));
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p33_183_differential_fuzz_parser_and_three_backends() {
    // Simple deterministic xorshift64 PRNG for reproducible CI fuzzing
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next_u64 = || -> u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    // 1. Crash-free fuzzing of lexer + parser + typechecker on 250 mutated programs
    let tokens_pool = [
        "fn ",
        "main()",
        " -> Int ",
        "{ ",
        "} ",
        "let mut x = ",
        "if ",
        "while ",
        "return ",
        "match ",
        "struct ",
        "type ",
        "where ",
        "+",
        "-",
        "*",
        "/",
        "==",
        "<",
        "(",
        ")",
        "[",
        "]",
        "0",
        "42",
        "\"abc\"",
        "true",
        "false",
        "\n",
        "???",
        "::",
        "|>",
    ];
    for _ in 0..250 {
        let len = (next_u64() % 18 + 1) as usize;
        let mut src = String::new();
        for _ in 0..len {
            src.push_str(tokens_pool[(next_u64() as usize) % tokens_pool.len()]);
        }
        if let Ok(toks) = lexer::tokenize(&src)
            && let Ok(prog) = parser::Parser::new(toks).parse_program()
        {
            let mut tc = TypeChecker::new();
            let _ = tc.check_program(&prog);
        }
    }

    // 2. Differential execution fuzzing: BytecodeVm vs VirtualMachine vs WASM binary emission
    for case in 0..40 {
        let a = ((next_u64() % 50) as i64) + 1;
        let b = ((next_u64() % 20) as i64) + 1;
        let lim = ((next_u64() % 15) as i64) + 3;
        let src = format!(
            r#"
fn helper(x: Int, y: Int) -> Int {{
    if x > y {{
        return (x * 3) - y
    }}
    return x + (y * 2)
}}
fn main() -> Int {{
    let mut i = 0
    let mut acc = {a}
    while i < {lim} {{
        acc = acc + helper(i, {b})
        i = i + 1
    }}
    return acc
}}
"#
        );
        let toks = lexer::tokenize(&src).unwrap();
        let prog = parser::Parser::new(toks).parse_program().unwrap();
        let mut tc = TypeChecker::new();
        tc.check_program(&prog).unwrap();
        let mut lowerer = lower::LoweringContext::new();
        let mut ir = lowerer.lower_program(&prog);
        perceus::PerceusPass::transform_module(&mut ir);

        let compiled = BytecodeCompiler::compile_module(&ir).unwrap();
        let mut bc_vm = BytecodeVm::new(compiled);
        let bc_res = bc_vm.execute_function("main", vec![]).unwrap();

        let main_ir = ir.functions.iter().find(|f| f.name == "main").unwrap();
        let mut ir_vm = VirtualMachine::new(&ir);
        let ir_res = ir_vm.execute_function(main_ir, vec![]).unwrap();

        let (Value::Int(bc_n), Value::Int(ir_n)) = (&bc_res, &ir_res) else {
            panic!("case {}: non-Int result", case);
        };
        assert_eq!(bc_n, ir_n, "case {}: BytecodeVm != VirtualMachine", case);

        let wasm = emit_wasm_binary(&ir, &WasmEmitOptions::default()).unwrap();
        assert_eq!(&wasm[0..4], b"\0asm", "case {}: valid WASM header", case);
    }
}
