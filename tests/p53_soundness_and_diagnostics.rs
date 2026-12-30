//! Phase 53 (`v2.5-a`, `#235`, `#236`):
//! - `#235`: Full expression string interpolation (`"{i + 1}"`, `"{xs[0]}"`, `"{to_string(i)}"`)
//!   preserving JSON literals & `{{escaped}}`, plus `if`/`match` branch type inference in IR
//!   lowering and compile-time rejection of method calls on `Unknown` receivers (no `NK2900`).
//! - `#236`: 100% `NK` diagnostic codes (`NK1203` must_use, `NK1003` unknown method, `NK1008`
//!   invalid index), `SuggestedFix` for `List<T>`/`Map<K,V>` and `.append(`, and CI soundness
//!   property test (`check` OK => zero `NK2900` runtime dispatch errors).

use std::process::Command;

fn nokymac() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p53_235_expression_interpolation_and_json_preservation() {
    let dir = std::env::temp_dir().join(format!("nokyma_p53_interp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let ok_path = dir.join("interp_ok.nk");
    std::fs::write(
        &ok_path,
        r#"
struct Point {
    x: Int,
    y: Int,
}

fn main() -> Int {
    let i = 4
    let xs = [10, 20, 30]
    let p = Point { x: 3, y: 7 }

    let a = "line {i + 1}"
    assert(a == "line 5")

    let b = "first={xs[0]}"
    assert(b == "first=10")

    let c = "num={to_string(i)}"
    assert(c == "num=4")

    let d = "sum={p.x + p.y}"
    assert(d == "sum=10")

    let esc = "{{literal}}"
    assert(esc.len() == 9 and str_contains(esc, "literal"))

    let json = "{\"a\": 1, \"b\": \"ok\"}"
    assert(str_contains(json, "\"a\": 1"))

    return 0
}
"#,
    )
    .unwrap();

    let out = Command::new(nokymac())
        .args(["run", ok_path.to_str().unwrap()])
        .output()
        .expect("run interp_ok.nk");
    assert!(
        out.status.success(),
        "interp_ok.nk failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    // Malformed interpolation expression must be rejected at parse/check time
    let bad_path = dir.join("interp_bad.nk");
    std::fs::write(
        &bad_path,
        r#"
fn main() -> Int {
    let i = 1
    let s = "broken {i + }"
    assert(s.len() > 0)
    return 0
}
"#,
    )
    .unwrap();

    let bad_out = Command::new(nokymac())
        .args(["check", bad_path.to_str().unwrap()])
        .output()
        .expect("check interp_bad.nk");
    assert!(
        !bad_out.status.success(),
        "Malformed interpolation '{{i + }}' should fail check"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p53_235_if_and_match_branch_type_inference_no_unknown_dispatch() {
    let dir = std::env::temp_dir().join(format!("nokyma_p53_ifmatch_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let path = dir.join("branch_types.nk");
    std::fs::write(
        &path,
        r#"
fn pick_if(e: Int) -> Int {
    let k = if e < 0 { "" } else { str_trim("  abc  ") }
    return k.len()
}

fn pick_match(tag: Int) -> Int {
    let s = match tag {
        0 => "",
        _ => str_trim("  hello  "),
    }
    return s.len()
}

fn main() -> Int {
    assert(pick_if(-1) == 0)
    assert(pick_if(1) == 3)
    assert(pick_match(0) == 0)
    assert(pick_match(2) == 5)
    return 0
}
"#,
    )
    .unwrap();

    let out = Command::new(nokymac())
        .args(["run", path.to_str().unwrap()])
        .output()
        .expect("run branch_types.nk");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "branch_types.nk failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        stderr
    );
    assert!(
        !stderr.contains("NK2900") && !stderr.contains("Unknown__"),
        "Unexpected Unknown__ dispatch error: {}",
        stderr
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p53_236_complete_nk_codes_and_autofix_suggestions() {
    let dir = std::env::temp_dir().join(format!("nokyma_p53_diag_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1. must_use -> NK1203 + help
    let must_use = dir.join("must_use.nk");
    std::fs::write(
        &must_use,
        r#"
fn main() -> Int {
    str_trim("  hi  ")
    return 0
}
"#,
    )
    .unwrap();
    let out1 = Command::new(nokymac())
        .args(["check", "--json", must_use.to_str().unwrap()])
        .output()
        .expect("check must_use.nk");
    assert!(!out1.status.success());
    let json1 = format!(
        "{}{}",
        String::from_utf8_lossy(&out1.stdout),
        String::from_utf8_lossy(&out1.stderr)
    );
    assert!(
        json1.contains("\"code\":\"NK1203\"") || json1.contains("\"code\": \"NK1203\""),
        "Expected NK1203 for must_use, got: {}",
        json1
    );
    assert!(
        !json1.contains("\"code\":null") && !json1.contains("\"code\": null"),
        "Code must never be null: {}",
        json1
    );

    // 2. xs.append(1) -> NK1003 + SuggestedFix to .push(
    let append_nk = dir.join("append.nk");
    std::fs::write(
        &append_nk,
        r#"
fn main() -> Int {
    let mut xs = [1, 2]
    xs.append(3)
    return xs.len()
}
"#,
    )
    .unwrap();
    let out2 = Command::new(nokymac())
        .args(["check", "--json", append_nk.to_str().unwrap()])
        .output()
        .expect("check append.nk");
    assert!(!out2.status.success());
    let json2 = format!(
        "{}{}",
        String::from_utf8_lossy(&out2.stdout),
        String::from_utf8_lossy(&out2.stderr)
    );
    assert!(
        json2.contains("\"code\":\"NK1003\"") || json2.contains("\"code\": \"NK1003\""),
        "Expected NK1003 for .append(), got: {}",
        json2
    );
    assert!(
        json2.contains(".push("),
        "Expected .push( suggestion for .append(), got: {}",
        json2
    );

    // 3. List<Int> -> SuggestedFix to [Int]
    let angle_nk = dir.join("angle_generics.nk");
    std::fs::write(
        &angle_nk,
        r#"
fn count(xs: List<Int>) -> Int {
    return xs.len()
}
"#,
    )
    .unwrap();
    let out3 = Command::new(nokymac())
        .args(["check", "--json", angle_nk.to_str().unwrap()])
        .output()
        .expect("check angle_generics.nk");
    assert!(!out3.status.success());
    let json3 = format!(
        "{}{}",
        String::from_utf8_lossy(&out3.stdout),
        String::from_utf8_lossy(&out3.stderr)
    );
    assert!(
        json3.contains("[Int]"),
        "Expected [Int] suggestion for List<Int>, got: {}",
        json3
    );

    // 4. s[0] on String -> NK1008
    let str_idx = dir.join("str_idx.nk");
    std::fs::write(
        &str_idx,
        r#"
fn main() -> Int {
    let s = "hello"
    let c = s[0]
    assert(str_len(c) > 0)
    return 0
}
"#,
    )
    .unwrap();
    let out4 = Command::new(nokymac())
        .args(["check", "--json", str_idx.to_str().unwrap()])
        .output()
        .expect("check str_idx.nk");
    assert!(!out4.status.success());
    let json4 = format!(
        "{}{}",
        String::from_utf8_lossy(&out4.stdout),
        String::from_utf8_lossy(&out4.stderr)
    );
    assert!(
        json4.contains("\"code\":\"NK1008\"") || json4.contains("\"code\": \"NK1008\""),
        "Expected NK1008 for String indexing, got: {}",
        json4
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p53_236_soundness_property_checked_programs_never_hit_nk2900() {
    let dir = std::env::temp_dir().join(format!("nokyma_p53_sound_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let cases: &[(&str, &str)] = &[
        (
            "if_expr_string_len.nk",
            r#"
fn main() -> Int {
    let s = if true { str_trim("  ok  ") } else { "" }
    assert(s.len() == 2)
    return 0
}
"#,
        ),
        (
            "match_expr_list_len.nk",
            r#"
fn main() -> Int {
    let xs = match 1 {
        1 => [10, 20, 30],
        _ => [0],
    }
    assert(xs.len() == 3)
    return 0
}
"#,
        ),
        (
            "interp_expr_compound.nk",
            r#"
fn main() -> Int {
    let nums = [2, 5, 8]
    let msg = "total={nums[0] + nums[2]}"
    assert(msg == "total=10")
    return 0
}
"#,
        ),
    ];

    for (name, src) in cases {
        let p = dir.join(name);
        std::fs::write(&p, src).unwrap();
        let chk = Command::new(nokymac())
            .args(["check", p.to_str().unwrap()])
            .output()
            .expect("check soundness case");
        assert!(
            chk.status.success(),
            "Soundness case {} failed check: {}",
            name,
            String::from_utf8_lossy(&chk.stderr)
        );
        let run = Command::new(nokymac())
            .args(["run", p.to_str().unwrap()])
            .output()
            .expect("run soundness case");
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(
            run.status.success() && !stderr.contains("NK2900"),
            "Checked program {} hit runtime error:\nstdout: {}\nstderr: {}",
            name,
            String::from_utf8_lossy(&run.stdout),
            stderr
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
