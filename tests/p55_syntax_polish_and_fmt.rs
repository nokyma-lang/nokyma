//! Phase 55 (`v2.6`, `#239`):
//! - Index assignment `m[k] = v` (Map) and `xs[i] = v` (List) with immutability enforcement.
//! - Tuple literals `(a, b)`, tuple types `(T1, T2)`, `.0`/`.1` access, and `let (a, b) = ...`
//!   destructuring (including `_` wildcards and compile-time arity checks).
//! - Canonical `nokymac fmt` normalization: `.len()` -> `.length`, `borrow t: T` -> `t: borrow T`,
//!   plus idempotent formatting of tuples and index assignments.

use nokymac::fmt::format_source;
use std::process::Command;

fn nokymac() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p55_239_index_assignment_map_and_list() {
    let dir = std::env::temp_dir().join(format!("nokyma_p55_idx_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let ok_path = dir.join("idx_ok.nk");
    std::fs::write(
        &ok_path,
        r#"
fn main() -> Int {
    let mut m: Map[String, Int] = map_new()
    m["a"] = 10
    m["b"] = 20
    m["a"] = 99
    assert(m["a"] == 99)
    assert(m["b"] == 20)
    assert(m.length == 2)

    let mut xs = [1, 2, 3]
    xs[0] = 40
    xs[2] = xs[0] + xs[1]
    assert(xs[0] == 40)
    assert(xs[1] == 2)
    assert(xs[2] == 42)

    return 0
}
"#,
    )
    .unwrap();

    let out = Command::new(nokymac())
        .args(["run", ok_path.to_str().unwrap()])
        .output()
        .expect("run idx_ok.nk");
    assert!(
        out.status.success(),
        "idx_ok.nk failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    // Immutable variable must reject index assignment at compile time
    let immut_path = dir.join("idx_immut.nk");
    std::fs::write(
        &immut_path,
        r#"
fn main() -> Int {
    let xs = [1, 2, 3]
    xs[0] = 99
    return 0
}
"#,
    )
    .unwrap();
    let immut_out = Command::new(nokymac())
        .args(["check", immut_path.to_str().unwrap()])
        .output()
        .expect("check idx_immut.nk");
    assert!(
        !immut_out.status.success(),
        "Index assignment on immutable variable must fail check"
    );

    // Out-of-bounds list index assignment must fail at runtime
    let oob_path = dir.join("idx_oob.nk");
    std::fs::write(
        &oob_path,
        r#"
fn main() -> Int {
    let mut xs = [1, 2]
    xs[5] = 99
    return 0
}
"#,
    )
    .unwrap();
    let oob_out = Command::new(nokymac())
        .args(["run", oob_path.to_str().unwrap()])
        .output()
        .expect("run idx_oob.nk");
    assert!(
        !oob_out.status.success(),
        "Out-of-bounds list index assignment must fail at runtime"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p55_239_tuple_literals_returns_destructuring_and_dot_index() {
    let dir = std::env::temp_dir().join(format!("nokyma_p55_tuple_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let ok_path = dir.join("tuple_ok.nk");
    std::fs::write(
        &ok_path,
        r#"
fn divmod(a: Int, b: Int) -> (Int, Int) {
    return (a / b, a % b)
}

fn describe(code: Int) -> (Int, String, Bool) {
    return (code, "ok", code == 200)
}

fn main() -> Int {
    let (q, r) = divmod(17, 5)
    assert(q == 3)
    assert(r == 2)

    let (code, _, is_ok) = describe(200)
    assert(code == 200)
    assert(is_ok)

    let pair: (Int, String) = (7, "nokyma")
    assert(pair.0 == 7)
    assert(pair.1 == "nokyma")

    return 0
}
"#,
    )
    .unwrap();

    let out = Command::new(nokymac())
        .args(["run", ok_path.to_str().unwrap()])
        .output()
        .expect("run tuple_ok.nk");
    assert!(
        out.status.success(),
        "tuple_ok.nk failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    // Arity mismatch in destructuring must fail check
    let bad_path = dir.join("tuple_bad_arity.nk");
    std::fs::write(
        &bad_path,
        r#"
fn main() -> Int {
    let (a, b, c) = (1, 2)
    return a + b + c
}
"#,
    )
    .unwrap();
    let bad_out = Command::new(nokymac())
        .args(["check", bad_path.to_str().unwrap()])
        .output()
        .expect("check tuple_bad_arity.nk");
    assert!(
        !bad_out.status.success(),
        "Tuple destructuring arity mismatch must fail check"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p55_239_canonical_fmt_length_borrow_tuples_and_index_assign() {
    let raw = r#"
fn inspect_len(borrow s: String, xs: List[Int]) -> (Int, Int) {
    let mut m: Map[String, Int] = map_new()
    m["n"] = xs.len()
    let mut copy = [1, 2]
    copy[0] = s.len()
    let (a, b): (Int, Int) = (copy[0], m["n"])
    return (a, b)
}
"#;

    let f1 = format_source(raw).expect("first format must succeed");
    let f2 = format_source(&f1).expect("second format must succeed");
    assert_eq!(f1, f2, "formatter must be idempotent");

    assert!(
        f1.contains("s: borrow String"),
        "borrow parameter must normalize to `s: borrow String`:\n{}",
        f1
    );
    assert!(
        !f1.contains("borrow s:"),
        "old `borrow s:` position must be normalized:\n{}",
        f1
    );
    assert!(
        f1.contains("xs.length") && f1.contains("s.length"),
        ".len() must normalize canonically to .length:\n{}",
        f1
    );
    assert!(
        !f1.contains(".len()"),
        ".len() should not remain after canonical fmt:\n{}",
        f1
    );
    assert!(
        f1.contains("m[\"n\"] = xs.length") && f1.contains("copy[0] = s.length"),
        "index assignment must format canonically:\n{}",
        f1
    );
    assert!(
        f1.contains("let (a, b): (Int, Int) = (copy[0], m[\"n\"])"),
        "tuple destructuring and tuple type must format canonically:\n{}",
        f1
    );
}
