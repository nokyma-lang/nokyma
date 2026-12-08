mod common;

use common::compile_to_ir;
use nokymac::codegen::compile_native_binary;
use std::process::Command;
use std::time::{Duration, Instant};

fn build_and_run_aot(src: &str, name: &str) -> std::process::Output {
    let ir = compile_to_ir(src).expect("compile_to_ir");
    let bin = std::env::temp_dir().join(format!("nokyma_p14_04_{}_{}", name, std::process::id()));
    compile_native_binary(&ir, &bin, None).expect("AOT compile");
    let out = Command::new(&bin).output().expect("run AOT binary");
    let _ = std::fs::remove_file(&bin);
    out
}

#[test]
fn p14_04_aot_signed_overflow_and_int64_min_div_trap_cleanly() {
    let overflow_src = r#"
fn main() -> Int {
    let max_i = 9223372036854775807
    return max_i + 1
}
"#;
    let out1 = build_and_run_aot(overflow_src, "overflow_add");
    assert!(
        !out1.status.success(),
        "signed i64 overflow must trap cleanly"
    );
    let err1 = String::from_utf8_lossy(&out1.stderr);
    assert!(
        err1.contains("overflow"),
        "expected overflow trap message, got: {}",
        err1
    );

    let div_min_src = r#"
fn main() -> Int {
    let min_i = -9223372036854775807 - 1
    return min_i / -1
}
"#;
    let out2 = build_and_run_aot(div_min_src, "int64_min_div");
    assert!(
        !out2.status.success(),
        "INT64_MIN / -1 must trap cleanly without SIGFPE"
    );
    let err2 = String::from_utf8_lossy(&out2.stderr);
    assert!(
        err2.contains("INT64_MIN"),
        "expected INT64_MIN trap message, got: {}",
        err2
    );
}

#[test]
fn p14_04_aot_hashed_nkmap_100k_entries_o1_performance() {
    let src = r#"
fn main() -> Int {
    let mut m: Map[String, Int] = map_new()
    let mut i = 0
    while i < 100000 {
        let k = "k" + to_string(i)
        m = map_set(m, k, i * 2)
        i = i + 1
    }
    let a = map_get(m, "k0", -1)
    let b = map_get(m, "k50000", -1)
    let c = map_get(m, "k99999", -1)
    let m2 = map_remove(m, "k50000")
    let gone = map_has(m2, "k50000")
    let n = map_len(m2)
    let flag = if gone { 0 } else { 1 }
    return a + b + c + n + flag
}
"#;
    let ir = compile_to_ir(src).expect("compile_to_ir");
    let bin = std::env::temp_dir().join(format!("nokyma_p14_04_map100k_{}", std::process::id()));
    compile_native_binary(&ir, &bin, None).expect("AOT compile 100k map");
    let started = Instant::now();
    let out = Command::new(&bin).output().expect("run 100k map");
    let elapsed = started.elapsed();
    let _ = std::fs::remove_file(&bin);

    assert!(
        out.status.success(),
        "100k map binary failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    // 0 + 100000 + 199998 + 99999 + 1 = 399998
    assert!(
        stdout.contains("399998"),
        "expected 399998 in stdout, got: {}",
        stdout
    );
    assert!(
        elapsed < Duration::from_secs(3),
        "100k hashed NkMap should finish in <3s, took {:?}",
        elapsed
    );
}
