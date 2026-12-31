mod common;

use common::{assert_compile_err, assert_parity_str, make_temp_dir};
use nokymac::docgen::generate_api_docs;
use nokymac::stdlib::json::{JsonVal, parse_json_str};
use std::fs;
use std::path::Path;

#[test]
fn test_let_wildcard_descarta_escalares_y_bloquea_recursos_unique() {
    let src_ok = r#"
fn efecto_secundario(x: Int) -> Bool {
    return x > 0
}

fn main() -> String {
    let _ = efecto_secundario(10)
    let _ = efecto_secundario(20)
    return "LIMPIO"
}
"#;
    assert_parity_str(src_ok, "LIMPIO");

    // Prohibido descartar silenciosamente una transacción lineal `unique KvTx` o `unique PgTx`
    let src_leak_kv = r#"
fn main() -> Int {
    let s = kv_open()
    let _ = kv_begin(s)
    return 0
}
"#;
    assert_compile_err(src_leak_kv, "Error de linealidad");

    let src_leak_pg = r#"
fn f(pg: PgCap) -> Int {
    let _ = pg_begin(pg)
    return 0
}
fn main() -> Int { return 0 }
"#;
    assert_compile_err(src_leak_pg, "Error de linealidad");
}

#[test]
fn test_http_json_exige_struct_explicito_y_serializa_sin_escapes() {
    // 1. Rechazar String crudo en `http_json` (exige struct explícito o List[Struct])
    let src_raw_str = r#"
fn responder_mal(unique reply: HttpReply) {
    reply |> http_json(400, "{\"error\":\"raw_string_forbidden\"}")
}
fn main() -> Int { return 0 }
"#;
    assert_compile_err(src_raw_str, "http_json");

    // 2. Ejecución real loopback TCP con `reply |> http_json(status, struct)` y `List[Struct]`
    let src_typed_http = r#"
struct ErrorApi { error: String }
struct ItemCatalogo { codigo: String, stock: Int }

task servidor_tipado(srv: HttpListener) {
    match http_accept_once(srv) {
        HttpInbound::HttpReq(metodo, ruta, _tok, _body, reply) => {
            if ruta == "/items" {
                let items = [
                    ItemCatalogo { codigo: "A1", stock: 5 },
                    ItemCatalogo { codigo: "B2", stock: 12 }
                ]
                reply |> http_json(200, items)
            } else {
                reply |> http_json(400, ErrorApi { error: "bad_route" })
            }
        }
    }
}

fn main(net: NetCap) -> String {
    let srv = http_listen(net, "127.0.0.1:0")
    let url = "http://" + http_listener_addr(srv)
    let mut salida = ""
    sync {
        spawn servidor_tipado(srv)
        match http_get(net, url + "/items") {
            HttpResult::HttpOk(code, body) => {
                salida = to_string(code) + ":" + body
            },
            HttpResult::HttpErr(e) => {
                salida = "ERR:" + e
            },
        }
    }
    return salida
}
"#;
    common::assert_parity_str_with_args(
        src_typed_http,
        vec![common::host_net_cap(&["127.0.0.1:*"])],
        "200:[{\"codigo\":\"A1\",\"stock\":5},{\"codigo\":\"B2\",\"stock\":12}]",
    );
}

#[test]
fn test_openapi_31_extrae_components_schemas_reales_desde_structs() {
    let out_dir = make_temp_dir("openapi_schemas");
    let _ = generate_api_docs(Path::new("tests/fixtures/pet_shop"), &out_dir)
        .expect("nokymac doc sobre tests/fixtures/pet_shop");

    let raw = fs::read_to_string(out_dir.join("openapi.json")).expect("openapi.json existe");
    let parsed = parse_json_str(&raw).expect("JSON válido");

    if let JsonVal::Obj(root) = parsed {
        let comps = match root.get("components") {
            Some(JsonVal::Obj(c)) => c,
            _ => panic!("Falta components en openapi.json"),
        };
        let schemas = match comps.get("schemas") {
            Some(JsonVal::Obj(s)) => s,
            _ => panic!("Falta components.schemas en openapi.json"),
        };

        // Verificar que los structs de dominio y respuesta están tipados al 100% en OpenAPI 3.1
        assert!(schemas.contains_key("Mascota"), "Falta schema Mascota");
        assert!(schemas.contains_key("ApiError"), "Falta schema ApiError");
        assert!(
            schemas.contains_key("HealthStatus"),
            "Falta schema HealthStatus"
        );
        assert!(
            schemas.contains_key("OutboxFlushResult"),
            "Falta schema OutboxFlushResult"
        );
        assert!(
            schemas.contains_key("DeletePetResult"),
            "Falta schema DeletePetResult"
        );
        // Structs con capacidades internas (RepoPostgresOutbox / VistaMongoPets) NO deben filtrarse al contrato público
        assert!(!schemas.contains_key("RepoPostgresOutbox"));
        assert!(!schemas.contains_key("VistaMongoPets"));

        // Verificar que las rutas referencian `$ref` hacia `#/components/schemas/...`
        assert!(raw.contains("\"#/components/schemas/HealthStatus\""));
        assert!(raw.contains("\"#/components/schemas/Mascota\""));
        assert!(raw.contains("\"#/components/schemas/ApiError\""));
        assert!(raw.contains("\"#/components/schemas/OutboxFlushResult\""));
    } else {
        panic!("Raíz inválida");
    }

    let _ = fs::remove_dir_all(&out_dir);
}
