//! Phase 47 (`v2.1-a`, `#223`, `#224`):
//! - `#223`: AI-ready prompts & Agent Skill synced to v2.0+ with drift guard.
//! - `#224`: Zero-turn LLM micro-ergonomics:
//!   - 1-arg `assert(cond)` and 2-arg `assert(cond, msg)`
//!   - Unqualified `Ok(v)`, `Err(e)`, `Some(v)`, `None`
//!   - `Map` UFCS (`m.set`, `m.get_or`, `m.has`, `m.remove`, `m.keys`, `m.len`)
//!   - `List` UFCS (`xs.map`, `xs.filter`, `xs.fold`)
//!   - `nokymac check --fix` autofix for `&&`, `||`, `!`

use std::process::Command;

#[test]
fn p47_224_ergonomics_assert_unqualified_variants_and_ufcs() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nokyma_p47_erg_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let nk_path = dir.join("ergonomics.nk");

    std::fs::write(
        &nk_path,
        r#"
import "std/collections.nk"

fn safe_div(a: Int, b: Int) -> Result[Int, String] {
    if b == 0 {
        return Err("div by zero")
    }
    return Ok(a / b)
}

fn find_positive(x: Int) -> Option[Int] {
    if x > 0 {
        return Some(x)
    }
    return None
}

fn compute() -> Result[Int, String] {
    let q = safe_div(84, 2)?
    assert(q == 42)
    assert(q == 42, "2-arg assert still works")
    return Ok(q)
}

fn main() -> Int {
    // 1. Unqualified Ok/Err/Some/None + ?
    let r = compute()
    let val = match r {
        Ok(v) => v,
        Err(_) => -1,
    }
    assert(val == 42)

    let opt_some = find_positive(7)
    let s_val = match opt_some {
        Some(v) => v,
        None => 0,
    }
    assert(s_val == 7)

    let opt_none = find_positive(-3)
    let n_val = match opt_none {
        Some(v) => v,
        None => 99,
    }
    assert(n_val == 99)

    // 2. Map UFCS (set, get_or, has, remove, keys, len)
    let mut m: Map[String, Int] = map_new()
    m = m.set("a", 10)
    m = m.set("b", 20)
    assert(m.has("a"))
    assert(m.get_or("a", 0) == 10)
    assert(m.get_or("missing", 5) == 5)
    assert(m.len() == 2)
    assert(m.keys().length == 2)
    m = m.remove("a")
    assert(not m.has("a"))
    assert(m.len() == 1)

    // 3. List UFCS (map, filter, fold)
    let xs = [1, 2, 3, 4]
    let doubled = xs.map((n: Int) => n * 2)
    let big = doubled.filter((n: Int) => n >= 4)
    let total = big.fold(0, (acc: Int, n: Int) => acc + n)
    assert(total == 18)

    return val + total
}
"#,
    )
    .unwrap();

    let chk = Command::new(bin)
        .args(["check", nk_path.to_str().unwrap()])
        .output()
        .expect("nokymac check failed");
    assert!(
        chk.status.success(),
        "check failed:\nSTDOUT: {}\nSTDERR: {}",
        String::from_utf8_lossy(&chk.stdout),
        String::from_utf8_lossy(&chk.stderr)
    );

    let run = Command::new(bin)
        .args(["run", nk_path.to_str().unwrap()])
        .output()
        .expect("nokymac run failed");
    assert!(
        run.status.success(),
        "run failed:\nSTDOUT: {}\nSTDERR: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert!(out.contains("Int(60)"), "expected Int(60), got: {}", out);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p47_224_autofix_boolean_operators_and_or_not() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = std::env::temp_dir().join(format!("nokyma_p47_fix_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let nk_path = dir.join("bools.nk");

    std::fs::write(
        &nk_path,
        "fn main() -> Bool {\n    let a = true\n    let b = false\n    return (a && !b) || false\n}\n",
    )
    .unwrap();

    // Run `nokymac check --fix` iteratively (up to 4 passes for 3 operators)
    for _ in 0..4 {
        let out = Command::new(bin)
            .args(["check", "--fix", nk_path.to_str().unwrap()])
            .output()
            .expect("nokymac check --fix failed");
        if out.status.success() {
            break;
        }
    }

    let fixed = std::fs::read_to_string(&nk_path).unwrap();
    assert!(
        fixed.contains("and") && fixed.contains("or") && fixed.contains("not"),
        "expected fixed boolean operators, got:\n{}",
        fixed
    );
    assert!(
        !fixed.contains("&&") && !fixed.contains("||") && !fixed.contains('!'),
        "legacy operators should be gone:\n{}",
        fixed
    );

    let chk = Command::new(bin)
        .args(["check", nk_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        chk.status.success(),
        "fixed file should pass check: {}",
        String::from_utf8_lossy(&chk.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
