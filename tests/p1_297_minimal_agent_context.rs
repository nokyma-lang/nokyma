//! Offline regression suite for #297: bounded minimal agent context for
//! first-attempt symbol lookup and failure repair across CLI and MCP (EN & ES).
//! Zero paid API calls.

mod common;

use common::make_temp_dir;
use nokymac::mcp::handle_mcp_request_line;
use std::fs;
use std::process::Command;

fn call_mcp_tool(id: u64, name: &str, args_json: &str) -> String {
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":"{}","arguments":{}}}}}"#,
        id, name, args_json
    );
    handle_mcp_request_line(&req).expect("MCP response")
}

#[test]
fn inspect_symbol_compact_en_and_es_enforces_schema_order_and_byte_budget() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_297_CANARY_HOST_DIR_7711");
    let file = dir.join("pets.nk");
    fs::write(
        &file,
        r#"
import "std/option.nk"

type PositiveAge = Int where value > 0

fn register_pet(age: PositiveAge, name: String) -> Int
    requires age > 0
    ensures result >= age
{
    let secret_body_marker = "SECRET_BODY_SHOULD_NOT_APPEAR"
    return age + name.length
}

fn main() -> Int {
    return register_pet(3, "Milo")
}
"#,
    )
    .unwrap();

    // 1. Default compact EN view: includes signature, imports, capabilities, contracts, example.
    let out_en = Command::new(bin)
        .args([
            "--lang",
            "en",
            "inspect",
            "--symbol",
            "register_pet",
            "--compact",
            file.to_str().unwrap(),
        ])
        .output()
        .expect("inspect compact en");
    assert!(
        out_en.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out_en.stderr)
    );
    let json_en = String::from_utf8_lossy(&out_en.stdout).trim().to_string();
    assert!(
        json_en.contains("\"schema\":\"nokyma.context.symbol.v1\""),
        "{json_en}"
    );
    assert!(json_en.contains("\"lang\":\"en\""), "{json_en}");
    assert!(json_en.contains("\"file\":\"pets.nk\""), "{json_en}");
    assert!(json_en.contains("\"found\":true"), "{json_en}");
    assert!(
        json_en.contains("fn register_pet(age: PositiveAge, name: String) -> Int"),
        "{json_en}"
    );
    assert!(
        json_en.contains("\"imports\":[\"std/option.nk\"]"),
        "{json_en}"
    );
    assert!(json_en.contains("\"requires\":[\"age > 0\"]"), "{json_en}");
    assert!(
        json_en.contains("\"ensures\":[\"result >= age\"]"),
        "{json_en}"
    );
    assert!(
        json_en.contains("\"refinements\":[\"type PositiveAge = Int where value > 0\"]"),
        "{json_en}"
    );
    assert!(
        json_en.contains("\"example\":\"let res = register_pet(1, \\\"sample\\\")\""),
        "{json_en}"
    );
    assert!(json_en.contains("\"omitted\":[]"), "{json_en}");
    assert!(json_en.contains("\"fetch_more\":null"), "{json_en}");
    assert!(json_en.len() <= 2048, "len={}", json_en.len());
    // Must not leak host path or function body.
    assert!(!json_en.contains("CANARY_HOST_DIR_7711"), "{json_en}");
    assert!(
        !json_en.contains("SECRET_BODY_SHOULD_NOT_APPEAR"),
        "{json_en}"
    );

    // Deterministic key order check.
    let k_schema = json_en.find("\"schema\"").unwrap();
    let k_sig = json_en.find("\"signature\"").unwrap();
    let k_imp = json_en.find("\"imports\"").unwrap();
    let k_cap = json_en.find("\"capabilities\"").unwrap();
    let k_con = json_en.find("\"contracts\"").unwrap();
    let k_ex = json_en.find("\"example\"").unwrap();
    let k_om = json_en.find("\"omitted\"").unwrap();
    assert!(
        k_schema < k_sig
            && k_sig < k_imp
            && k_imp < k_cap
            && k_cap < k_con
            && k_con < k_ex
            && k_ex < k_om
    );

    // 2. Tight byte budget in ES: sheds fields deterministically and sets omitted + fetch_more.
    let out_es = Command::new(bin)
        .args([
            "--lang",
            "es",
            "inspect",
            "--symbol",
            "register_pet",
            "--compact",
            "--max-bytes",
            "420",
            file.to_str().unwrap(),
        ])
        .output()
        .expect("inspect compact es");
    assert!(out_es.status.success());
    let json_es = String::from_utf8_lossy(&out_es.stdout).trim().to_string();
    assert!(
        json_es.len() <= 420,
        "expected <= 420B, got {}B: {json_es}",
        json_es.len()
    );
    assert!(json_es.contains("\"lang\":\"es\""), "{json_es}");
    assert!(json_es.contains("\"omitted\":["), "{json_es}");
    assert!(json_es.contains("\"example\""), "{json_es}");
    assert!(
        json_es.contains(
            "\"fetch_more\":\"nokymac inspect --symbol register_pet --with-docs pets.nk\""
        ),
        "{json_es}"
    );

    // 3. Preserves legacy full inspect --symbol output when --compact is omitted.
    let out_full = Command::new(bin)
        .args([
            "inspect",
            "--symbol",
            "register_pet",
            file.to_str().unwrap(),
        ])
        .output()
        .expect("inspect full");
    assert!(out_full.status.success());
    let json_full = String::from_utf8_lossy(&out_full.stdout);
    assert!(
        json_full.contains("\"mode\":\"symbol\"") && json_full.contains("\"matches\""),
        "{json_full}"
    );
}

#[test]
fn check_json_compact_en_and_es_includes_expected_actual_repair_plan_and_respects_budget() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_297_CANARY_CHECK_DIR_8822");

    // Case A: Type mismatch (NK1001) in EN and ES.
    let mismatch = dir.join("mismatch.nk");
    fs::write(
        &mismatch,
        "fn main() -> Int {\n    let x: Int = \"bad\"\n    return x\n}\n",
    )
    .unwrap();

    let full_out = Command::new(bin)
        .args([
            "--lang",
            "en",
            "check",
            "--json",
            mismatch.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!full_out.status.success());
    let full_json = String::from_utf8_lossy(&full_out.stdout).trim().to_string();

    let compact_en_out = Command::new(bin)
        .args([
            "--lang",
            "en",
            "check",
            "--json",
            "--compact",
            mismatch.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!compact_en_out.status.success());
    let compact_en = String::from_utf8_lossy(&compact_en_out.stdout)
        .trim()
        .to_string();
    assert!(
        compact_en.contains("\"schema\":\"nokyma.context.retry.v1\""),
        "{compact_en}"
    );
    assert!(compact_en.contains("\"code\":\"NK1001\""), "{compact_en}");
    assert!(compact_en.contains("\"lang\":\"en\""), "{compact_en}");
    assert!(compact_en.contains("\"expected\":\"Int\""), "{compact_en}");
    assert!(compact_en.contains("\"actual\":\"String\""), "{compact_en}");
    assert!(
        !compact_en.contains("message_en"),
        "no bilingual duplication: {compact_en}"
    );
    assert!(
        !compact_en.contains("CANARY_CHECK_DIR_8822"),
        "host path leaked: {compact_en}"
    );
    assert!(
        compact_en.len() < full_json.len(),
        "compact ({}) should be smaller than full ({})",
        compact_en.len(),
        full_json.len()
    );

    let compact_es_out = Command::new(bin)
        .args([
            "--lang",
            "es",
            "check",
            "--json",
            "--compact",
            "--max-bytes",
            "320",
            mismatch.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!compact_es_out.status.success());
    let compact_es = String::from_utf8_lossy(&compact_es_out.stdout)
        .trim()
        .to_string();
    assert!(
        compact_es.len() <= 320,
        "expected <= 320B, got {}B: {compact_es}",
        compact_es.len()
    );
    assert!(compact_es.contains("\"lang\":\"es\""), "{compact_es}");
    assert!(compact_es.contains("\"code\":\"NK1001\""), "{compact_es}");

    // Case B: Auto-fixable NK1205 includes validated #290 repair_plan.
    let fixable = dir.join("fixable.nk");
    fs::write(
        &fixable,
        "fn main() -> Int {\n    let counter = 1\n    counter = 2\n    return counter\n}\n",
    )
    .unwrap();
    let fix_out = Command::new(bin)
        .args([
            "--lang",
            "en",
            "check",
            "--json",
            "--compact",
            fixable.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!fix_out.status.success());
    let fix_json = String::from_utf8_lossy(&fix_out.stdout).trim().to_string();
    assert!(fix_json.contains("\"code\":\"NK1205\""), "{fix_json}");
    assert!(
        fix_json.contains("\"repair_plan\":{\"source_sha256\":"),
        "{fix_json}"
    );
    assert!(fix_json.contains("\"replacement\":\"mut \""), "{fix_json}");
    assert!(fix_json.contains("let mut"), "{fix_json}");
}

#[test]
fn mcp_compact_inspect_and_check_match_bounded_schemas() {
    let inspect_resp = call_mcp_tool(
        1,
        "nokyma_inspect",
        r#"{"source":"fn add(a: Int, b: Int) -> Int ensures result == a + b { return a + b }\nfn main() -> Int { return add(1, 2) }","symbol":"add","compact":true,"lang":"es","max_bytes":1024}"#,
    );
    assert!(
        inspect_resp.contains("nokyma.context.symbol.v1"),
        "{inspect_resp}"
    );
    assert!(
        inspect_resp.contains("fn add(a: Int, b: Int) -> Int"),
        "{inspect_resp}"
    );
    assert!(inspect_resp.contains("result == a + b"), "{inspect_resp}");

    let check_resp = call_mcp_tool(
        2,
        "nokyma_check",
        r#"{"source":"fn main() -> Int {\n    let n = 1\n    n = 2\n    return n\n}\n","compact":true,"lang":"en","max_bytes":1024}"#,
    );
    assert!(
        check_resp.contains("nokyma.context.retry.v1"),
        "{check_resp}"
    );
    assert!(check_resp.contains("NK1205"), "{check_resp}");
    assert!(check_resp.contains("repair_plan"), "{check_resp}");
    assert!(check_resp.contains("let mut"), "{check_resp}");
}

#[test]
fn minimum_budget_bounds_escaped_symbol_and_retry_payloads() {
    let dir = make_temp_dir("compact_min");
    let long = format!("{}.nk", "é".repeat(115));
    let symbol = "雪\"".repeat(300);
    for (file, src, args) in [
        (
            "ok.nk",
            "fn main() -> Int { return 42 }",
            vec!["inspect", "--symbol", "main"],
        ),
        (
            "ok.nk",
            "fn main() -> Int { return 42 }",
            vec!["inspect", "--symbol", &symbol],
        ),
        (
            "bad.nk",
            "fn main() -> Int { return \"bad\" }",
            vec!["check", "--json"],
        ),
        (
            &long[..],
            "fn main() -> Int { return 42 }",
            vec!["check", "--json"],
        ),
    ] {
        fs::write(dir.join(file), src).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
            .current_dir(&dir)
            .args(args)
            .args(["--compact", "--max-bytes", "256", file])
            .output()
            .unwrap();
        let json = String::from_utf8(out.stdout).unwrap();
        assert!(json.len() <= 256, "{json}");
        nokyma_json::parse_json_str(json.trim()).unwrap();
        assert!(json.contains("nokyma.context."), "{json}");
        if file == "bad.nk" {
            assert!(json.contains("\"code\":\"NK"), "{json}");
        }
    }
    let response = call_mcp_tool(
        70,
        "nokyma_check",
        r#"{"source":"fn main() -> Int { return false }","compact":true,"max_bytes":256}"#,
    );
    let nokyma_json::JsonVal::Obj(obj) = nokyma_json::parse_json_str(&response).unwrap() else {
        panic!()
    };
    use nokyma_json::JsonTree::{Arr, Obj, Str};
    let Obj(result) = &obj["result"] else {
        panic!("{response}")
    };
    let Arr(items) = &result["content"] else {
        panic!("{response}")
    };
    let Obj(item) = &items[0] else {
        panic!("{response}")
    };
    let Str(payload) = &item["text"] else {
        panic!("{response}")
    };
    assert!(
        payload.len() <= 256 && payload.contains("nokyma.context.retry.v1"),
        "{payload}"
    );
    nokyma_json::parse_json_str(payload).unwrap();
    let small = call_mcp_tool(
        71,
        "nokyma_check",
        r#"{"source":"","compact":true,"max_bytes":255}"#,
    );
    assert!(small.contains("-32602"), "{small}");
}
