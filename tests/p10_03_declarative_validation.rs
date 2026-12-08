//! Fase 10.3 — Validación Declarativa Zero-Reflection (`where` en campos de `struct`),
//! exportación automática a OpenAPI 3.1 y errores acumulativos localizados en 8 idiomas.

use nokymac::docgen::generate_api_docs;
use std::fs;
use std::process::Command;

#[test]
fn test_struct_field_where_constraints_format_and_export_to_openapi_31() {
    let dir = std::env::temp_dir().join("nokyma_p10_03_openapi_val");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let nk_path = dir.join("dto.nk");
    let out_dir = dir.join("docs");

    let src = r#"
struct CreatePetRequest {
    name: String where value.length >= 2 and value.length <= 80,
    owner_email: String where str_is_email(value),
    pet_uuid: String where str_is_uuid(value),
    price_cents: Int where value > 0 and value <= 100000
}

fn main() -> Int {
    let req = CreatePetRequest {
        name: "Luna",
        owner_email: "ada@nokyma.dev",
        pet_uuid: "550e8400-e29b-41d4-a716-446655440000",
        price_cents: 4500
    }
    print(req.name)
    return 0
}
"#;
    fs::write(&nk_path, src).unwrap();

    // 1. Canonical formatter preserves `where` constraints on struct fields
    let fmt = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["fmt", nk_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        fmt.status.success(),
        "nokymac fmt failed: {}",
        String::from_utf8_lossy(&fmt.stderr)
    );
    let formatted = fs::read_to_string(&nk_path).unwrap();
    assert!(formatted.contains("owner_email: String where str_is_email(value)"));

    // 2. OpenAPI 3.1 schema automatically includes format, minLength, maxLength, exclusiveMinimum, maximum
    generate_api_docs(&dir, &out_dir).expect("docgen failed");
    let openapi = fs::read_to_string(out_dir.join("openapi.json")).unwrap();
    assert!(
        openapi.contains("\"format\":\"email\""),
        "openapi={}",
        openapi
    );
    assert!(
        openapi.contains("\"format\":\"uuid\""),
        "openapi={}",
        openapi
    );
    assert!(openapi.contains("\"minLength\":2"), "openapi={}", openapi);
    assert!(openapi.contains("\"maxLength\":80"), "openapi={}", openapi);
    assert!(
        openapi.contains("\"exclusiveMinimum\":0"),
        "openapi={}",
        openapi
    );
    assert!(
        openapi.contains("\"maximum\":100000"),
        "openapi={}",
        openapi
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_std_validation_import_with_accept_language_negotiation() {
    let tmp = std::env::temp_dir().join("nokyma_p10_03_i18n_val.nk");
    let src = r#"
import "std/validation"

fn main() -> Int {
    let lang = i18n_negotiate_lang("fr-FR,fr;q=0.9,en;q=0.8", ["en", "es", "fr", "de"], "en")
    let acc = val_new()
        |> val_email("email", "bad")
        |> val_uuid("id", "123")
    let json_body = val_errors_json_i18n(acc, lang)
    assert(str_contains(json_body, "\"lang\":\"fr\""), "negotiated FR")
    assert(str_contains(json_body, "adresse e-mail valide"), "FR email error")
    assert(str_contains(json_body, "UUID valide"), "FR uuid error")
    print("VALIDATION_I18N_OK")
    return 0
}
"#;
    fs::write(&tmp, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = fs::remove_file(&tmp);

    assert!(
        out.status.success(),
        "i18n validation test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("VALIDATION_I18N_OK"));
}
