use nokymac::i18n::{self, Lang};
use nokymac::mcp::handle_mcp_request_line;
use std::process::Command;

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn test_version_json_and_explain_all_8_languages() {
    let out = Command::new(nokymac_bin())
        .args(["version", "--json"])
        .output()
        .expect("run nokymac version --json");
    assert!(out.status.success());
    let s = String::from_utf8(out.stdout).unwrap();
    let parsed = nokyma_json::parse_json_str(s.trim()).expect("valid JSON");
    assert!(s.contains("\"version\""));
    for l in Lang::ALL {
        assert!(
            s.contains(&format!("\"{}\"", l.tag())),
            "missing lang {}",
            l.tag()
        );
        let exp = i18n::explain_json("NK1201", l).expect("explain NK1201");
        let v = nokyma_json::parse_json_str(&exp).expect("valid explain json");
        assert_eq!(v.kind_name(), "Object");
        assert!(exp.contains(&format!("\"lang\":\"{}\"", l.tag())));
        assert!(exp.contains("\"example_bad\""));
        assert!(exp.contains("\"example_good\""));
    }
    assert_eq!(parsed.kind_name(), "Object");

    // Verify all 8 catalogs have every canonical English code
    let en_codes = i18n::all_codes();
    assert!(en_codes.len() >= 30);
    for l in Lang::ALL {
        for c in &en_codes {
            assert!(
                i18n::entry(c, l).is_some(),
                "missing code {} in lang {}",
                c,
                l.tag()
            );
        }
    }
}

#[test]
fn test_run_json_captures_stdout_and_reports_elapsed_and_localized_errors() {
    let dir = std::env::temp_dir().join(format!("nokyma_p5_01_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);

    let ok_file = dir.join("hello.nk");
    std::fs::write(
        &ok_file,
        "fn main() -> Int {\n    print(\"line-1\")\n    print(\"line-2\")\n    return 21 * 2\n}\n",
    )
    .unwrap();

    let out = Command::new(nokymac_bin())
        .args(["run", "--json", ok_file.to_str().unwrap()])
        .output()
        .expect("run --json");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let parsed = nokyma_json::parse_json_str(stdout.trim()).expect("single pure JSON line");
    assert_eq!(parsed.kind_name(), "Object");
    assert!(stdout.contains("\"ok\":true"));
    assert!(stdout.contains("\"vm\":\"bytecode\""));
    assert!(stdout.contains("\"result\":\"42\""));
    assert!(stdout.contains("\"stdout\":[\"line-1\",\"line-2\"]"));
    assert!(stdout.contains("\"elapsed_us\":"));

    // Contract violation in Japanese (--lang ja) and English (default)
    let bad_contract = dir.join("bad_contract.nk");
    std::fs::write(
        &bad_contract,
        "type Pos = Int where value > 0\nfn check_p(x: Pos) -> Int { return x }\nfn main() -> Int { return check_p(-3) }\n",
    )
    .unwrap();

    let out_ja = Command::new(nokymac_bin())
        .args([
            "--lang",
            "ja",
            "run",
            "--json",
            bad_contract.to_str().unwrap(),
        ])
        .output()
        .expect("run --json --lang ja");
    assert!(!out_ja.status.success());
    let s_ja = String::from_utf8(out_ja.stdout).unwrap();
    assert!(s_ja.contains("\"code\":\"NK2101\""), "got: {}", s_ja);
    assert!(s_ja.contains("\"lang\":\"ja\""), "got: {}", s_ja);
    assert!(s_ja.contains("契約違反"), "got: {}", s_ja);

    // Type mismatch with pretty type names in French (--lang fr)
    let bad_type = dir.join("bad_type.nk");
    std::fs::write(
        &bad_type,
        "fn main() -> Int {\n    let x: Int = \"oops\"\n    return x\n}\n",
    )
    .unwrap();
    let out_fr = Command::new(nokymac_bin())
        .args([
            "check",
            "--json",
            "--lang",
            "fr",
            bad_type.to_str().unwrap(),
        ])
        .output()
        .expect("check --json --lang fr");
    assert!(!out_fr.status.success());
    let s_fr = String::from_utf8(out_fr.stdout).unwrap();
    assert!(s_fr.contains("\"code\":\"NK1001\""), "got: {}", s_fr);
    assert!(s_fr.contains("\"lang\":\"fr\""), "got: {}", s_fr);
    assert!(s_fr.contains("attendu Int, trouvé String"), "got: {}", s_fr);
    assert!(
        !s_fr.contains("Simple {"),
        "must pretty-print types, got: {}",
        s_fr
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_mcp_localized_check_and_explain() {
    let req_check = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nokyma_check","arguments":{"lang":"de","source":"fn main() -> Int { let x: Int = \"bad\"\n return x }"}}}"#;
    let resp = handle_mcp_request_line(req_check).expect("mcp response");
    assert!(resp.contains("NK1001"), "got: {}", resp);
    assert!(resp.contains("Typinkompatibilität"), "got: {}", resp);

    let req_explain = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"nokyma_explain","arguments":{"lang":"es","code":"NK1201"}}}"#;
    let resp_exp = handle_mcp_request_line(req_explain).expect("mcp explain");
    assert!(resp_exp.contains("use-after-move"), "got: {}", resp_exp);
    assert!(resp_exp.contains("consumida"), "got: {}", resp_exp);
}
