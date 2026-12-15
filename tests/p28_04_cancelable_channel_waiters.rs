//! Phase 28 — cancelable channel waiters in the shared Rust VMs.

use nokymac::ir::{IrExpr, IrFunction, IrModule, IrParam, IrStmt, IrType};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::VirtualMachine;
use std::sync::mpsc;
use std::time::Duration;

fn cancelable_sender_module() -> IrModule {
    let call = |name: &str, args: Vec<IrExpr>| IrExpr::Call {
        callee: Box::new(IrExpr::Var(name.to_string())),
        args,
    };
    let int = |value| IrExpr::Literal(nokymac::frontend::ast::Literal::Int(value));
    let var = |name: &str| IrExpr::Var(name.to_string());

    let worker = IrFunction {
        name: "blocked_sender".into(),
        params: vec![
            IrParam {
                name: "channel".into(),
                ty: IrType::Named("Channel[Int]".into()),
                qualifier: None,
            },
            IrParam {
                name: "ready".into(),
                ty: IrType::Named("Channel[Int]".into()),
                qualifier: None,
            },
        ],
        return_type: IrType::Unit,
        is_task: true,
        body: vec![
            IrStmt::Expr(call("send", vec![var("ready"), int(1)])),
            IrStmt::Expr(call(
                "send_cancelable",
                vec![var("channel"), int(2)],
            )),
            // The cancellation checkpoint before this statement must stop the worker.
            IrStmt::Assert {
                condition: IrExpr::Literal(nokymac::frontend::ast::Literal::Bool(false)),
                message: "cancelled worker continued".into(),
            },
        ],
    };

    let main = IrFunction {
        name: "main".into(),
        params: vec![],
        return_type: IrType::Unit,
        is_task: false,
        body: vec![
            IrStmt::Let {
                name: "channel".into(),
                value: call("channel_bounded", vec![int(1)]),
            },
            IrStmt::Let {
                name: "ready".into(),
                value: call("channel", vec![]),
            },
            IrStmt::Expr(call("send", vec![var("channel"), int(1)])),
            IrStmt::Spawn(call(
                "blocked_sender",
                vec![var("channel"), var("ready")],
            )),
            IrStmt::Expr(call("recv", vec![var("ready")])),
            IrStmt::Expr(call("sleep_ms", vec![int(30)])),
            IrStmt::Assert {
                condition: IrExpr::Literal(nokymac::frontend::ast::Literal::Bool(false)),
                message: "parent failure triggers cancellation".into(),
            },
        ],
    };

    let mut module = IrModule {
        functions: vec![worker, main],
        types: vec![],
    };
    nokymac::ir::perceus::PerceusPass::transform_module(&mut module);
    module
}

fn assert_finishes_with_parent_failure(run: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(run());
    });

    let result = rx
        .recv_timeout(Duration::from_secs(3))
        .expect("cancelable channel wait did not wake after parent failure");
    assert!(
        result.is_err(),
        "the parent assertion must remain the observable failure"
    );
}

#[test]
fn ir_vm_wakes_cancelable_sender_on_parent_failure() {
    let module = cancelable_sender_module();
    let main = module.functions.iter().find(|f| f.name == "main").unwrap().clone();
    assert_finishes_with_parent_failure(move || {
        let mut vm = VirtualMachine::new(&module);
        vm.execute_function(&main, Vec::new()).map(|_| ())
    });
}

#[test]
fn bytecode_vm_wakes_cancelable_sender_on_parent_failure() {
    let module = cancelable_sender_module();
    let compiled = BytecodeCompiler::compile_module(&module).unwrap();
    assert_finishes_with_parent_failure(move || {
        let mut vm = BytecodeVm::new(compiled);
        vm.execute_function("main", Vec::new()).map(|_| ())
    });
}
