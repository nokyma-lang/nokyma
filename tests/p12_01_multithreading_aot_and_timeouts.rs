use nokymac::codegen;
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{ChannelHandle, Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::process::Command;

#[test]
fn p12_01_multithreaded_worker_pool_runs_identically_in_vm_and_native_aot_pthreads() {
    let src = std::fs::read_to_string("tests/fixtures/concurrency_pool/main.nk")
        .expect("read tests/fixtures/concurrency_pool/main.nk");
    let tokens = lexer::tokenize(&src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");

    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    // 1. Run in Bytecode VM
    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile bytecode");
    let mut vm = BytecodeVm::new(compiled);
    let vm_res = vm.execute_function("main", vec![]).expect("vm run");
    assert!(
        matches!(vm_res, Value::Int(220)),
        "expected 220 in VM, got {:?}",
        vm_res
    );

    // 2. Compile to Native AOT C11 pthreads ELF and execute!
    let tmp_bin = std::env::temp_dir().join("nokyma_p12_01_worker_pool_aot");
    let report = codegen::compile_native_binary(&ir, &tmp_bin, None).expect("AOT pthreads compile");
    assert!(report.output_path.exists());

    let out = Command::new(&tmp_bin)
        .output()
        .expect("execute native AOT pthreads binary");
    assert!(
        out.status.success(),
        "AOT binary failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert_eq!(stdout, "220", "AOT pthreads binary must print 220");

    let _ = std::fs::remove_file(&tmp_bin);
}

#[test]
fn p12_01_recv_timeout_and_sleep_ms_in_aot_and_vm() {
    let src = r#"
task delayed_sender(ch: Channel[Int]) {
    sleep_ms(25)
    send(ch, 77)
}

fn main() -> Int {
    let ch: Channel[Int] = channel_bounded(2)
    let early = recv_timeout_or(ch, 5, -1)
    let mut late = 0
    sync {
        spawn delayed_sender(ch)
        late = recv_timeout_or(ch, 500, -2)
    }
    // early = -1, late = 77 -> 76
    return early + late
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let compiled = BytecodeCompiler::compile_module(&ir).expect("compile");
    let mut vm = BytecodeVm::new(compiled);
    let vm_res = vm.execute_function("main", vec![]).expect("vm run");
    assert!(
        matches!(vm_res, Value::Int(76)),
        "expected 76 in VM, got {:?}",
        vm_res
    );

    let tmp_bin = std::env::temp_dir().join("nokyma_p12_01_timeout_aot");
    codegen::compile_native_binary(&ir, &tmp_bin, None).expect("AOT timeout compile");
    let out = Command::new(&tmp_bin)
        .output()
        .expect("execute AOT timeout");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "76");
    let _ = std::fs::remove_file(&tmp_bin);
}

#[test]
fn p12_01_ir_joins_root_and_active_sync_scopes_before_early_return() {
    for (case, main_body) in [
        ("root", "    spawn delayed_worker(ch)\n    return 0"),
        (
            "sync_return",
            "    sync {\n        spawn delayed_worker(ch)\n        return 0\n    }",
        ),
    ] {
        let src = format!(
            r#"
fn delayed_worker(ch: Channel[String]) -> Int {{
    sleep_ms(40)
    send(ch, "TASK_FINISHED")
    return 0
}}

fn main(ch: Channel[String]) -> Int {{
{main_body}
}}
"#
        );
        let tokens = lexer::tokenize(&src).expect("tokenize");
        let ast = parser::Parser::new(tokens).parse_program().expect("parse");
        TypeChecker::new().check_program(&ast).expect("typecheck");
        let mut ir = lower::LoweringContext::new().lower_program(&ast);
        perceus::PerceusPass::transform_module(&mut ir);

        let main_fn = ir
            .functions
            .iter()
            .find(|function| function.name == "main")
            .expect("main function");
        let channel = ChannelHandle::new();
        let mut vm = VirtualMachine::new(&ir);
        let vm_res = vm
            .execute_function(main_fn, vec![Value::Channel(channel.clone())])
            .expect("run tree VM");
        assert!(
            matches!(vm_res, Value::Int(0)),
            "unexpected IR VM result for {case}: {vm_res:?}"
        );

        let completed = channel
            .recv_timeout_or(0, Value::Int(-1))
            .expect("read worker completion");
        assert!(
            matches!(completed, Value::String(ref value) if value.as_str() == "TASK_FINISHED"),
            "IR VM {case} returned before joining its spawned task: {completed:?}"
        );
    }
}

#[test]
fn p12_01_aot_joins_root_and_active_sync_scopes_before_early_return() {
    for (case, main_body) in [
        ("root", "    spawn delayed_worker()\n    return 0"),
        (
            "sync_return",
            "    sync {\n        spawn delayed_worker()\n        return 0\n    }",
        ),
    ] {
        let src = format!(
            r#"
task delayed_worker() {{
    sleep_ms(40)
    print("TASK_FINISHED")
}}

fn main() -> Int {{
{main_body}
}}
"#
        );
        let tokens = lexer::tokenize(&src).expect("tokenize");
        let ast = parser::Parser::new(tokens).parse_program().expect("parse");
        TypeChecker::new().check_program(&ast).expect("typecheck");
        let mut ir = lower::LoweringContext::new().lower_program(&ast);
        perceus::PerceusPass::transform_module(&mut ir);

        let compiled = BytecodeCompiler::compile_module(&ir).expect("compile bytecode");
        let mut vm = BytecodeVm::new(compiled);
        let vm_res = vm
            .execute_function("main", vec![])
            .expect("run bytecode VM");
        assert!(
            matches!(vm_res, Value::Int(0)),
            "unexpected VM result for {case}: {:?}",
            vm_res
        );

        let tmp_bin = std::env::temp_dir().join(format!(
            "nokyma_p12_01_{case}_root_join_{}",
            std::process::id()
        ));
        codegen::compile_native_binary(&ir, &tmp_bin, None).expect("compile AOT");
        let out = Command::new(&tmp_bin).output().expect("run AOT");
        let _ = std::fs::remove_file(&tmp_bin);
        assert!(
            out.status.success(),
            "AOT {case} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("TASK_FINISHED"),
            "AOT {case} returned before its spawned task completed; stdout: {stdout}"
        );
    }
}

#[test]
fn p12_01_aot_joins_sync_scopes_when_breaking_or_continuing_loops() {
    for (case, main_body) in [
        (
            "sync_break",
            "    while true {\n        sync {\n            spawn delayed_worker()\n            break\n        }\n    }\n    return 0",
        ),
        (
            "sync_continue",
            "    let mut i = 0\n    while i < 1 {\n        sync {\n            spawn delayed_worker()\n            i = i + 1\n            continue\n        }\n    }\n    return 0",
        ),
    ] {
        let src = format!(
            r#"
task delayed_worker() {{
    sleep_ms(40)
    print("TASK_FINISHED")
}}

fn main() -> Int {{
{main_body}
}}
"#
        );
        let tokens = lexer::tokenize(&src).expect("tokenize");
        let ast = parser::Parser::new(tokens).parse_program().expect("parse");
        TypeChecker::new().check_program(&ast).expect("typecheck");
        let mut ir = lower::LoweringContext::new().lower_program(&ast);
        perceus::PerceusPass::transform_module(&mut ir);

        let tmp_bin = std::env::temp_dir().join(format!(
            "nokyma_p12_01_{case}_sync_join_{}",
            std::process::id()
        ));
        codegen::compile_native_binary(&ir, &tmp_bin, None).expect("compile AOT");
        let out = Command::new(&tmp_bin).output().expect("run AOT");
        let _ = std::fs::remove_file(&tmp_bin);
        assert!(
            out.status.success(),
            "AOT {case} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("TASK_FINISHED"),
            "AOT {case} left a spawned task unjoined; stdout: {stdout}"
        );
    }
}

#[test]
fn p12_01_aot_joins_all_siblings_before_propagating_task_failure() {
    let src = r#"
task failing_worker() {
    sleep_ms(20)
    assert(false, "EXPECTED_TASK_FAILURE")
}

task sibling_worker() {
    sleep_ms(80)
    print("SIBLING_FINISHED")
}

fn main() -> Int {
    spawn failing_worker()
    spawn sibling_worker()
    return 0
}
"#;

    // Both VMs must surface the task failure; AOT must additionally prove that
    // the sibling is joined before the first failure is propagated.
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main function");
    let mut tree_vm = VirtualMachine::new(&ir);
    let tree_err = tree_vm
        .execute_function(main_fn, vec![])
        .expect_err("tree VM must propagate spawned task failure");
    assert!(
        format!("{tree_err:?}").contains("EXPECTED_TASK_FAILURE"),
        "tree VM lost the original task failure: {tree_err:?}"
    );

    let bytecode = BytecodeCompiler::compile_module(&ir).expect("compile bytecode");
    let mut bytecode_vm = BytecodeVm::new(bytecode);
    let bytecode_err = bytecode_vm
        .execute_function("main", vec![])
        .expect_err("bytecode VM must propagate spawned task failure");
    assert!(
        format!("{bytecode_err:?}").contains("EXPECTED_TASK_FAILURE"),
        "bytecode VM lost the original task failure: {bytecode_err:?}"
    );

    let tmp_bin = std::env::temp_dir().join(format!(
        "nokyma_p12_01_sibling_failure_join_{}",
        std::process::id()
    ));
    codegen::compile_native_binary(&ir, &tmp_bin, None).expect("compile AOT");
    let out = Command::new(&tmp_bin).output().expect("run AOT");
    let _ = std::fs::remove_file(&tmp_bin);

    assert_eq!(
        out.status.code(),
        Some(2),
        "AOT should propagate the spawned task failure: stdout={}, stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("SIBLING_FINISHED"),
        "AOT propagated the first task failure before joining its sibling; stdout={stdout}, stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("EXPECTED_TASK_FAILURE"),
        "AOT lost the original task failure: stderr={stderr}"
    );
}

#[test]
fn p12_01_preserves_first_failure_in_spawn_order_after_joining_all_tasks() {
    let src = r#"
fn first_worker(go: Channel[String], second_failed: Channel[String], ready: Channel[String]) -> Int {
    send(ready, "first_ready")
    let _ = recv(go)
    let _ = recv(second_failed)
    sleep_ms(100)
    assert(false, "FIRST_SPAWNED_FAILURE")
    return 0
}

fn second_worker(go: Channel[String], second_failed: Channel[String], ready: Channel[String]) -> Int {
    send(ready, "second_ready")
    let _ = recv(go)
    send(second_failed, "second_failed")
    assert(false, "SECOND_SPAWNED_FAILURE")
    return 0
}

fn main() -> Int {
    let first_go: Channel[String] = channel()
    let second_go: Channel[String] = channel()
    let second_failed: Channel[String] = channel()
    let first_ready: Channel[String] = channel()
    let second_ready: Channel[String] = channel()

    spawn first_worker(first_go, second_failed, first_ready)
    spawn second_worker(second_go, second_failed, second_ready)

    let _ = recv(first_ready)
    let _ = recv(second_ready)
    send(first_go, "go")
    send(second_go, "go")
    return 0
}
"#;

    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main function");
    let mut tree_vm = VirtualMachine::new(&ir);
    let tree_err = tree_vm
        .execute_function(main_fn, vec![])
        .expect_err("tree VM must propagate a child failure");
    let tree_message = format!("{tree_err:?}");
    assert!(
        tree_message.contains("FIRST_SPAWNED_FAILURE"),
        "{tree_message}"
    );
    assert!(
        !tree_message.contains("SECOND_SPAWNED_FAILURE"),
        "tree VM selected the second-spawned task's earlier failure: {tree_message}"
    );

    let bytecode = BytecodeCompiler::compile_module(&ir).expect("compile bytecode");
    let mut bytecode_vm = BytecodeVm::new(bytecode);
    let bytecode_err = bytecode_vm
        .execute_function("main", vec![])
        .expect_err("bytecode VM must propagate a child failure");
    let bytecode_message = format!("{bytecode_err:?}");
    assert!(
        bytecode_message.contains("FIRST_SPAWNED_FAILURE"),
        "{bytecode_message}"
    );
    assert!(
        !bytecode_message.contains("SECOND_SPAWNED_FAILURE"),
        "bytecode VM selected the second-spawned task's earlier failure: {bytecode_message}"
    );

    let tmp_bin = std::env::temp_dir().join(format!(
        "nokyma_p12_01_spawn_order_failure_{}",
        std::process::id()
    ));
    codegen::compile_native_binary(&ir, &tmp_bin, None).expect("compile AOT");
    let out = Command::new(&tmp_bin).output().expect("run AOT");
    let _ = std::fs::remove_file(&tmp_bin);
    assert_eq!(
        out.status.code(),
        Some(2),
        "AOT should propagate a child failure: stdout={}, stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("FIRST_SPAWNED_FAILURE"),
        "AOT did not preserve the first-spawned failure: {stderr}"
    );
    assert!(
        stderr.contains("Assertion failed: SECOND_SPAWNED_FAILURE"),
        "the second-spawned task should fail first in wall-clock time: {stderr}"
    );
    let propagated = stderr
        .lines()
        .find(|line| line.contains("Error propagado desde tarea AOT en sync:"))
        .expect("AOT should report the selected scope failure");
    assert!(
        propagated.contains("FIRST_SPAWNED_FAILURE"),
        "AOT did not propagate the first-spawned task's failure: {propagated}"
    );
    assert!(
        !propagated.contains("SECOND_SPAWNED_FAILURE"),
        "AOT propagated the second-spawned task's earlier failure: {propagated}"
    );
}

#[test]
fn p12_01_aot_joins_all_active_scopes_before_parent_abort() {
    for (case, main_body) in [
        (
            "root",
            r#"    spawn failing_worker()
    spawn sibling_worker()
    sleep_ms(20)
    assert(false, "PARENT_FAILURE")"#,
        ),
        (
            "sync",
            r#"    sync {
        spawn failing_worker()
        spawn sibling_worker()
        sleep_ms(20)
        assert(false, "PARENT_FAILURE")
    }"#,
        ),
    ] {
        let src = format!(
            r#"
task failing_worker() {{
    sleep_ms(10)
    assert(false, "CHILD_FAILURE")
}}

task sibling_worker() {{
    sleep_ms(80)
    print("SIBLING_FINISHED")
}}

fn main() -> Int {{
{main_body}
    return 0
}}
"#
        );
        let tokens = lexer::tokenize(&src).expect("tokenize");
        let ast = parser::Parser::new(tokens).parse_program().expect("parse");
        TypeChecker::new().check_program(&ast).expect("typecheck");
        let mut ir = lower::LoweringContext::new().lower_program(&ast);
        perceus::PerceusPass::transform_module(&mut ir);

        let main_fn = ir
            .functions
            .iter()
            .find(|f| f.name == "main")
            .expect("main");
        let mut tree_vm = VirtualMachine::new(&ir);
        let tree_err = tree_vm
            .execute_function(main_fn, vec![])
            .expect_err("tree VM must preserve parent failure");
        assert!(
            format!("{tree_err:?}").contains("PARENT_FAILURE"),
            "tree VM replaced parent failure in {case}: {tree_err:?}"
        );

        let bytecode = BytecodeCompiler::compile_module(&ir).expect("compile bytecode");
        let mut bytecode_vm = BytecodeVm::new(bytecode);
        let bytecode_err = bytecode_vm
            .execute_function("main", vec![])
            .expect_err("bytecode VM must preserve parent failure");
        assert!(
            format!("{bytecode_err:?}").contains("PARENT_FAILURE"),
            "bytecode VM replaced parent failure in {case}: {bytecode_err:?}"
        );

        let tmp_bin = std::env::temp_dir().join(format!(
            "nokyma_p12_01_parent_abort_{case}_{}",
            std::process::id()
        ));
        codegen::compile_native_binary(&ir, &tmp_bin, None).expect("compile AOT");
        let out = Command::new(&tmp_bin)
            .env("NOKYMA_AOT_STATS", "1")
            .output()
            .expect("run AOT");
        let _ = std::fs::remove_file(&tmp_bin);
        assert_eq!(
            out.status.code(),
            Some(2),
            "AOT {case} should preserve parent assertion failure: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            !stdout.contains("SIBLING_FINISHED"),
            "AOT {case} continued the sibling past its cancellation checkpoint: stdout={stdout}"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("PARENT_FAILURE"),
            "AOT {case} replaced parent failure with child failure: stderr={stderr}"
        );
        assert!(
            stderr.contains("[AOT-TASK-OUTCOME] cancelled"),
            "AOT {case} did not join the cancelled sibling before exiting: stderr={stderr}"
        );
    }
}

#[test]
fn p12_01_aot_joins_all_active_scopes_before_parent_runtime_trap() {
    for (case, main_body) in [
        (
            "root",
            r#"    spawn sibling_worker()
    sleep_ms(20)
    return 9223372036854775807 + 1"#,
        ),
        (
            "sync",
            r#"    sync {
        spawn sibling_worker()
        sleep_ms(20)
        return 9223372036854775807 + 1
    }"#,
        ),
    ] {
        let src = format!(
            r#"
task sibling_worker() {{
    sleep_ms(80)
    print("SIBLING_FINISHED")
}}

fn main() -> Int {{
{main_body}
}}
"#
        );
        let tokens = lexer::tokenize(&src).expect("tokenize");
        let ast = parser::Parser::new(tokens).parse_program().expect("parse");
        TypeChecker::new().check_program(&ast).expect("typecheck");
        let mut ir = lower::LoweringContext::new().lower_program(&ast);
        perceus::PerceusPass::transform_module(&mut ir);

        let tmp_bin = std::env::temp_dir().join(format!(
            "nokyma_p12_01_runtime_trap_{case}_{}",
            std::process::id()
        ));
        codegen::compile_native_binary(&ir, &tmp_bin, None).expect("compile AOT");
        let out = Command::new(&tmp_bin)
            .env("NOKYMA_AOT_STATS", "1")
            .output()
            .expect("run AOT");
        let _ = std::fs::remove_file(&tmp_bin);

        assert_eq!(
            out.status.code(),
            Some(3),
            "AOT {case} should preserve the parent runtime trap: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            !stdout.contains("SIBLING_FINISHED"),
            "AOT {case} continued the sibling past its cancellation checkpoint: stdout={stdout}"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("Desbordamiento de entero"),
            "AOT {case} lost the original runtime trap: stderr={stderr}"
        );
        assert!(
            stderr.contains("[AOT-TASK-OUTCOME] cancelled"),
            "AOT {case} did not join the cancelled sibling before exiting: stderr={stderr}"
        );
    }
}

#[test]
fn p12_01_aot_releases_live_task_locals_before_propagating_assertion() {
    let src = r#"
task failing_worker() {
    let matrix = matrix_zeros(32, 32)
    assert(false, "TASK_LOCAL_CLEANUP_FAILURE")
    let rows = matrix_rows(matrix)
    print(to_string(rows))
}

fn main() -> Int {
    spawn failing_worker()
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let tmp_bin =
        std::env::temp_dir().join(format!("nokyma_p12_01_task_cleanup_{}", std::process::id()));
    codegen::compile_native_binary(&ir, &tmp_bin, None).expect("compile AOT");
    let out = Command::new(&tmp_bin)
        .env("NOKYMA_AOT_STATS", "1")
        .output()
        .expect("run AOT");
    let _ = std::fs::remove_file(&tmp_bin);

    assert_eq!(
        out.status.code(),
        Some(2),
        "AOT should preserve the worker assertion failure: stdout={}, stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("TASK_LOCAL_CLEANUP_FAILURE"),
        "AOT lost the original task failure: stderr={stderr}"
    );
    assert!(
        stderr.contains("[AOT-TASK-CLEANUP] live_mats=0"),
        "AOT leaked the matrix owned by the aborted task: stderr={stderr}"
    );
}

#[test]
fn p12_01_aot_releases_temporary_arguments_before_runtime_trap() {
    let src = r#"
task failing_worker() {
    let result = matrix_add(
        if true {
            matrix_zeros(32, 32)
        } else {
            matrix_zeros(32, 32)
        },
        matrix_zeros(1 / 0, 32)
    )
    print(to_string(result))
}

fn main() -> Int {
    spawn failing_worker()
    return 0
}
"#;
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let tmp_bin = std::env::temp_dir().join(format!(
        "nokyma_p12_01_temp_arg_trap_{}",
        std::process::id()
    ));
    codegen::compile_native_binary(&ir, &tmp_bin, None).expect("compile AOT");
    let out = Command::new(&tmp_bin)
        .env("NOKYMA_AOT_STATS", "1")
        .output()
        .expect("run AOT");
    let _ = std::fs::remove_file(&tmp_bin);

    assert_eq!(
        out.status.code(),
        Some(2),
        "AOT should propagate the worker runtime trap: stdout={}, stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("División por cero"),
        "AOT lost the original runtime trap: stderr={stderr}"
    );
    assert!(
        stderr.contains("[AOT-TASK-CLEANUP] live_mats=0"),
        "AOT leaked the first matrix temporary while evaluating the second argument: stderr={stderr}"
    );
}
