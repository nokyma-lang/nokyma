//! Phase 28 — AOT cooperative cancellation parity.

use nokymac::codegen::{compile_native_binary, emit_c11_program};
use nokymac::frontend::{ast::BinaryOp, lexer, parser};
use nokymac::ir::{
    IrExpr, IrFunction, IrMatchArm, IrModule, IrParam, IrPattern, IrStmt, IrType, lower, perceus,
};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn aot_parent_failure_cancels_nested_descendant_loop() {
    let src = r#"
task spinning_child() {
    while true {
    }
}

task failing_parent(divisor: Int) {
    spawn spinning_child()
    let _ = 1 / divisor
}

fn main() -> Int {
    sync {
        spawn failing_parent(0)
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
    let out = Command::new(&bin)
        .env("NOKYMA_AOT_STATS", "1")
        .output()
        .expect("run AOT");
    let _ = std::fs::remove_file(&bin);

    assert!(!out.status.success(), "parent task failure must propagate");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("[AOT-TASK-OUTCOME] cancelled"),
        "nested child was not observed as cancelled: {stderr}"
    );
    assert!(
        stderr.contains("División por cero")
            && stderr.contains("Error propagado desde tarea AOT en sync"),
        "expected original parent failure after descendant cancellation, got: {}",
        stderr
    );
}

fn aot_cancelable_channel_waiter_is_woken(operation: &str, fill_channel: bool) {
    let call = |name: &str, args: Vec<IrExpr>| IrExpr::Call {
        callee: Box::new(IrExpr::Var(name.to_string())),
        args,
    };
    let int = |value| IrExpr::Literal(nokymac::frontend::ast::Literal::Int(value));
    let string =
        |value: &str| IrExpr::Literal(nokymac::frontend::ast::Literal::String(value.to_string()));
    let var = |name: &str| IrExpr::Var(name.to_string());

    let worker = IrFunction {
        name: "blocked_worker".into(),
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
            IrStmt::Let {
                name: "token".into(),
                value: call("current_cancel_token", vec![]),
            },
            IrStmt::Expr(match operation {
                "send_cancelable" => call(operation, vec![var("channel"), int(2), var("token")]),
                "recv_timeout_cancelable" => {
                    call(operation, vec![var("channel"), int(10_000), var("token")])
                }
                _ => call(operation, vec![var("channel"), var("token")]),
            }),
            IrStmt::Expr(call("print", vec![string("cancelled-worker-continued")])),
        ],
    };

    let parent_body = vec![
        IrStmt::Spawn(call("blocked_worker", vec![var("channel"), var("ready")])),
        IrStmt::Spawn(call("blocked_worker", vec![var("channel"), var("ready")])),
        IrStmt::Expr(call("recv", vec![var("ready")])),
        IrStmt::Expr(call("recv", vec![var("ready")])),
        IrStmt::Let {
            name: "attempts".into(),
            value: int(0),
        },
        IrStmt::While {
            condition: IrExpr::Binary {
                op: BinaryOp::And,
                left: Box::new(IrExpr::Binary {
                    op: BinaryOp::Lt,
                    left: Box::new(call("channel_waiter_count", vec![var("channel")])),
                    right: Box::new(int(2)),
                }),
                right: Box::new(IrExpr::Binary {
                    op: BinaryOp::Lt,
                    left: Box::new(var("attempts")),
                    right: Box::new(int(2000)),
                }),
            },
            body: vec![
                IrStmt::Expr(call("sleep_ms", vec![int(1)])),
                IrStmt::Assign {
                    target: "attempts".into(),
                    value: IrExpr::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(var("attempts")),
                        right: Box::new(int(1)),
                    },
                },
            ],
        },
        IrStmt::Assert {
            condition: IrExpr::Binary {
                op: BinaryOp::Gte,
                left: Box::new(call("channel_waiter_count", vec![var("channel")])),
                right: Box::new(int(2)),
            },
            message: "workers did not enter channel waits".into(),
        },
        IrStmt::Assert {
            condition: IrExpr::Literal(nokymac::frontend::ast::Literal::Bool(false)),
            message: "cancel parent task while workers wait".into(),
        },
    ];
    let failing_parent = IrFunction {
        name: "failing_parent".into(),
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
        body: parent_body,
    };

    let mut main_body = vec![
        IrStmt::Let {
            name: "channel".into(),
            value: if fill_channel {
                call("channel_bounded", vec![int(1)])
            } else {
                call("channel", vec![])
            },
        },
        IrStmt::Let {
            name: "ready".into(),
            value: call("channel", vec![]),
        },
    ];
    if fill_channel {
        main_body.push(IrStmt::Expr(call("send", vec![var("channel"), int(1)])));
    }
    main_body.push(IrStmt::Spawn(call(
        "failing_parent",
        vec![var("channel"), var("ready")],
    )));

    let module = IrModule {
        functions: vec![
            worker,
            failing_parent,
            IrFunction {
                name: "main".into(),
                params: vec![],
                return_type: IrType::Unit,
                is_task: false,
                body: main_body,
            },
        ],
        types: vec![],
    };
    let mut module = module;
    perceus::PerceusPass::transform_module(&mut module);

    let bin = std::env::temp_dir().join(format!(
        "nokyma_p28_aot_cancelable_{}_{}",
        std::process::id(),
        operation
    ));
    compile_native_binary(&module, &bin, None).expect("compile cancelable channel AOT");
    let started = Instant::now();
    let mut child = Command::new(&bin)
        .env("NOKYMA_AOT_STATS", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run cancelable channel AOT");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if child
            .try_wait()
            .expect("poll cancelable channel AOT")
            .is_some()
        {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let timed_out = child
                .wait_with_output()
                .expect("collect timed-out cancelable channel AOT");
            let _ = std::fs::remove_file(&bin);
            panic!(
                "AOT cancellation did not wake blocked channel waiters within 5s; stdout: {}; stderr: {}",
                String::from_utf8_lossy(&timed_out.stdout),
                String::from_utf8_lossy(&timed_out.stderr)
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let out = child
        .wait_with_output()
        .expect("collect cancelable channel AOT output");
    let elapsed = started.elapsed();
    let _ = std::fs::remove_file(&bin);

    assert!(
        elapsed < Duration::from_secs(4),
        "AOT cancellation waited for a timeout instead of waking the channel: {elapsed:?}"
    );
    assert!(!out.status.success(), "parent assertion must fail");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stdout.contains("cancelled-worker-continued"),
        "cancelled worker passed its next checkpoint: {stdout}"
    );
    assert!(
        stderr.contains("Violación de contrato AOT: cancel parent task while workers wait"),
        "both workers must be confirmed blocked before parent failure: {stderr}"
    );
    assert!(
        stderr.matches("[AOT-TASK-OUTCOME] cancelled").count() >= 2,
        "both blocked workers must be cancelled: {stderr}"
    );
    assert!(
        !stderr.contains("destroyed with active channel waiters"),
        "channel waiter registrations leaked past task completion: {stderr}"
    );
}

#[test]
fn aot_parent_failure_wakes_cancelable_bounded_sender() {
    aot_cancelable_channel_waiter_is_woken("send_cancelable", true);
}

#[test]
fn aot_parent_failure_wakes_cancelable_receiver() {
    aot_cancelable_channel_waiter_is_woken("recv_cancelable", false);
}

#[test]
fn aot_parent_failure_wakes_cancelable_timed_receiver() {
    aot_cancelable_channel_waiter_is_woken("recv_timeout_cancelable", false);
}

#[test]
fn aot_negative_cancelable_timeout_returns_result_error() {
    let call = |name: &str, args: Vec<IrExpr>| IrExpr::Call {
        callee: Box::new(IrExpr::Var(name.to_string())),
        args,
    };
    let int = |value| IrExpr::Literal(nokymac::frontend::ast::Literal::Int(value));
    let var = |name: &str| IrExpr::Var(name.to_string());
    let module = IrModule {
        functions: vec![IrFunction {
            name: "main".into(),
            params: vec![],
            return_type: IrType::Unit,
            is_task: false,
            body: vec![
                IrStmt::Let {
                    name: "channel".into(),
                    value: call("channel", vec![]),
                },
                IrStmt::Let {
                    name: "token".into(),
                    value: call("current_cancel_token", vec![]),
                },
                IrStmt::Expr(IrExpr::Match {
                    target: Box::new(call(
                        "recv_timeout_cancelable",
                        vec![var("channel"), int(-1), var("token")],
                    )),
                    arms: vec![
                        IrMatchArm {
                            pattern: IrPattern::Variant {
                                enum_name: Some("ChannelRecvOutcome".into()),
                                variant: "Ok".into(),
                                subpatterns: vec![IrPattern::Wildcard],
                            },
                            body: vec![IrStmt::Expr(call(
                                "print",
                                vec![IrExpr::Literal(nokymac::frontend::ast::Literal::String(
                                    "unexpected Ok".into(),
                                ))],
                            ))],
                        },
                        IrMatchArm {
                            pattern: IrPattern::Variant {
                                enum_name: Some("ChannelRecvOutcome".into()),
                                variant: "Err".into(),
                                subpatterns: vec![IrPattern::Variable("message".into())],
                            },
                            body: vec![IrStmt::Expr(call("print", vec![var("message")]))],
                        },
                    ],
                }),
            ],
        }],
        types: vec![],
    };
    let mut module = module;
    perceus::PerceusPass::transform_module(&mut module);
    let bin = std::env::temp_dir().join(format!(
        "nokyma_p28_aot_negative_timeout_{}",
        std::process::id()
    ));
    compile_native_binary(&module, &bin, None).expect("compile negative-timeout AOT");
    let out = Command::new(&bin)
        .output()
        .expect("run negative-timeout AOT");
    let _ = std::fs::remove_file(&bin);
    assert!(
        out.status.success(),
        "invalid timeout should be a recoverable Result error"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("non-negative") && !stdout.contains("unexpected Ok"),
        "expected Result::Err for negative timeout, got: {stdout}"
    );
}
