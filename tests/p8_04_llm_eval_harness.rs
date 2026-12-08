mod common;

use common::make_temp_dir;
use nokyma_json::{JsonVal, parse_json_str};
use nokymac::fmt::format_source;
use nokymac::test_runner::run_tests;
use std::fs;

#[test]
fn test_compact_system_prompt_token_budget_and_eval_reference_suite() {
    // 1. Verify compact system prompt stays well under 4,000 tokens (~4 chars/token)
    let prompt = fs::read_to_string("docs/ai_ready/system_prompt_compact.md")
        .expect("system_prompt_compact.md must exist");
    let approx_tokens = prompt.len() / 4;
    assert!(
        approx_tokens < 4000,
        "Compact system prompt too large: ~{} tokens (limit 4000)",
        approx_tokens
    );
    assert!(prompt.contains("map_new()"));
    assert!(prompt.contains("expr?"));
    assert!(prompt.contains("nokymac test"));

    // 2. Parse evals/tasks.json and execute every reference solution through fmt + nokymac test
    let raw = fs::read_to_string("evals/tasks.json").expect("evals/tasks.json must exist");
    let parsed = parse_json_str(&raw).expect("valid JSON in evals/tasks.json");
    let tasks = match parsed {
        JsonVal::Obj(root) => match root.get("tasks") {
            Some(JsonVal::Arr(arr)) => arr.clone(),
            _ => panic!("missing tasks array"),
        },
        _ => panic!("root must be object"),
    };
    assert!(
        tasks.len() >= 60,
        "expected at least 60 enterprise eval tasks, found {}",
        tasks.len()
    );

    let dir = make_temp_dir("p8_evals");
    for task in &tasks {
        let obj = match task {
            JsonVal::Obj(m) => m,
            _ => panic!("task must be object"),
        };
        let id = match obj.get("id") {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => panic!("missing id"),
        };
        let reference = match obj.get("reference") {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => panic!("missing reference for {}", id),
        };

        // Formatter idempotency
        let f1 =
            format_source(&reference).unwrap_or_else(|e| panic!("fmt failed on {}: {}", id, e));
        let f2 = format_source(&f1).unwrap_or_else(|e| panic!("fmt2 failed on {}: {}", id, e));
        assert_eq!(f1, f2, "fmt not idempotent on {}", id);

        // Execute via native test runner
        let nk_path = dir.join(format!("{}.nk", id));
        fs::write(&nk_path, &f1).unwrap();
        let report = run_tests(&[nk_path], None)
            .unwrap_or_else(|e| panic!("run_tests error on {}: {}", id, e));
        assert!(
            report.total >= 1 && report.failed == 0,
            "eval task '{}' failed: {:?}",
            id,
            report
        );
    }

    let _ = fs::remove_dir_all(&dir);
}
