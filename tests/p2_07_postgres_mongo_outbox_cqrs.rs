mod common;

use common::assert_compile_err;
use nokymac::frontend::loader::load_program_from_file;
use nokymac::ir::{lower, perceus};
use nokymac::mcp::introspect::inspect_program;
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::Value;
use nokymac::semantic::typecheck::TypeChecker;
use nokymac::stdlib::json::{JsonVal, parse_json_str};
use nokymac::stdlib::mongodb::bson::{BsonVal, decode_bson_doc, encode_bson_doc, json_to_bson};
use nokymac::stdlib::postgres::scram::{
    ScramClient, base64_decode, base64_encode, pbkdf2_hmac_sha256,
};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

#[test]
fn test_bson_binario_roundtrip_y_orden_comandos_op_msg() {
    let payload_json = r#"{"category":"dog","id":"pet-77","name":"Rocky","price":89.95,"tags":["vaccinated","friendly"]}"#;
    let parsed = parse_json_str(payload_json).expect("JSON válido");
    let cmd = vec![
        ("insert".to_string(), BsonVal::Str("pets_view".into())),
        (
            "documents".to_string(),
            BsonVal::Arr(vec![json_to_bson(&parsed)]),
        ),
        ("ordered".to_string(), BsonVal::Bool(true)),
        ("$db".to_string(), BsonVal::Str("petshop_cqrs".into())),
    ];

    let bytes = encode_bson_doc(&cmd);
    // El primer elemento tras los 4 bytes de longitud debe ser tag 0x02 (String) + "insert\0"
    assert_eq!(bytes[4], 0x02);
    assert_eq!(&bytes[5..12], b"insert\0");

    let (decoded, used) = decode_bson_doc(&bytes).expect("Decodificación BSON válida");
    assert_eq!(used, bytes.len());
    assert_eq!(
        decoded.get("insert"),
        Some(&JsonVal::Str("pets_view".into()))
    );
    assert_eq!(decoded.get("ordered"), Some(&JsonVal::Bool(true)));

    if let Some(JsonVal::Arr(docs)) = decoded.get("documents") {
        assert_eq!(docs.len(), 1);
        let canon = docs[0].to_canonical_string();
        assert!(canon.contains("\"name\":\"Rocky\""));
        assert!(canon.contains("\"price\":89.95"));
    } else {
        panic!("Se esperaba array documents en BSON decodificado");
    }
}

#[test]
fn test_scram_sha256_rfc5802_pbkdf2_y_base64() {
    let sample = b"nokyma-scram-auth-2026!";
    let b64 = base64_encode(sample);
    assert_eq!(base64_decode(&b64).unwrap(), sample);

    // Vector RFC 7914 / PBKDF2-HMAC-SHA256 ("password", "salt", c=1)
    let dk = pbkdf2_hmac_sha256(b"password", b"salt", 1);
    let hex: String = dk.iter().map(|b| format!("{:02x}", b)).collect();
    assert_eq!(
        hex,
        "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );

    let (client, init_msg) = ScramClient::new_initial("nokyma", "rOprNGfwEbeRWgbNEkqO");
    assert_eq!(
        std::str::from_utf8(&init_msg).unwrap(),
        "n,,n=nokyma,r=rOprNGfwEbeRWgbNEkqO"
    );

    // Rechazar servidor malicioso que altere el nonce del cliente
    let bad_srv = "r=NONCE_FALSO_123,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";
    assert!(
        client
            .process_server_first("secret", "rOprNGfwEbeRWgbNEkqO", bad_srv)
            .is_err()
    );

    let ok_srv =
        "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";
    let (client_final, srv_sig) = client
        .process_server_first("pencil", "rOprNGfwEbeRWgbNEkqO", ok_srv)
        .expect("SCRAM válido");
    assert!(client_final.starts_with("c=biws,r=rOprNGfwEbeRWgbNEkqO"));
    assert!(client_final.contains(",p="));
    assert!(!srv_sig.is_empty());
}

#[test]
fn test_envcap_netcap_y_linealidad_pgtx_estatica() {
    // 1. Utilidades REST + JSON arrays + EnvCap fallback permitido
    let src_ok = r#"
fn main(env: EnvCap) -> String {
    let modo = env_get_or(env, "PETSHOP_MODO", "produccion")
    let id = str_slice("/pets/pet-42", 6, 12)
    let arr = "[{\"id\":\"a\"},{\"id\":\"b\"}]"
    let segundo = json_get_str(json_array_get(arr, 1), "id")
    return modo + ":" + id + ":" + to_string(json_array_len(arr)) + ":" + segundo
}
"#;
    common::assert_parity_str_with_args(
        src_ok,
        vec![common::host_env_cap(&["PETSHOP_MODO"])],
        "produccion:pet-42:2:b",
    );

    // 2. EnvCap bloquea intento de exfiltrar variables fuera de la lista blanca
    let src_env_leak = r#"
fn main(env: EnvCap) -> String {
    return env_get_or(env, "AWS_SECRET_ACCESS_KEY", "none")
}
"#;
    common::assert_runtime_err_with_args(
        src_env_leak,
        vec![common::host_env_cap(&["PORT"])],
        "Violación EnvCap",
    );

    // 3. NetCap bloquea pg_connect y mongo_connect hacia servidores no autorizados
    let src_pg_block = r#"
fn main(net: NetCap) -> Int {
    let pg = pg_connect(net, "10.0.0.99:5432", "u", "p", "db")
    return 1
}
"#;
    common::assert_runtime_err_with_args(
        src_pg_block,
        vec![common::host_net_cap(&["127.0.0.1:8080"])],
        "Violación NetCap en pg_connect",
    );

    let src_mongo_block = r#"
fn main(net: NetCap) -> Int {
    let m = mongo_connect(net, "10.0.0.99:27017", "db")
    return 1
}
"#;
    common::assert_runtime_err_with_args(
        src_mongo_block,
        vec![common::host_net_cap(&["127.0.0.1:8080"])],
        "Violación NetCap en mongo_connect",
    );

    // 4. Linealidad estática: prohibido hacer doble commit o reutilizar `unique PgTx` tras `pg_commit`
    let src_double_commit = r#"
fn probar_doble_commit(pg: PgCap) -> PgCommitResult {
    let tx = pg_begin(pg)
    let ok1 = pg_commit(tx)
    let ok2 = pg_commit(tx)
    return ok2
}
fn main() -> Int { return 0 }
"#;
    assert_compile_err(src_double_commit, "tx");
}

#[test]
fn test_petshop_modulos_compilan_e_introspect_detecta_perfil_capacidades() {
    let (dom_ast, _) = load_program_from_file(Path::new("tests/fixtures/pet_shop/domain.nk"))
        .expect("domain.nk carga");
    let dom_manifest = inspect_program("tests/fixtures/pet_shop/domain.nk", &dom_ast);
    assert!(
        dom_manifest.pure_computation,
        "domain.nk debe ser 100% PURE_COMPUTATION sin capacidades de E/S"
    );
    assert_eq!(dom_manifest.interfaces.len(), 2);

    let (srv_ast, _) = load_program_from_file(Path::new("tests/fixtures/pet_shop/server.nk"))
        .expect("server.nk carga");
    let mut checker = TypeChecker::new();
    checker
        .check_program(&srv_ast)
        .expect("tests/fixtures/pet_shop/server.nk debe superar chequeo estático completo");

    let srv_manifest = inspect_program("tests/fixtures/pet_shop/server.nk", &srv_ast);
    assert!(!srv_manifest.pure_computation);
    assert!(
        srv_manifest
            .capabilities_required
            .contains(&"EnvCap".to_string())
    );
    assert!(
        srv_manifest
            .capabilities_required
            .contains(&"NetCap".to_string())
    );
    assert!(
        srv_manifest
            .capabilities_required
            .contains(&"FsCap".to_string())
    );
    assert!(
        srv_manifest
            .capabilities_minted
            .contains(&"PgCap".to_string())
    );
    assert!(
        srv_manifest
            .capabilities_minted
            .contains(&"MongoCap".to_string())
    );
    assert!(
        srv_manifest
            .capabilities_required
            .contains(&"HttpReply".to_string())
    );
}

fn db_services_available() -> bool {
    let pg_ep = std::env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into());
    let mongo_ep = std::env::var("MONGO_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:27017".into());
    let pg_ok = TcpStream::connect_timeout(
        &pg_ep
            .parse()
            .unwrap_or_else(|_| "127.0.0.1:5432".parse().unwrap()),
        Duration::from_millis(500),
    )
    .is_ok();
    let mongo_ok = TcpStream::connect_timeout(
        &mongo_ep
            .parse()
            .unwrap_or_else(|_| "127.0.0.1:27017".parse().unwrap()),
        Duration::from_millis(500),
    )
    .is_ok();
    pg_ok && mongo_ok
}

#[test]
fn test_live_postgres_perceus_drop_rollback_y_petshop_cqrs_outbox_e2e() {
    let require_db = std::env::var("REQUIRE_DB_TESTS").unwrap_or_default() == "1";
    if !db_services_available() {
        assert!(
            !require_db,
            "REQUIRE_DB_TESTS=1 activo pero PostgreSQL/MongoDB no están accesibles"
        );
        eprintln!("Aviso: omitiendo prueba live E2E (PostgreSQL/MongoDB no iniciados localmente)");
        return;
    }

    let (ast, _) = load_program_from_file(Path::new("tests/fixtures/pet_shop/e2e_verify.nk"))
        .expect("e2e_verify.nk debe cargar");
    let mut checker = TypeChecker::new();
    checker
        .check_program(&ast)
        .expect("e2e_verify.nk debe pasar análisis semántico");

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);
    let compiled = BytecodeCompiler::compile_module(&ir).expect("bytecode válido");
    let mut vm = BytecodeVm::new(compiled);

    let pg_ep = std::env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into());
    let mongo_ep = std::env::var("MONGO_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:27017".into());
    let res = vm
        .execute_function(
            "main",
            vec![
                common::host_env_cap(&[
                    "PG_ENDPOINT",
                    "PG_USER",
                    "PG_PASS",
                    "PG_DB",
                    "MONGO_ENDPOINT",
                    "MONGO_DB",
                ]),
                common::host_net_cap(&[&pg_ep, &mongo_ep, "127.0.0.1:*"]),
            ],
        )
        .expect("Ejecución E2E contra PostgreSQL 16 + MongoDB 7 reales debe triunfar");

    let out = match res {
        Value::String(s) => s,
        other => panic!("Se esperaba String de salida E2E, recibido {:?}", other),
    };

    // 1. Perceus Drop ejecutó ROLLBACK real en PostgreSQL tras precio inválido (-50.0)
    assert!(
        out.contains("GHOST_PG_LEN=0"),
        "Fallo rollback Perceus PgTx: {}",
        out
    );
    // 2. Todos los eventos del Transactional Outbox fueron proyectados y marcados published=true
    assert!(
        out.contains("PENDING_OUTBOX=0"),
        "Eventos pendientes en Outbox: {}",
        out
    );
    // 3. Autenticación, consistencia eventual CQRS y ciclo CRUD completo
    assert!(out.contains("401:{\"error\":\"unauthorized_token\","));
    assert!(out.contains("400:{\"error\":\"invalid_domain_price_or_name_rolled_back\","));
    assert!(out.contains("201:{\"category\":\"cat\",\"id\":\"pet-luna\",\"name\":\"Luna\""));
    assert!(out.contains("200:{\"flushed\":1}"));
    assert!(out.contains("\"name\":\"Luna Adoptada\",\"price\":150,\"status\":\"adopted\""));
    assert!(out.contains("200:{\"deleted\":true,\"id\":\"pet-luna\"}"));
}
