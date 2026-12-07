//! Fase 9.1 — Full-Stack Native AOT Runtime (`libnokyma_rt_cabi.a` + Native C11 Map).
//! Compila mediante `nokymac build --native` un programa `.nk` que combina `Map`, `json_parse` + `?`,
//! `jdoc_str`/`jdoc_int`, `Money` exacto ISO 4217 y `i18n_format_iso8601`, y verifica su ejecución ELF.

mod common;

use common::make_temp_dir;
use std::fs;
use std::process::{Command, Stdio};

#[test]
fn test_fullstack_aot_native_map_json_money_and_i18n() {
    let dir = make_temp_dir("p9_01_fullstack_aot");
    let src_path = dir.join("order_service.nk");
    let bin_path = dir.join("order_service_bin");

    let src = r#"
type OrderResult = Ok(String) | Err(String)

fn extract_fields(raw: String) -> JsonParseResult {
    let doc = json_parse(raw)?
    return JsonParseResult::JsonOk(doc)
}

fn parse_order(raw: String) -> OrderResult {
    let doc = match extract_fields(raw) {
        JsonParseResult::JsonOk(d) => d,
        JsonParseResult::JsonInvalid(msg) => { return OrderResult::Err(msg) }
    }
    let item = jdoc_str(doc, "item")
    let cents = jdoc_int(doc, "cents")
    let cur = jdoc_str(doc, "currency")

    let rates = map_new()
        |> map_set("EUR", "1.00")
        |> map_set("USD", "1.08")
        |> map_set("JPY", "162.5")
    assert(rates.length == 3, "map length in AOT")
    assert(rates["USD"] == "1.08", "map indexing in AOT")
    assert(map_has(rates, "EUR"), "map_has in AOT")

    let m = money_from_minor(cents, cur)
    let formatted = money_format("en-US", m, "symbol")
    let clk = clock_fixed(1770000000000)
    let ts = i18n_format_iso8601(clock_now_ms(clk), "UTC")
    return OrderResult::Ok(item + "|" + formatted + "|" + map_get(rates, cur, "1.0") + "|" + ts)
}

fn main() -> Int {
    let payload = "{\"item\":\"Kibble\",\"cents\":2499,\"currency\":\"EUR\"}"
    let line = match parse_order(payload) {
        OrderResult::Ok(s) => s,
        OrderResult::Err(e) => "ERR:" + e
    }
    print(line)
    return 0
}
"#;
    fs::write(&src_path, src).unwrap();

    let exe = env!("CARGO_BIN_EXE_nokymac");
    let build = Command::new(exe)
        .args([
            "build",
            "--native",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("Failed to invoke nokymac build --native");

    assert!(
        build.status.success(),
        "Full-stack AOT build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(bin_path.exists());

    let run = Command::new(&bin_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("Failed to execute compiled native AOT binary");

    let _ = fs::remove_dir_all(&dir);

    assert!(
        run.status.success(),
        "Native AOT binary exited with {:?}: stderr={}",
        run.status,
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("Kibble|€24.99|1.00|2026-"),
        "Unexpected native AOT stdout: {}",
        stdout
    );
}
