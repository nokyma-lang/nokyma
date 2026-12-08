use nokymac::frontend::loader::load_program_from_file;
use nokymac::semantic::typecheck::TypeChecker;
use std::fs;
use std::path::PathBuf;

fn extract_blocks(md: &str, fence: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut in_block = false;
    let mut current = String::new();
    let open = format!("```{}", fence);
    for line in md.lines() {
        let trimmed = line.trim();
        if !in_block && trimmed == open {
            in_block = true;
            current.clear();
        } else if in_block && trimmed == "```" {
            in_block = false;
            blocks.push(current.clone());
        } else if in_block {
            current.push_str(line);
            current.push('\n');
        }
    }
    blocks
}

fn check_snippet(name: &str, code: &str) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("nokyma_p16_03_{}.nk", name));
    fs::write(&tmp, code).map_err(|e| e.to_string())?;
    let res = load_program_from_file(&tmp)
        .map_err(|e| e.message)
        .and_then(|(prog, _)| {
            TypeChecker::new()
                .check_program(&prog)
                .map_err(|e| e.message)
        });
    let _ = fs::remove_file(&tmp);
    res
}

#[test]
fn p16_03_llms_txt_good_examples_pass_and_bad_examples_fail() {
    let llms = fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("llms.txt"))
        .expect("root llms.txt must exist");
    let prompt = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/ai_ready/system_prompt_compact.md"),
    )
    .expect("system_prompt_compact.md must exist");

    // Verify failure semantics & Float money ban are documented in both files
    assert!(llms.contains("NEVER use `Float` for money"));
    assert!(llms.contains("Perceus Linear `Drop` Rollback"));
    assert!(prompt.contains("NEVER use `Float` for Money"));
    assert!(prompt.contains("Failure Semantics Matrix"));
    assert!(
        prompt.len() / 4 < 1500,
        "compact prompt must remain < 1500 tokens"
    );

    let good_blocks = extract_blocks(&llms, "nokyma-good");
    let bad_blocks = extract_blocks(&llms, "nokyma-bad");
    assert!(
        good_blocks.len() >= 5,
        "expected >= 5 GOOD pitfall examples"
    );
    assert!(bad_blocks.len() >= 4, "expected >= 4 BAD pitfall examples");

    for (i, code) in good_blocks.iter().enumerate() {
        check_snippet(&format!("good_{}", i), code)
            .unwrap_or_else(|e| panic!("GOOD example #{} in llms.txt failed check: {}", i, e));
    }

    for (i, code) in bad_blocks.iter().enumerate() {
        let res = check_snippet(&format!("bad_{}", i), code);
        assert!(
            res.is_err(),
            "BAD example #{} in llms.txt unexpectedly compiled!\n{}",
            i,
            code
        );
    }
}
