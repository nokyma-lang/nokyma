//! Fase 9.3 — `err_context` con `?`, Concurrencia Estructurada (Channels + Tasks)
//! y primeros módulos *self-hosted* `std/*.nk` escritos en Nokyma.

use std::fs;
use std::process::Command;

#[test]
fn test_selfhosted_std_modules_pass_fmt_and_native_tests() {
    let exe = env!("CARGO_BIN_EXE_nokymac");

    let fmt = Command::new(exe)
        .args(["fmt", "--check", "std"])
        .output()
        .expect("Failed to run nokymac fmt --check std");
    assert!(
        fmt.status.success(),
        "std/*.nk is not canonically formatted:\n{}",
        String::from_utf8_lossy(&fmt.stderr)
    );

    let test_run = Command::new(exe)
        .args(["test", "--json", "std"])
        .output()
        .expect("Failed to run nokymac test --json std");
    assert!(
        test_run.status.success(),
        "Self-hosted std/*.nk tests failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&test_run.stdout),
        String::from_utf8_lossy(&test_run.stderr)
    );
    let stdout = String::from_utf8_lossy(&test_run.stdout);
    assert!(
        stdout.contains("\"ok\":true") && stdout.contains("\"failed\":0"),
        "Expected all self-hosted std tests to pass, got: {}",
        stdout
    );
}

#[test]
fn test_err_context_try_chaining_and_structured_channel_concurrency() {
    let tmp = std::env::temp_dir().join("nokyma_p9_03_concurrency.nk");
    let src = r#"
fn parse_with_context(raw: String) -> JsonParseResult {
    let doc = err_context(json_parse(raw), "parsing webhook body")?
    return JsonParseResult::JsonOk(doc)
}

task worker(ch: Channel[Int], base: Int) {
    send(ch, base * 2)
}

fn main() -> Int {
    let bad = parse_with_context("{broken")
    let err_msg = match bad {
        JsonParseResult::JsonOk(_) => "",
        JsonParseResult::JsonInvalid(e) => e
    }
    assert(str_starts_with(err_msg, "parsing webhook body:"), "err_context propagated via ?")

    let ch: Channel[Int] = channel()
    spawn worker(ch, 21)
    let res = recv(ch)
    assert(res == 42, "structured concurrency channel result")
    print(res)
    return 0
}
"#;
    fs::write(&tmp, src).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .expect("Failed to run nokymac");
    let _ = fs::remove_file(&tmp);

    assert!(
        out.status.success(),
        "Concurrency/err_context program failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("\n42\n"),
        "Unexpected stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}
