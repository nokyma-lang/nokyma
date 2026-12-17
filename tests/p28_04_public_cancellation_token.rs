//! Phase 28 — public cancellation token contract in the shared Rust VM runtime.

use nokymac::codegen::{compile_native_binary, emit_c11_program};
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn run_both_vms(src: &str) -> (Value, Value) {
    let tokens = lexer::tokenize(src).expect("tokenize");
    let ast = parser::Parser::new(tokens).parse_program().expect("parse");
    TypeChecker::new().check_program(&ast).expect("typecheck");

    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main")
        .clone();
    let mut tree_vm = VirtualMachine::new(&ir);
    let tree_value = tree_vm.execute_function(&main_fn, vec![]).expect("tree VM");

    let bytecode = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    let mut bytecode_vm = BytecodeVm::new(bytecode);
    let bytecode_value = bytecode_vm
        .execute_function("main", vec![])
        .expect("bytecode VM");

    assert_eq!(
        format!("{tree_value:?}"),
        format!("{bytecode_value:?}"),
        "IR/Bytecode parity"
    );
    (tree_value, bytecode_value)
}

#[test]
fn cancellation_token_is_opaque_cloneable_and_survives_creator_task() {
    let src = r#"
task publish_token(out: Channel[CancellationToken]) {
    let token = current_cancel_token()
    send(out, token)
}

fn main() -> Int {
    let out: Channel[CancellationToken] = channel()
    sync {
        spawn publish_token(out)
    }
    let token = recv(out)
    let cloned = token
    if is_cancelled(cloned) {
        return 0
    }
    cancel_token(token)
    if is_cancelled(cloned) {
        return 42
    }
    return 0
}
"#;
    let (tree, bytecode) = run_both_vms(src);
    assert!(matches!(tree, Value::Int(42)));
    assert!(matches!(bytecode, Value::Int(42)));
}

#[test]
fn child_can_cancel_its_own_context_without_cancelling_parent_or_sibling() {
    let src = r#"
task cancel_self() {
    let token = current_cancel_token()
    cancel_token(token)
}

fn main() -> Int {
    let parent = current_cancel_token()
    sync {
        spawn cancel_self()
    }
    if is_cancelled(parent) {
        return 0 - 1
    }
    return 42
}
"#;
    let (tree, bytecode) = run_both_vms(src);
    assert!(matches!(tree, Value::Int(42)));
    assert!(matches!(bytecode, Value::Int(42)));
}

#[test]
fn explicit_token_controls_cancelable_channel_outcomes() {
    let src = r#"
fn main() -> Int {
    let token = current_cancel_token()
    let ch: Channel[Int] = channel_bounded(1)
    let sent = send_cancelable(ch, 7, token)
    let send_code = match sent {
        Result::Ok(ChannelSendOutcome::Sent) => 1,
        Result::Ok(ChannelSendOutcome::Cancelled) => 0 - 1,
        Result::Err(_) => 0 - 2
    }

    let received = recv_cancelable(ch, token)
    let recv_code = match received {
        Result::Ok(ChannelRecvOutcome::Received(value)) => value,
        Result::Ok(ChannelRecvOutcome::Cancelled) => 0 - 3,
        Result::Ok(ChannelRecvOutcome::TimedOut) => 0 - 4,
        Result::Err(_) => 0 - 5
    }

    let timed = recv_timeout_cancelable(ch, 0, token)
    let timed_code = match timed {
        Result::Ok(ChannelRecvOutcome::TimedOut) => 100,
        Result::Ok(ChannelRecvOutcome::Cancelled) => 0 - 6,
        Result::Ok(ChannelRecvOutcome::Received(value)) => value,
        Result::Err(_) => 0 - 7
    }
    return send_code + recv_code + timed_code
}
"#;
    let (tree, bytecode) = run_both_vms(src);
    assert!(matches!(tree, Value::Int(108)));
    assert!(matches!(bytecode, Value::Int(108)));
}

fn run_aot(src: &str) -> std::process::Output {
    let tokens = lexer::tokenize(src).expect("tokenize AOT");
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .expect("parse AOT");
    TypeChecker::new()
        .check_program(&ast)
        .expect("typecheck AOT");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    let c = emit_c11_program(&ir).expect("emit C11");
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let bin = std::env::temp_dir().join(format!(
        "nokyma_p28_public_cancel_{}_{}",
        std::process::id(),
        nonce
    ));
    compile_native_binary(&ir, &bin, None).expect("compile AOT");
    let mut child = Command::new(&bin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn AOT");
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut timed_out = false;
    loop {
        if child.try_wait().expect("poll AOT").is_some() {
            break;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().expect("collect AOT output");
    let _ = std::fs::remove_file(&bin);
    assert!(
        !timed_out,
        "AOT cancellation test exceeded its 20s deadline"
    );
    assert!(!c.is_empty());
    output
}

#[test]
fn aot_token_handle_survives_creator_task_and_can_be_cancelled_by_receiver() {
    let src = r#"
task publish_token(out: Channel[CancellationToken]) {
    let token = current_cancel_token()
    send(out, token)
}

fn main() -> Int {
    let out: Channel[CancellationToken] = channel()
    sync {
        spawn publish_token(out)
    }
    let token = recv(out)
    let cloned = token
    if is_cancelled(cloned) {
        return 0
    }
    cancel_token(token)
    if is_cancelled(cloned) {
        return 42
    }
    return 0
}
"#;
    let output = run_aot(src);
    assert!(
        output.status.success(),
        "AOT failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "42");
}

#[test]
fn aot_child_cancellation_does_not_cancel_parent_context() {
    let src = r#"
task cancel_self() {
    let token = current_cancel_token()
    cancel_token(token)
}

fn main() -> Int {
    let parent = current_cancel_token()
    sync {
        spawn cancel_self()
    }
    if is_cancelled(parent) {
        return 0 - 1
    }
    return 42
}
"#;
    let output = run_aot(src);
    assert!(
        output.status.success(),
        "AOT failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "42");
}

#[test]
fn aot_cancelable_channel_operations_use_the_explicit_token() {
    let src = r#"
fn main() -> Int {
    let token = current_cancel_token()
    let ch: Channel[Int] = channel_bounded(1)
    let sent = send_cancelable(ch, 7, token)
    let send_code = match sent {
        Result::Ok(ChannelSendOutcome::Sent) => 1,
        Result::Ok(ChannelSendOutcome::Cancelled) => 0 - 1,
        Result::Err(_) => 0 - 2
    }
    let received = recv_cancelable(ch, token)
    let recv_code = match received {
        Result::Ok(ChannelRecvOutcome::Received(value)) => value,
        Result::Ok(ChannelRecvOutcome::Cancelled) => 0 - 3,
        Result::Ok(ChannelRecvOutcome::TimedOut) => 0 - 4,
        Result::Err(_) => 0 - 5
    }
    let timed = recv_timeout_cancelable(ch, 0, token)
    let timed_code = match timed {
        Result::Ok(ChannelRecvOutcome::TimedOut) => 100,
        Result::Ok(ChannelRecvOutcome::Cancelled) => 0 - 6,
        Result::Ok(ChannelRecvOutcome::Received(value)) => value,
        Result::Err(_) => 0 - 7
    }
    return send_code + recv_code + timed_code
}
"#;
    let output = run_aot(src);
    assert!(
        output.status.success(),
        "AOT failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "108");
}

#[test]
fn explicit_token_wakes_waiter_in_an_unrelated_task_context() {
    let src = r#"
task publish_token(out: Channel[CancellationToken]) {
    send(out, current_cancel_token())
}

task wait_with_delegated_token(
    token: CancellationToken,
    ch: Channel[Int],
    ready: Channel[Int],
    out: Channel[Int]
) {
    send(ready, 1)
    let outcome = recv_cancelable(ch, token)
    let code = match outcome {
        Result::Ok(ChannelRecvOutcome::Cancelled) => 42,
        Result::Ok(ChannelRecvOutcome::Received(value)) => value,
        Result::Ok(ChannelRecvOutcome::TimedOut) => 0 - 1,
        Result::Err(_) => 0 - 2
    }
    send(out, code)
}

fn main() -> Int {
    let tokens: Channel[CancellationToken] = channel()
    let ch: Channel[Int] = channel()
    let ready: Channel[Int] = channel()
    let out: Channel[Int] = channel()
    sync {
        spawn publish_token(tokens)
        let delegated = recv(tokens)
        spawn wait_with_delegated_token(delegated, ch, ready, out)
        let _started = recv(ready)
        cancel_token(delegated)
    }
    return recv(out)
}
"#;
    let (tree, bytecode) = run_both_vms(src);
    assert!(matches!(tree, Value::Int(42)));
    assert!(matches!(bytecode, Value::Int(42)));
}

#[test]
fn aot_explicit_token_wakes_waiter_in_an_unrelated_task_context() {
    let src = r#"
task publish_token(out: Channel[CancellationToken]) {
    send(out, current_cancel_token())
}

task wait_with_delegated_token(
    token: CancellationToken,
    ch: Channel[Int],
    ready: Channel[Int],
    out: Channel[Int]
) {
    send(ready, 1)
    let outcome = recv_cancelable(ch, token)
    let code = match outcome {
        Result::Ok(ChannelRecvOutcome::Cancelled) => 42,
        Result::Ok(ChannelRecvOutcome::Received(value)) => value,
        Result::Ok(ChannelRecvOutcome::TimedOut) => 0 - 1,
        Result::Err(_) => 0 - 2
    }
    send(out, code)
}

fn main() -> Int {
    let tokens: Channel[CancellationToken] = channel()
    let ch: Channel[Int] = channel()
    let ready: Channel[Int] = channel()
    let out: Channel[Int] = channel()
    sync {
        spawn publish_token(tokens)
        let delegated = recv(tokens)
        spawn wait_with_delegated_token(delegated, ch, ready, out)
        let _started = recv(ready)
        cancel_token(delegated)
    }
    return recv(out)
}
"#;
    let output = run_aot(src);
    assert!(
        output.status.success(),
        "AOT failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "42");
}
