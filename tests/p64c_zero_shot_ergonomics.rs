mod common;

use std::fs;
use std::process::Command;

#[test]
fn p64c_struct_update_basic_chained_indexed_and_single_eval_parity() {
    let src = r#"
struct Interval {
    start: Int,
    end: Int,
    label: String,
}

fn make_interval(tag: String) -> Interval {
    return Interval { start: 1, end: 5, label: tag }
}

fn main() -> String {
    let iv = Interval { start: 1, end: 5, label: "a" }
    let iv2 = iv with { end: 10 }
    let iv3 = iv2 with { start: 2, label: "b" }
    let chained = Interval { start: 0, end: 1, label: "c" } with { start: 3 } with { end: 9 }

    let mut xs: List[Interval] = [iv, iv2]
    xs[0] = xs[0] with { end: 42 }

    let from_call = make_interval("call") with { end: 77 }

    return to_string(iv.end)
        + "|" + to_string(iv2.start) + ":" + to_string(iv2.end) + ":" + iv2.label
        + "|" + to_string(iv3.start) + ":" + to_string(iv3.end) + ":" + iv3.label
        + "|" + to_string(chained.start) + ":" + to_string(chained.end) + ":" + chained.label
        + "|" + to_string(xs[0].end)
        + "|" + to_string(from_call.start) + ":" + to_string(from_call.end) + ":" + from_call.label
}
"#;
    common::assert_parity_str(src, "5|1:10:a|2:10:b|3:9:c|42|1:77:call");
}

#[test]
fn p64c_struct_update_native_aot_wasm_and_fmt() {
    let dir = std::env::temp_dir().join(format!("nokyma_p64c_backends_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    let src_path = dir.join("update.nk");
    let bin_path = dir.join("update_bin");
    let wasm_path = dir.join("update.wasm");

    let src = r#"struct Point {
    x: Int,
    y: Int
}

fn main() -> Int {
    let p = Point { x: 10, y: 20 }
    let q = p with { x: 30 }
    return p.x + q.x + q.y
}
"#;
    fs::write(&src_path, src).expect("write update.nk");

    // 1. Canonical formatter round-trip
    let fmt_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["fmt", "--check", src_path.to_str().unwrap()])
        .output()
        .expect("run nokymac fmt --check");
    assert!(
        fmt_out.status.success(),
        "fmt --check failed: {}",
        String::from_utf8_lossy(&fmt_out.stderr)
    );

    // 2. Native C11 AOT build & run
    let aot = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "build",
            "--native",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("run nokymac build --native");
    assert!(
        aot.status.success(),
        "AOT build failed: {}",
        String::from_utf8_lossy(&aot.stderr)
    );
    let run_aot = Command::new(&bin_path).output().expect("run native bin");
    assert!(run_aot.status.success());
    assert_eq!(String::from_utf8_lossy(&run_aot.stdout).trim(), "60");

    // 3. WASM build
    let wasm = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "build",
            "--target",
            "wasm",
            "-o",
            wasm_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("run nokymac build --target wasm");
    assert!(
        wasm.status.success(),
        "WASM build failed: {}",
        String::from_utf8_lossy(&wasm.stderr)
    );
    assert!(wasm_path.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p64c_struct_update_rejects_invalid_fields_and_non_structs() {
    common::assert_compile_err(
        r#"
struct User { name: String, age: Int }
fn main() -> Int {
    let u = User { name: "Ada", age: 30 }
    let u2 = u with { missing: 1 }
    return u2.age
}
"#,
        "no existe en el struct",
    );

    common::assert_compile_err(
        r#"
struct User { name: String, age: Int }
fn main() -> Int {
    let u = User { name: "Ada", age: 30 }
    let u2 = u with { age: "wrong" }
    return u2.age
}
"#,
        "Incompatibilidad de tipos",
    );

    common::assert_compile_err(
        r#"
fn main() -> Int {
    let x = 42
    let y = x with { a: 1 }
    return y
}
"#,
        "requires a declared struct type",
    );
}

#[test]
fn p64c_canonical_not_is_strict_without_fix_and_deterministic_with_fix() {
    let dir = std::env::temp_dir().join(format!("nokyma_p64c_fix_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");

    let helper_path = dir.join("models.nk");
    fs::write(
        &helper_path,
        r#"struct Item {
    name: String,
    count: Int
}

fn double_count(n: Int) -> Int {
    return n * 2
}
"#,
    )
    .expect("write models.nk");

    let main_path = dir.join("main.nk");
    let foreign_src = r#"import "models.nk"

fn bump(it: models::Item, flag: Bool) -> models::Item {
    let mut cur = it
    if !flag and cur.count != 0 {
        cur.count = models::double_count(math::abs(-cur.count))
    }
    return cur
}

fn main() -> String {
    let mut items: List[models::Item] = [models::Item { name: 'it\'s "ok"', count: 5 }]
    let updated = bump(items[0], false)
    items[0].count = updated.count
    let label = 'done'
    if ! false {
        return label + ":" + items[0].name + ":" + to_string(items[0].count)
    }
    return "unreachable"
}
"#;
    fs::write(&main_path, foreign_src).expect("write main.nk");

    // 1. Without --fix, `!` MUST fail strictly with NK0001 (Decision A)
    let strict_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["check", "--json", main_path.to_str().unwrap()])
        .output()
        .expect("run nokymac check --json");
    assert!(
        !strict_out.status.success(),
        "`!` must not compile without --fix"
    );
    let strict_stdout = String::from_utf8_lossy(&strict_out.stdout);
    assert!(
        strict_stdout.contains("NK0001"),
        "expected NK0001 for `!`, got: {}",
        strict_stdout
    );

    // 2. With --fix, ALL foreign habits (!, single quotes, module::Type, module::Struct,
    //    module::fn, math::abs, cur.count = ..., items[0].count = ...) are repaired in 0 LLM turns!
    let fix_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["check", "--fix", "--json", main_path.to_str().unwrap()])
        .output()
        .expect("run nokymac check --fix --json");
    assert!(
        fix_out.status.success(),
        "check --fix failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&fix_out.stdout),
        String::from_utf8_lossy(&fix_out.stderr)
    );

    let repaired = fs::read_to_string(&main_path).expect("read repaired");
    assert!(repaired.contains("not flag"), "repaired:\n{}", repaired);
    assert!(
        repaired.contains("cur.count != 0"),
        "must preserve !=:\n{}",
        repaired
    );
    assert!(
        repaired.contains("cur = cur with { count:"),
        "repaired:\n{}",
        repaired
    );
    assert!(
        repaired.contains("items[0] = items[0] with { count:"),
        "repaired:\n{}",
        repaired
    );
    assert!(repaired.contains("\"done\""), "repaired:\n{}", repaired);
    assert!(!repaired.contains("models::"), "repaired:\n{}", repaired);
    assert!(!repaired.contains("math::"), "repaired:\n{}", repaired);

    // 3. Repaired program executes and produces exact expected output!
    let run_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", main_path.to_str().unwrap()])
        .output()
        .expect("run repaired main.nk");
    assert!(
        run_out.status.success(),
        "run repaired failed: {}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    let run_stdout = String::from_utf8_lossy(&run_out.stdout);
    assert!(
        run_stdout.contains(r#"String("done:it's \"ok\":10")"#),
        "unexpected run output: {}",
        run_stdout
    );

    let _ = fs::remove_dir_all(&dir);
}
