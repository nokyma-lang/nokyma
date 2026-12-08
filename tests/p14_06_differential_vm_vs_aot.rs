mod common;

use common::{compile_to_ir, run_both_vms};
use nokymac::codegen::compile_native_binary;
use nokymac::frontend::{lexer, parser};
use nokymac::runtime::vm::Value;
use std::process::Command;

fn run_triple_differential_int(src: &str, tag: &str) -> i64 {
    let ir = compile_to_ir(src).expect("compile_to_ir");
    let (tw_res, bc_res, _) = run_both_vms(src, vec![]);
    let tw_int = match tw_res.expect("Tree-Walk VM ok") {
        Value::Int(n) => n,
        other => panic!("Tree-Walk expected Int, got {:?}", other),
    };
    let bc_int = match bc_res.expect("Bytecode VM ok") {
        Value::Int(n) => n,
        other => panic!("Bytecode expected Int, got {:?}", other),
    };
    assert_eq!(tw_int, bc_int, "Tree-Walk vs Bytecode mismatch for {}", tag);

    let bin = std::env::temp_dir().join(format!("nokyma_diff_{}_{}", tag, std::process::id()));
    compile_native_binary(&ir, &bin, None).expect("AOT compile");
    let out = Command::new(&bin).output().expect("AOT exec");
    let _ = std::fs::remove_file(&bin);
    assert!(
        out.status.success(),
        "AOT failed for {}: {}",
        tag,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let expected_str = tw_int.to_string();
    assert!(
        stdout.contains(&expected_str),
        "AOT vs VM mismatch for {}: VM={}, AOT stdout={}",
        tag,
        expected_str,
        stdout
    );
    tw_int
}

#[test]
fn p14_06_differential_vm_bytecode_aot_boundary_values_and_collections() {
    // 1. Boundary integer arithmetic (0, negative, INT64_MIN + 1, modulo, comparisons)
    let boundary_src = r#"
fn main() -> Int {
    let zero = 0
    let neg = -42
    let min_plus_1 = -9223372036854775807
    let a = (min_plus_1 + 9223372036854775807) + zero
    let b = (neg * -3) / 2 + (17 % 5)
    let c = if min_plus_1 < zero { 100 } else { 0 }
    return a + b + c
}
"#;
    assert_eq!(run_triple_differential_int(boundary_src, "boundary"), 165);

    // 2. Empty lists, empty maps, mutations, and COW sharing
    let collections_src = r#"
fn main() -> Int {
    let mut xs: List[Int] = []
    let mut m: Map[String, Int] = map_new()
    let empty_len = xs.length + map_len(m)
    xs.push(10)
    xs.push(20)
    let ys = xs
    xs.push(30)
    m = map_set(m, "a", 7)
    let m2 = m
    m = map_set(m, "a", 99)
    return empty_len + ys.length * 10 + xs.length * 100 + map_get(m2, "a", 0) + map_get(m, "a", 0)
}
"#;
    assert_eq!(
        run_triple_differential_int(collections_src, "collections"),
        426
    );

    // 3. Deterministic LCG property loop exercising 50 iterations across all 3 engines
    let prop_src = r#"
fn step(seed: Int) -> Int {
    return ((seed * 1103515245 + 12345) % 2147483647)
}

fn main() -> Int {
    let mut s = 1234567
    let mut acc = 0
    let mut i = 0
    while i < 50 {
        s = step(s)
        let v = s % 97
        if (v % 2) == 0 {
            acc = acc + v
        } else {
            acc = acc - v
        }
        i = i + 1
    }
    return acc
}
"#;
    let _ = run_triple_differential_int(prop_src, "lcg_prop");
}

#[test]
fn p14_06_deterministic_fuzz_lexer_and_parser_never_panic() {
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let alphabet = b"fn let mut struct enum type match if else while return import ()[]{}<>=+-*/!:,.\"' \n\t0123456789abc_";
    for _case in 0..300 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let len = (seed % 96) as usize;
        let mut buf = String::with_capacity(len);
        for _ in 0..len {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let idx = (seed as usize) % alphabet.len();
            buf.push(alphabet[idx] as char);
        }
        if let Ok(tokens) = lexer::tokenize(&buf) {
            let _ = parser::Parser::new(tokens).parse_program();
        }
    }
}
