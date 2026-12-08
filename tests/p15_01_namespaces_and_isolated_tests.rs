use nokymac::frontend::loader::load_program_from_file;
use nokymac::ir::lower::LoweringContext;
use nokymac::ir::perceus::PerceusPass;
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::process::Command;

#[test]
fn p15_01_namespaced_imports_collision_detection_and_isolated_test_execution() {
    let dir = std::env::temp_dir().join(format!("nokyma_p15_01_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // Two modules with the SAME function name `compute` AND each has its own `test "..."` block
    fs::write(
        dir.join("mod_a.nk"),
        r#"
pub fn compute(x: Int) -> Int {
    return x + 10
}

test "imported_a_test_should_not_run_from_consumer" {
    assert(false, "imported module test must NOT run when testing consumer!")
}
"#,
    )
    .unwrap();

    fs::write(
        dir.join("mod_b.nk"),
        r#"
pub fn compute(x: Int) -> Int {
    return x * 3
}
"#,
    )
    .unwrap();

    // 1. Namespaced imports `as a` and `as b` resolve cleanly without collision
    let ok_app = dir.join("app_ok.nk");
    fs::write(
        &ok_app,
        r#"
import "mod_a.nk" as a
import "mod_b.nk" as b

fn main() -> Int {
    return a::compute(5) + b::compute(7)
}

test "consumer_only_test" {
    assert(a::compute(5) == 15, "a::compute")
    assert(b::compute(7) == 21, "b::compute")
}
"#,
    )
    .unwrap();

    let (prog, _) = load_program_from_file(&ok_app).expect("load aliased modules");
    TypeChecker::new()
        .check_program(&prog)
        .expect("typecheck aliased modules");
    let mut ir = LoweringContext::new().lower_program(&prog);
    PerceusPass::transform_module(&mut ir);
    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .unwrap()
        .clone();
    let mut vm = VirtualMachine::new(&ir);
    let val = vm.execute_function(&main_fn, vec![]).expect("vm run");
    assert!(
        matches!(val, Value::Int(36)),
        "expected Int(36), got {:?}",
        val
    );

    // 2. `nokymac test app_ok.nk` runs ONLY consumer_only_test (NOT mod_a's failing test!)
    let test_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["test", "--json", ok_app.to_str().unwrap()])
        .output()
        .expect("run nokymac test");
    assert!(
        test_out.status.success(),
        "nokymac test must ignore tests in imported modules, stderr={}, stdout={}",
        String::from_utf8_lossy(&test_out.stderr),
        String::from_utf8_lossy(&test_out.stdout)
    );
    let test_stdout = String::from_utf8_lossy(&test_out.stdout);
    assert!(test_stdout.contains("consumer_only_test"));
    assert!(!test_stdout.contains("imported_a_test_should_not_run_from_consumer"));

    // 3. Unaliased duplicate symbol import MUST be rejected at compile time
    let bad_app = dir.join("app_collision.nk");
    fs::write(
        &bad_app,
        r#"
import "mod_a.nk"
import "mod_b.nk"

fn main() -> Int {
    return compute(5)
}
"#,
    )
    .unwrap();
    let (bad_prog, _) = load_program_from_file(&bad_app).expect("load bad");
    let err = TypeChecker::new()
        .check_program(&bad_prog)
        .expect_err("duplicate `compute` must fail typecheck");
    assert!(
        err.message.contains("duplicado") || err.message.contains("compute"),
        "unexpected collision error: {}",
        err.message
    );

    let _ = fs::remove_dir_all(&dir);
}
