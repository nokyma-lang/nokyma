mod common;

use common::make_temp_dir;
use std::fs;
use std::process::Command;

#[test]
fn test_backends_matrix_cli_json_and_markdown() {
    let bin = env!("CARGO_BIN_EXE_nokymac");

    let out_json = Command::new(bin)
        .args(["backends", "--json"])
        .output()
        .unwrap();
    assert!(out_json.status.success());
    let j = String::from_utf8_lossy(&out_json.stdout);
    for needle in [
        "\"bytecode_vm\"",
        "\"c_aot\"",
        "\"rust_emit\"",
        "\"wasm\"",
        "\"retired_backends\":[\"ir_vm\"]",
        "\"NK2601\"",
        "\"NK2602\"",
        "\"matrix_matmul\"",
        "\"money_from_minor\"",
    ] {
        assert!(
            j.contains(needle),
            "missing {} in backends JSON: {}",
            needle,
            j
        );
    }
    assert!(
        !j.contains("\"id\":\"ir_vm\""),
        "retired ir_vm should not be listed as an active backend: {}",
        j
    );

    let out_md = Command::new(bin)
        .args(["backends", "--markdown"])
        .output()
        .unwrap();
    assert!(out_md.status.success());
    let md = String::from_utf8_lossy(&out_md.stdout);
    assert!(md.contains("# Nokyma Backend Compatibility Matrix"));
    assert!(md.contains("`bytecode_vm`") && md.contains("`rust_emit`") && md.contains("`wasm`"));
}

#[test]
fn test_check_target_and_build_reject_unsupported_features_with_nk260x() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p27_01_compat");

    // 1. Closure accepted by AOT (Phase 36 #190) and VM, rejected by RustEmit with NK2601
    let closure_file = dir.join("closure.nk");
    fs::write(
        &closure_file,
        "fn apply(f: Fn(Int) -> Int, x: Int) -> Int { return f(x) }\nfn main() -> Int { let add = (n: Int) => n + 1\n return apply(add, 41) }\n",
    )
    .unwrap();
    let out_rust = Command::new(bin)
        .args([
            "check",
            "--target",
            "rust",
            "--json",
            closure_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !out_rust.status.success(),
        "target=rust should reject closures"
    );
    let s = String::from_utf8_lossy(&out_rust.stdout);
    assert!(
        s.contains("\"code\":\"NK2601\"") && s.contains("\"phase\":\"backend\""),
        "expected NK2601 for target=rust, got: {}",
        s
    );
    // Same closure accepted on both Bytecode VM and C11 AOT targets
    for target in ["vm", "aot"] {
        let ok = Command::new(bin)
            .args(["check", "--target", target, closure_file.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(
            ok.status.success(),
            "target={} should accept closures, stderr={}",
            target,
            String::from_utf8_lossy(&ok.stderr)
        );
    }

    // 2. Unsupported IO primitive (mongo_connect) rejected by AOT & RustEmit with NK2602
    let io_file = dir.join("mongo_app.nk");
    fs::write(
        &io_file,
        "fn main() -> Int {\n    let net = net_sandbox([\"127.0.0.1:27017\"])\n    let _ = mongo_connect(net, \"127.0.0.1:27017\", \"d\")\n    return 0\n}\n",
    )
    .unwrap();
    for target in ["aot", "rust"] {
        let out = Command::new(bin)
            .args([
                "check",
                "--target",
                target,
                "--json",
                io_file.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(!out.status.success());
        let s = String::from_utf8_lossy(&out.stdout);
        assert!(
            s.contains("\"code\":\"NK2602\""),
            "expected NK2602 for target={}, got: {}",
            target,
            s
        );
    }

    // 3. json_parse allowed on AOT, rejected explicitly on --emit-rust with NK2602 (never silently broken Rust!)
    let json_file = dir.join("json_app.nk");
    fs::write(
        &json_file,
        "fn main() -> Int {\n    return match json_parse(\"{\\\"n\\\":7}\") {\n        JsonParseResult::JsonOk(d) => jdoc_int(d, \"n\"),\n        JsonParseResult::JsonInvalid(_) => -1\n    }\n}\n",
    )
    .unwrap();
    let ok_aot = Command::new(bin)
        .args(["check", "--target", "aot", json_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(ok_aot.status.success(), "AOT supports json_parse");

    let fail_rust_build = Command::new(bin)
        .args([
            "build",
            "--emit-rust",
            "--json",
            json_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!fail_rust_build.status.success());
    let frs = String::from_utf8_lossy(&fail_rust_build.stdout);
    assert!(
        frs.contains("\"code\":\"NK2602\"") && frs.contains("json_parse"),
        "build --emit-rust --json must fail cleanly with NK2602: {}",
        frs
    );

    // 4. Explain works for NK2601 & NK2602 in all languages
    for code in ["NK2601", "NK2602"] {
        for lang in ["en", "es", "fr", "de", "pt", "it", "ja", "zh"] {
            let ex = Command::new(bin)
                .args(["--lang", lang, "explain", "--json", code])
                .output()
                .unwrap();
            assert!(ex.status.success(), "explain {} {} failed", lang, code);
        }
    }

    let _ = fs::remove_dir_all(&dir);
}
