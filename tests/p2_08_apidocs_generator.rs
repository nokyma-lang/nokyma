mod common;

use common::make_temp_dir;
use nokymac::docgen::generate_api_docs;
use nokymac::stdlib::json::{JsonVal, parse_json_str};
use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn test_docgen_genera_portal_html_markdown_y_openapi_31_valido() {
    let out_dir = make_temp_dir("apidocs");
    let summary = generate_api_docs(Path::new("tests/fixtures"), &out_dir)
        .expect("nokymac doc debe triunfar");

    assert!(summary.modules_documented >= 15);
    assert_eq!(summary.endpoints_discovered, 8);
    assert!(summary.stdlib_primitives >= 100);

    // 1. Verificar OpenAPI 3.1.0 JSON válido y completo
    let openapi_raw =
        fs::read_to_string(out_dir.join("openapi.json")).expect("openapi.json generado");
    let parsed = parse_json_str(&openapi_raw).expect("openapi.json debe ser JSON RFC 8259 válido");
    if let JsonVal::Obj(root) = parsed {
        assert_eq!(root.get("openapi"), Some(&JsonVal::Str("3.1.0".into())));
        if let Some(JsonVal::Obj(paths)) = root.get("paths") {
            assert!(paths.contains_key("/health"));
            assert!(paths.contains_key("/pets"));
            assert!(paths.contains_key("/pets/{id}"));
            assert!(paths.contains_key("/outbox/flush"));
        } else {
            panic!("Falta objeto paths en openapi.json");
        }
    } else {
        panic!("Raíz de openapi.json debe ser objeto");
    }

    // 2. Verificar referencias Markdown y Portal HTML
    let stdlib_md =
        fs::read_to_string(out_dir.join("stdlib_reference.md")).expect("stdlib_reference.md");
    assert!(stdlib_md.contains("pg_begin"));
    assert!(stdlib_md.contains("mongo_upsert_doc"));
    assert!(stdlib_md.contains("unique PgTx"));

    let modules_md =
        fs::read_to_string(out_dir.join("modules_reference.md")).expect("modules_reference.md");
    assert!(modules_md.contains("tests/fixtures/pet_shop/domain.nk"));
    assert!(modules_md.contains("CommandStorePets"));
    assert!(modules_md.contains("QueryViewPets"));

    let html = fs::read_to_string(out_dir.join("index.html")).expect("index.html");
    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("REST OpenAPI 3.1"));

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn test_cli_nokymac_doc_subcomando_end_to_end() {
    let out_dir = make_temp_dir("cli_doc");
    let exe = env!("CARGO_BIN_EXE_nokymac");

    let output = Command::new(exe)
        .args([
            "doc",
            "--out",
            out_dir.to_str().unwrap(),
            "tests/fixtures/pet_shop",
        ])
        .output()
        .expect("Ejecución CLI nokymac doc");

    assert!(
        output.status.success(),
        "nokymac doc falló: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("7 módulos"));
    assert!(stdout.contains("8 endpoints OpenAPI 3.1"));
    assert!(out_dir.join("index.html").exists());
    assert!(out_dir.join("openapi.json").exists());

    let _ = fs::remove_dir_all(&out_dir);
}
