mod common;

use common::make_temp_dir;
use std::fs;
use std::process::Command;

#[test]
fn test_cli_nokymac_test_json_junit_filter_and_failure_exit_code() {
    let exe = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p7_test_runner");
    let junit_file = dir.join("junit.xml");

    // 1. Run tests/fixtures/native_tests with --json and --junit
    let ok_run = Command::new(exe)
        .args([
            "test",
            "--json",
            "--junit",
            junit_file.to_str().unwrap(),
            "tests/fixtures/native_tests",
        ])
        .output()
        .unwrap();
    assert!(
        ok_run.status.success(),
        "nokymac test should pass: {}",
        String::from_utf8_lossy(&ok_run.stderr)
    );
    let stdout = String::from_utf8_lossy(&ok_run.stdout);
    assert!(stdout.contains("\"ok\":true"));
    assert!(stdout.contains("\"passed\":3"));
    assert!(stdout.contains("\"failed\":0"));

    let junit = fs::read_to_string(&junit_file).expect("junit.xml written");
    assert!(junit.contains("<testsuites tests=\"3\" failures=\"0\""));
    assert!(junit.contains("arithmetic and pipeline"));

    // 2. Verify --filter selects only matching test
    let filtered = Command::new(exe)
        .args([
            "test",
            "--json",
            "--filter",
            "clock",
            "tests/fixtures/native_tests",
        ])
        .output()
        .unwrap();
    assert!(filtered.status.success());
    let f_out = String::from_utf8_lossy(&filtered.stdout);
    assert!(f_out.contains("\"total\":1"));

    // 3. Verify failing assertion exits with non-zero code and reports error
    let failing = dir.join("fail_test.nk");
    fs::write(
        &failing,
        "test \"should fail\" {\n    assert(1 == 2, \"math broken\")\n}\n",
    )
    .unwrap();
    let fail_run = Command::new(exe)
        .args(["test", "--json", failing.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!fail_run.status.success());
    let fail_out = String::from_utf8_lossy(&fail_run.stdout);
    assert!(fail_out.contains("\"failed\":1"));
    assert!(fail_out.contains("math broken"));

    let _ = fs::remove_dir_all(&dir);
}
