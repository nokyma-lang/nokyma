//! Phase 38 (v1.5-b) Tests:
//! - #194: Zero silent traps (`must_use` on pure calls like `map_set`, forbid silent `${...}`,
//!   typed string interpolation `"{expr}"`, zero Rust `Debug` leaks, zero Spanish leaks under `--lang en`,
//!   and machine-applicable fix-its for foreign-language LLM habits).
//! - #195: `nokymac grammar --gbnf` export & consistency with `docs/ai_ready/nokyma.gbnf`.

use std::fs;
use std::process::Command;

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn p38_typed_string_interpolation_and_json_preservation() {
    let dir = std::env::temp_dir().join(format!("nokyma_p38_interp_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let file = dir.join("interp.nk");
    let src = r#"
struct Pet {
    name: String,
    age: Int
}

fn main() -> Int {
    let p = Pet { name: "Luna", age: 3 }
    let greeting = "Hello {p.name}, age {p.age}!"
    assert(greeting == "Hello Luna, age 3!", "typed field interpolation works")
    let raw_json = "{\"pet\":\"Luna\",\"age\":3}"
    assert(json_valid(raw_json), "JSON string literals remain untouched")
    let escaped = "braces: {{ok}}"
    assert(escaped == "braces: " + "{" + "ok}", "double braces escape cleanly")
    print(greeting)
    return 0
}
"#;
    fs::write(&file, src).unwrap();

    let out = Command::new(nokymac_bin())
        .args(["run", file.to_str().unwrap()])
        .output()
        .expect("run interp.nk");
    assert!(
        out.status.success(),
        "interp.nk failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("Hello Luna, age 3!"),
        "expected interpolated output"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p38_zero_silent_traps_and_foreign_habit_diagnostics() {
    let dir = std::env::temp_dir().join(format!("nokyma_p38_habits_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // Cases that MUST fail with clean English diagnostics (0 Rust Debug leaks, 0 Spanish leaks)
    let cases: &[(&str, &str, Option<&str>)] = &[
        (
            "discarded_map_set",
            "fn main() -> Int {\n    let m = map_new()\n    map_set(m, \"a\", 1)\n    return 0\n}\n",
            Some("Assign immutable result"),
        ),
        (
            "silent_dollar_brace",
            "fn main() -> Int {\n    let n = \"Luna\"\n    let s = \"hola ${n}\"\n    return 0\n}\n",
            Some("typed string interpolation"),
        ),
        (
            "js_and_operator",
            "fn main() -> Int {\n    let ok = true && false\n    return 0\n}\n",
            Some("`and`"),
        ),
        (
            "js_or_operator",
            "fn main() -> Int {\n    let ok = true || false\n    return 0\n}\n",
            Some("`or`"),
        ),
        (
            "trailing_semicolon",
            "fn main() -> Int {\n    let x = 1;\n    return x\n}\n",
            Some("semicolon"),
        ),
        (
            "python_hash_comment",
            "# comment\nfn main() -> Int {\n    return 0\n}\n",
            Some("//"),
        ),
        (
            "missing_method_clean_type",
            "fn main() -> Int {\n    let xs = [1, 2]\n    let _ = xs.append(3)\n    return 0\n}\n",
            None,
        ),
    ];

    for (name, src, expected_fix_substr) in cases {
        let f = dir.join(format!("{}.nk", name));
        fs::write(&f, src).unwrap();
        let out = Command::new(nokymac_bin())
            .args(["--lang", "en", "check", "--json", f.to_str().unwrap()])
            .output()
            .expect("run nokymac check --json");
        assert!(
            !out.status.success(),
            "case '{}' MUST NOT compile silently!\nstdout: {}",
            name,
            String::from_utf8_lossy(&out.stdout)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        // Zero Rust Debug leaks
        assert!(
            !stdout.contains("Simple {")
                && !stdout.contains("Some(")
                && !stdout.contains("Token::"),
            "case '{}' leaked Rust Debug in diagnostic:\n{}",
            name,
            stdout
        );
        // Zero Spanish leaks under --lang en
        assert!(
            !stdout.contains("El tipo ")
                && !stdout.contains("Se esperaba ")
                && !stdout.contains("Token inesperado"),
            "case '{}' leaked Spanish under --lang en:\n{}",
            name,
            stdout
        );
        if let Some(substr) = expected_fix_substr {
            assert!(
                stdout.contains(substr),
                "case '{}' expected fix-it containing '{}' in:\n{}",
                name,
                substr,
                stdout
            );
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p38_grammar_gbnf_export_matches_docs_file() {
    let out = Command::new(nokymac_bin())
        .args(["grammar", "--gbnf"])
        .output()
        .expect("run nokymac grammar --gbnf");
    assert!(out.status.success(), "grammar --gbnf failed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("root        ::="), "missing GBNF root rule");
    assert!(
        stdout.contains("for-stmt    ::="),
        "missing GBNF for-stmt rule"
    );
    let disk = fs::read_to_string("docs/ai_ready/nokyma.gbnf").expect("read nokyma.gbnf");
    assert_eq!(
        stdout, disk,
        "CLI grammar --gbnf must match docs/ai_ready/nokyma.gbnf"
    );
}
