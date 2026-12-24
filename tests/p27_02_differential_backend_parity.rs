//! Fase 27 (#95) — Suite de paridad diferencial de 12 escenarios entre los 4 backends:
//!   Reference IR VM, Bytecode VM, C11 AOT (honra `NOKYMA_AOT_CFLAGS`) y Rust emit (`cargo clippy` + `cargo run`).

mod common;

use common::make_temp_dir;
use nokymac::codegen::emit_rust_cargo_project_with_ir;
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower::LoweringContext, perceus::PerceusPass};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::path::Path;
use std::process::Command;

fn parse_check_lower(src: &str) -> (nokymac::frontend::ast::Program, nokymac::ir::IrModule) {
    let tokens = lexer::tokenize(src).expect("lex");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");
    let mut ir = LoweringContext::new().lower_program(&ast);
    PerceusPass::transform_module(&mut ir);
    (ast, ir)
}

fn compile_c(name: &str, src: &str, dir: &Path) -> std::path::PathBuf {
    let nk_path = dir.join(format!("{name}.nk"));
    let bin_path = dir.join(format!("{name}_bin"));
    fs::write(&nk_path, src).unwrap();

    let exe = env!("CARGO_BIN_EXE_nokymac");
    let out = Command::new(exe)
        .args([
            "build",
            "--native",
            "-o",
            bin_path.to_str().unwrap(),
            nk_path.to_str().unwrap(),
        ])
        .output()
        .expect("nokymac build --native");
    assert!(
        out.status.success(),
        "C AOT build failed for {name}:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    bin_path
}

fn run_rust_emit(
    name: &str,
    ast: &nokymac::frontend::ast::Program,
    ir: &nokymac::ir::IrModule,
    shared_target_dir: &Path,
    expect_success: bool,
) -> (bool, String, String) {
    let dir = make_temp_dir(&format!("p27_02_rs_{name}"));
    let crate_name = format!("nk_parity_{name}");
    let rep = emit_rust_cargo_project_with_ir(ast, ir, &crate_name, &dir)
        .unwrap_or_else(|e| panic!("rust_emit failed for {name}: {e}"));
    let main_rs = fs::read_to_string(&rep.main_rs_path).unwrap();

    let clippy = Command::new("cargo")
        .args(["clippy", "--all-targets", "--", "-D", "warnings"])
        .env("CARGO_TARGET_DIR", shared_target_dir)
        .current_dir(&dir)
        .output()
        .expect("cargo clippy");
    assert!(
        clippy.status.success(),
        "cargo clippy failed for {name}:\n{}\n--- src/main.rs ---\n{}",
        String::from_utf8_lossy(&clippy.stderr),
        main_rs
    );

    let run = Command::new("cargo")
        .arg("run")
        .env("CARGO_TARGET_DIR", shared_target_dir)
        .current_dir(&dir)
        .output()
        .expect("cargo run");
    let _ = fs::remove_dir_all(&dir);
    let ok = run.status.success();
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    if expect_success {
        assert!(ok, "rust run failed for {name}:\n{stderr}\n{stdout}");
    } else {
        assert!(!ok, "rust run unexpectedly succeeded for {name}:\n{stdout}");
    }
    (ok, stdout, stderr)
}

fn assert_4_backend_int_parity(
    name: &str,
    src: &str,
    expected_int: i64,
    marker: &str,
    shared_target_dir: &Path,
) {
    let (ast, ir) = parse_check_lower(src);

    // 1. Reference IR VM
    let main_fn = ir.functions.iter().find(|f| f.name == "main").unwrap();
    let vm_res = VirtualMachine::new(&ir)
        .execute_function(main_fn, vec![])
        .unwrap_or_else(|e| panic!("[{name}] Ref IR VM failed: {e}"));
    assert!(
        matches!(vm_res, Value::Int(v) if v == expected_int),
        "[{name}] Ref IR VM got {vm_res:?}, expected {expected_int}"
    );

    // 2. Bytecode VM
    let bc = BytecodeCompiler::compile_module(&ir)
        .unwrap_or_else(|e| panic!("[{name}] Bytecode compile failed: {e}"));
    let bc_res = BytecodeVm::new(bc)
        .execute_function("main", vec![])
        .unwrap_or_else(|e| panic!("[{name}] Bytecode VM failed: {e}"));
    assert!(
        matches!(bc_res, Value::Int(v) if v == expected_int),
        "[{name}] Bytecode VM got {bc_res:?}, expected {expected_int}"
    );

    // 3. C11 AOT (via real CLI `nokymac build --native`, links `libnokyma_rt_cabi.a`)
    let c_dir = make_temp_dir(&format!("p27_02_c_{name}"));
    let bin = compile_c(name, src, &c_dir);
    let c_run = Command::new(&bin).output().expect("run c bin");
    let _ = fs::remove_dir_all(&c_dir);
    assert!(
        c_run.status.success(),
        "[{name}] C AOT exited with {:?}:\n{}",
        c_run.status.code(),
        String::from_utf8_lossy(&c_run.stderr)
    );
    let c_out = String::from_utf8_lossy(&c_run.stdout).to_string();
    assert!(
        c_out.contains(marker),
        "[{name}] C AOT stdout missing '{marker}': {c_out}"
    );

    // 4. Rust emit
    let (_, rs_out, _) = run_rust_emit(name, &ast, &ir, shared_target_dir, true);
    assert!(
        rs_out.contains(marker),
        "[{name}] Rust emit stdout missing '{marker}': {rs_out}"
    );
}

#[test]
fn differential_parity_12_scenarios_across_4_backends() {
    let shared_target_dir = make_temp_dir("p27_02_shared_cargo_target");

    // 1. Arithmetic & boolean logic
    assert_4_backend_int_parity(
        "01_arithmetic",
        r#"
fn main() -> Int {
    let a = (10 + 5) * 3 - 7
    let b = a / 2 + a % 3
    let c = -(-4)
    let ok = (a == 38) and (b == 21) and not (c < 0)
    let ans = if ok { a + b + c } else { -1 }
    print("S01=" + to_string(ans))
    return ans
}
"#,
        63,
        "S01=63",
        &shared_target_dir,
    );

    // 2. Control flow (while, break, continue, early return)
    assert_4_backend_int_parity(
        "02_control_flow",
        r#"
fn accumulate(limit: Int) -> Int {
    let mut sum = 0
    let mut i = 0
    while i < 100 {
        i = i + 1
        if i % 2 == 0 {
            continue
        }
        if i > limit {
            break
        }
        sum = sum + i
    }
    if sum > 0 {
        return sum
    }
    return -1
}

fn main() -> Int {
    let ans = accumulate(11)
    print("S02=" + to_string(ans))
    return ans
}
"#,
        36,
        "S02=36",
        &shared_target_dir,
    );

    // 3. Recursion (fib & gcd)
    assert_4_backend_int_parity(
        "03_recursion",
        r#"
fn fib(n: Int) -> Int {
    if n <= 1 {
        return n
    }
    return fib(n - 1) + fib(n - 2)
}

fn gcd(a: Int, b: Int) -> Int {
    if b == 0 {
        return a
    }
    return gcd(b, a % b)
}

fn main() -> Int {
    let ans = fib(10) + gcd(84, 30)
    print("S03=" + to_string(ans))
    return ans
}
"#,
        61,
        "S03=61",
        &shared_target_dir,
    );

    // 4. Strings
    assert_4_backend_int_parity(
        "04_strings",
        r#"
fn main() -> Int {
    let greeting = "nokyma" + "-" + "v1"
    let has_prefix = str_starts_with(greeting, "noky")
    let sub = str_slice(greeting, 0, 6)
    let ok = has_prefix and (sub == "nokyma") and (greeting.length == 9)
    let ans = if ok { greeting.length * 10 + sub.length } else { -1 }
    print("S04=" + to_string(ans))
    return ans
}
"#,
        96,
        "S04=96",
        &shared_target_dir,
    );

    // 5. Lists & Maps
    assert_4_backend_int_parity(
        "05_lists_and_maps",
        r#"
fn main() -> Int {
    let mut xs: List[Int] = []
    xs.push(10)
    xs.push(20)
    xs.push(12)
    let total = xs[0] + xs[1] + xs[2]
    let m = map_new() |> map_set("a", 7) |> map_set("b", 15)
    let got_a = map_get_or(m, "a", 0)
    let got_missing = map_get_or(m, "z", 99)
    let bonus = if map_has(m, "b") { 1 } else { 0 }
    let ans = total + got_a + got_missing + map_len(m) + bonus
    print("S05=" + to_string(ans))
    return ans
}
"#,
        151,
        "S05=151",
        &shared_target_dir,
    );

    // 6. Structs & Interfaces/impl
    assert_4_backend_int_parity(
        "06_structs_impl",
        r#"
interface Measurable {
    fn score(self: Self) -> Int
}

struct Metric {
    base: Int,
    weight: Int
}

impl Measurable for Metric {
    fn score(self: Metric) -> Int {
        return self.base * self.weight
    }
}

fn main() -> Int {
    let m = Metric { base: 6, weight: 7 }
    let ans = m.score()
    print("S06=" + to_string(ans))
    return ans
}
"#,
        42,
        "S06=42",
        &shared_target_dir,
    );

    // 7. Generic ADTs & exhaustive match
    assert_4_backend_int_parity(
        "07_generic_adts",
        r#"
type Boxed[T] = Empty | Filled(T)

fn unwrap_or_zero(b: Boxed[Int]) -> Int {
    return match b {
        Boxed::Filled(v) => v,
        Boxed::Empty => 0
    }
}

fn main() -> Int {
    let a: Boxed[Int] = Boxed::Filled(37)
    let b: Boxed[Int] = Boxed::Empty
    let ans = unwrap_or_zero(a) + unwrap_or_zero(b) + 5
    print("S07=" + to_string(ans))
    return ans
}
"#,
        42,
        "S07=42",
        &shared_target_dir,
    );

    // 8. `?` propagation on Option & Result
    assert_4_backend_int_parity(
        "08_option_result_try",
        r#"
fn half_even(n: Int) -> Option[Int] {
    if n % 2 != 0 {
        return Option::None
    }
    return Option::Some(n / 2)
}

fn chain_opt(n: Int) -> Option[Int] {
    let a = half_even(n)?
    let b = half_even(a)?
    return Option::Some(b)
}

fn parse_positive(n: Int) -> Result[Int, String] {
    if n <= 0 {
        return Result::Err("non-positive")
    }
    return Result::Ok(n)
}

fn chain_res(n: Int) -> Result[Int, String] {
    let x = parse_positive(n)?
    return Result::Ok(x + 12)
}

fn main() -> Int {
    let o1 = match chain_opt(40) {
        Option::Some(v) => v,
        Option::None => -1
    }
    let o2 = match chain_opt(18) {
        Option::Some(v) => v,
        Option::None => 3
    }
    let r1 = match chain_res(10) {
        Result::Ok(v) => v,
        Result::Err(_) => -1
    }
    let r2 = match chain_res(-5) {
        Result::Ok(_) => -1,
        Result::Err(_) => 7
    }
    let ans = o1 + o2 + r1 + r2
    print("S08=" + to_string(ans))
    return ans
}
"#,
        42,
        "S08=42",
        &shared_target_dir,
    );

    // 9. borrow / borrow mut
    assert_4_backend_int_parity(
        "09_borrow_mut",
        r#"
fn read_ref(x: borrow Int) -> Int {
    return 19
}

fn reborrow_shared(x: borrow mut Int) -> Int {
    return read_ref(x)
}

fn main() -> Int {
    let mut n = 5
    let a = read_ref(n)
    let b = reborrow_shared(n)
    let ans = a + b + 4
    print("S09=" + to_string(ans))
    return ans
}
"#,
        42,
        "S09=42",
        &shared_target_dir,
    );

    // 10a. Contracts (requires/ensures) — passing case
    assert_4_backend_int_parity(
        "10_contracts_pass",
        r#"
fn positive_double(x: Int) -> Int
    requires x > 0
    ensures result > x
{
    return x * 2
}

fn main() -> Int {
    let ans = positive_double(21)
    print("S10=" + to_string(ans))
    return ans
}
"#,
        42,
        "S10=42",
        &shared_target_dir,
    );

    // 10b. Contracts (requires) — trap case across all 4 backends
    {
        let trap_src = r#"
fn positive_only(x: Int) -> Int
    requires x > 0
{
    return x
}

fn main() -> Int {
    return positive_only(-3)
}
"#;
        let (ast, ir) = parse_check_lower(trap_src);

        let main_fn = ir.functions.iter().find(|f| f.name == "main").unwrap();
        let vm_res = VirtualMachine::new(&ir).execute_function(main_fn, vec![]);
        assert!(vm_res.is_err(), "[10_contracts_trap] Ref IR VM must fail");

        let bc = BytecodeCompiler::compile_module(&ir).expect("bc compile");
        let bc_res = BytecodeVm::new(bc).execute_function("main", vec![]);
        assert!(bc_res.is_err(), "[10_contracts_trap] Bytecode VM must fail");

        let c_dir = make_temp_dir("p27_02_c_10_trap");
        let bin = compile_c("10_contracts_trap", trap_src, &c_dir);
        let c_run = Command::new(&bin).output().expect("run c trap bin");
        let _ = fs::remove_dir_all(&c_dir);
        assert_eq!(
            c_run.status.code(),
            Some(2),
            "[10_contracts_trap] C AOT contract violation must exit with code 2, got {:?}\n{}",
            c_run.status.code(),
            String::from_utf8_lossy(&c_run.stderr)
        );

        let (_, _, _) = run_rust_emit("10_contracts_trap", &ast, &ir, &shared_target_dir, false);
    }

    // 11. Exact Money formatting
    assert_4_backend_int_parity(
        "11_money_format",
        r#"
fn main() -> Int {
    let eur = money_from_minor(1250, "EUR")
    let formatted = money_format("en-US", eur, "code")
    let ok = str_starts_with(formatted, "12.50") or str_starts_with(formatted, "EUR")
    print("S11_FMT=" + formatted)
    let ans = if ok { 42 } else { -1 }
    print("S11=" + to_string(ans))
    return ans
}
"#,
        42,
        "S11=42",
        &shared_target_dir,
    );

    // 12. Structured concurrency (sync / spawn / channel_bounded)
    assert_4_backend_int_parity(
        "12_concurrency",
        r#"
task producer(ch: Channel[Int]) {
    let _ = send(ch, 20)
    let _ = send(ch, 22)
}

fn main() -> Int {
    let ch: Channel[Int] = channel_bounded(4)
    sync {
        spawn producer(ch)
    }
    let a = recv(ch)
    let b = recv(ch)
    let ans = a + b
    print("S12=" + to_string(ans))
    return ans
}
"#,
        42,
        "S12=42",
        &shared_target_dir,
    );

    let _ = fs::remove_dir_all(&shared_target_dir);
}
