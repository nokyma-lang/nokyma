mod common;

use common::make_temp_dir;
use nokymac::fmt::format_source;
use std::fs;
use std::process::Command;

#[test]
fn test_formatter_idempotency_precedence_and_docs() {
    let messy = r#"
/// Computes weighted score.
fn   score( a:Int,b:Int ) -> Int
requires a>0
ensures result>=0
{
let   x = (a+b)*2
if x>10{
return x-1
}else{
return x
}
}

test "score check" {
assert(score(3,4)==13, "expected 13")
}
"#;
    let once = format_source(messy).expect("first format must succeed");
    let twice = format_source(&once).expect("second format must succeed");
    assert_eq!(once, twice, "Formatter must be strictly idempotent");
    assert!(once.contains("/// Computes weighted score."));
    assert!(once.contains("fn score(a: Int, b: Int) -> Int"));
    assert!(once.contains("(a + b) * 2"));
    assert!(once.contains("test \"score check\""));
}

#[test]
fn test_formatter_idempotent_on_fixture_files() {
    for path in [
        "tests/fixtures/aot_benchmarks/fib_collatz.nk",
        "tests/fixtures/pet_shop/domain.nk",
    ] {
        let src = fs::read_to_string(path).expect("read fixture file");
        let f1 = format_source(&src).expect("format fixture file once");
        let f2 = format_source(&f1).expect("format fixture file twice");
        assert_eq!(f1, f2, "Formatter must be idempotent on {}", path);
    }
}

#[test]
fn test_cli_fmt_check_and_in_place_format() {
    let dir = make_temp_dir("p7_fmt");
    let file = dir.join("sample.nk");
    fs::write(&file, "fn main()->Int{\nreturn 1+2*3\n}\n").unwrap();

    let exe = env!("CARGO_BIN_EXE_nokymac");

    // 1. --check must fail on unformatted file
    let check1 = Command::new(exe)
        .args(["fmt", "--check", file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!check1.status.success(), "--check should fail before fmt");

    // 2. fmt formats in place
    let fmt = Command::new(exe)
        .args(["fmt", file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(fmt.status.success(), "fmt should succeed");

    // 3. --check now succeeds
    let check2 = Command::new(exe)
        .args(["fmt", "--check", file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(check2.status.success(), "--check should pass after fmt");

    let _ = fs::remove_dir_all(&dir);
}
