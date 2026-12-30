//! Phase 57 (`v2.8`, Milestone `#54`: `#242`, `#243`):
//! - `#242`: Nokyma Gym public benchmark (104 tasks including 20 adversarial security oracles)
//!   executed via `nokymac eval` producing reproducible JSONL + Markdown scorecards.
//! - `#243`: Strict GBNF grammar validation (`scripts/validate_gbnf.py`), zero drift with
//!   `nokymac grammar --gbnf`, and syntax-checked adapters for llama.cpp, Ollama, and vLLM.

use std::path::PathBuf;
use std::process::Command;

fn nokymac() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p57_242_nokyma_gym_104_tasks_and_eval_scorecards() {
    let dir = std::env::temp_dir().join(format!("nokyma_p57_eval_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let out_jsonl = dir.join("gym.jsonl");
    let out_md = dir.join("gym_scorecard.md");
    let suite = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("evals/gym/tasks.jsonl");

    let out = Command::new(nokymac())
        .args([
            "eval",
            suite.to_str().unwrap(),
            "--json",
            "--out-jsonl",
            out_jsonl.to_str().unwrap(),
            "--out-md",
            out_md.to_str().unwrap(),
        ])
        .output()
        .expect("run nokymac eval");

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "nokymac eval failed:\nstdout: {}\nstderr: {}",
        stdout,
        stderr
    );
    assert!(
        stdout.contains("\"ok\":true")
            && stdout.contains("\"total\":104")
            && stdout.contains("\"passed\":104")
            && stdout.contains("\"failed\":0")
            && stdout.contains("\"security_total\":20")
            && stdout.contains("\"security_passed\":20"),
        "Unexpected eval summary JSON: {}",
        stdout
    );

    let jsonl_lines = std::fs::read_to_string(&out_jsonl)
        .expect("read gym.jsonl")
        .lines()
        .count();
    assert_eq!(jsonl_lines, 104, "Expected 104 JSONL result rows");

    let md = std::fs::read_to_string(&out_md).expect("read gym_scorecard.md");
    for cat in [
        "`algorithms`",
        "`contracts`",
        "`mcp_a2a`",
        "`security_adversarial`",
        "`ergonomics`",
    ] {
        assert!(
            md.contains(cat),
            "Markdown scorecard missing category {}:\n{}",
            cat,
            md
        );
    }

    // Filtered run for adversarial security arm
    let sec_out = Command::new(nokymac())
        .args([
            "eval",
            suite.to_str().unwrap(),
            "--filter",
            "security_adversarial",
            "--json",
        ])
        .output()
        .expect("run filtered nokymac eval");
    assert!(sec_out.status.success());
    let sec_json = String::from_utf8_lossy(&sec_out.stdout);
    assert!(
        sec_json.contains("\"total\":20") && sec_json.contains("\"passed\":20"),
        "Expected 20/20 adversarial security oracles, got: {}",
        sec_json
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p57_243_gbnf_validator_and_adapters_smoke() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // 1. Validate docs/ai_ready/nokyma.gbnf with strict GBNF recursive-descent parser
    let val = Command::new("python3")
        .arg(manifest_dir.join("scripts/validate_gbnf.py"))
        .output()
        .expect("run validate_gbnf.py");
    assert!(
        val.status.success(),
        "validate_gbnf.py failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&val.stdout),
        String::from_utf8_lossy(&val.stderr)
    );

    // 2. Verify `nokymac grammar --gbnf` matches docs/ai_ready/nokyma.gbnf byte-for-byte
    let cli_gbnf = Command::new(nokymac())
        .args(["grammar", "--gbnf"])
        .output()
        .expect("nokymac grammar --gbnf");
    assert!(cli_gbnf.status.success());
    let disk_gbnf =
        std::fs::read_to_string(manifest_dir.join("docs/ai_ready/nokyma.gbnf")).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&cli_gbnf.stdout),
        disk_gbnf,
        "CLI grammar --gbnf drifted from docs/ai_ready/nokyma.gbnf"
    );

    // 3. Syntax-check llama.cpp, Ollama, and vLLM adapters
    let sh_chk = Command::new("bash")
        .args([
            "-n",
            manifest_dir
                .join("docs/ai_ready/gbnf_adapters/llamacpp_adapter.sh")
                .to_str()
                .unwrap(),
        ])
        .output()
        .expect("bash -n llamacpp_adapter.sh");
    assert!(sh_chk.status.success(), "llamacpp_adapter.sh syntax error");

    for py in ["ollama_adapter.py", "vllm_adapter.py"] {
        let p = manifest_dir.join("docs/ai_ready/gbnf_adapters").join(py);
        let py_chk = Command::new("python3")
            .args(["-m", "py_compile", p.to_str().unwrap()])
            .output()
            .expect("py_compile adapter");
        assert!(
            py_chk.status.success(),
            "{} syntax error: {}",
            py,
            String::from_utf8_lossy(&py_chk.stderr)
        );
    }
}
