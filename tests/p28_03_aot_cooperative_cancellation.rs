//! Phase 28 — AOT cooperative cancellation parity.

use nokymac::codegen::{compile_native_binary, emit_c11_program};
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use std::process::Command;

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

    let bin = std::env::temp_dir().join(format!(
        "nokyma_p28_aot_cancel_{}",
        std::process::id()
    ));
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
