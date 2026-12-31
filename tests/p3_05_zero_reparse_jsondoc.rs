mod common;

use common::{assert_parity_str, assert_runtime_err, compile_to_ir};
use nokymac::frontend::{lexer, parser};
use nokymac::mcp::introspect::inspect_program;
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine, VmLimits};
use std::net::TcpStream;
use std::time::Duration;

#[test]
fn test_jsondoc_pasada_unica_accesores_anidados_y_paridad_vms() {
    let src = r#"
fn procesar(raw: String) -> String {
    return match json_parse(raw) {
        JsonParseResult::JsonInvalid(motivo) => "INVALID:" + motivo,
        JsonParseResult::JsonOk(doc) => {
            if not jdoc_has_all(doc, ["name", "category", "price", "meta", "tags"]) {
                return "MISSING"
            }
            let nombre = jdoc_str(doc, "name")
            let estado = jdoc_str_or(doc, "status", "available")
            let stock = jdoc_int_or(doc, "stock", 5)
            let precio = jdoc_float(doc, "price")
            let descuento = jdoc_float_or(doc, "discount", 1.5)
            let activo = jdoc_bool_or(doc, "active", true)

            let meta = jdoc_get(doc, "meta")
            let edad = jdoc_int(meta, "age")
            let vacunado = jdoc_bool(meta, "vaccinated")

            let tags = jdoc_get(doc, "tags")
            let num_tags = jdoc_len(tags)
            let primer_tag_doc = jdoc_at(tags, 0)
            let primer_tag = jdoc_to_json(primer_tag_doc)

            return nombre + "|" + estado + "|" + to_string(stock) + "|" + to_string(precio - descuento)
                + "|" + to_string(activo) + "|" + to_string(edad) + "|" + to_string(vacunado)
                + "|" + to_string(num_tags) + "|" + primer_tag + "|" + to_string(jdoc_has(doc, "missing"))
        }
    }
}

fn main() -> String {
    let ok_json = "{\"name\":\"Kira\",\"category\":\"dog\",\"price\":120.5,\"status\":null,\"meta\":{\"age\":3,\"vaccinated\":true},\"tags\":[\"friendly\",\"trained\"]}"
    let bad_json = "{\"name\":\"Kira\", INVALID}"
    let faltan_campos = "{\"name\":\"Kira\"}"
    return procesar(ok_json) + " || " + procesar(faltan_campos) + " || " + str_slice(procesar(bad_json), 0, 8)
}
"#;
    assert_parity_str(
        src,
        "Kira|available|5|119|true|3|true|2|\"friendly\"|false || MISSING || INVALID:",
    );
}

#[test]
fn test_jsondoc_errores_tipados_limites_memoria_y_pureza_mcp() {
    // 1. Si un campo existe con tipo incompatible, jdoc_*_or falla explícitamente (no oculta corrupción)
    let src_bad_type = r#"
fn main() -> Int {
    return match json_parse("{\"limit\":\"no_es_entero\"}") {
        JsonParseResult::JsonOk(doc) => jdoc_int_or(doc, "limit", 10),
        JsonParseResult::JsonInvalid(_) => 0,
    }
}
"#;
    assert_runtime_err(src_bad_type, "jdoc_int_or");

    // 2. jdoc_at fuera de rango falla limpiamente en ambas VMs
    let src_oob = r#"
fn main() -> String {
    return match json_parse("[{\"a\":1}]") {
        JsonParseResult::JsonOk(arr) => jdoc_to_json(jdoc_at(arr, 4)),
        JsonParseResult::JsonInvalid(e) => e,
    }
}
"#;
    assert_runtime_err(src_oob, "fuera de rango");

    // 3. VmLimits (--max-alloc) bloquea payloads JSON entrantes sobredimensionados en json_parse
    let src_dos = r#"
fn main(entrante: String) -> Int {
    return match json_parse(entrante) {
        JsonParseResult::JsonOk(doc) => jdoc_len(doc),
        JsonParseResult::JsonInvalid(_) => -1,
    }
}
"#;
    let ir = compile_to_ir(src_dos).expect("compila");
    let tight_limits = VmLimits {
        max_steps: Some(10_000),
        max_collection_items: Some(24),
        ..VmLimits::default()
    };
    let payload_grande =
        Value::str("{\"payload\":\"01234567890123456789012345678901234567890123456789\"}");
    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .unwrap()
        .clone();
    let mut ir_vm = VirtualMachine::new(&ir).with_limits(tight_limits);
    assert!(
        ir_vm
            .execute_function(&main_fn, vec![payload_grande.clone()])
            .unwrap_err()
            .contains("JsonParse")
    );

    let compiled = BytecodeCompiler::compile_module(&ir).unwrap();
    let mut bc_vm = BytecodeVm::new(compiled).with_limits(tight_limits);
    assert!(
        bc_vm
            .execute_function("main", vec![payload_grande])
            .unwrap_err()
            .contains("JsonParse")
    );

    // 4. Un módulo que opera con `borrow JsonDoc` sigue siendo 100% PURE_COMPUTATION
    let tokens = lexer::tokenize(src_dos).unwrap();
    let ast = parser::Parser::new(tokens).parse_program().unwrap();
    let manifest = inspect_program("pure_json.nk", &ast);
    assert!(
        manifest.pure_computation,
        "JsonDoc es un valor inmutable en memoria, no una capacidad de E/S"
    );
}

#[test]
fn test_live_pg_query_doc_y_pg_tx_query_doc_cero_reparseo() {
    let pg_ep = std::env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into());
    let pg_ok = TcpStream::connect_timeout(
        &pg_ep
            .parse()
            .unwrap_or_else(|_| "127.0.0.1:5432".parse().unwrap()),
        Duration::from_millis(500),
    )
    .is_ok();

    let require_db = std::env::var("REQUIRE_DB_TESTS").unwrap_or_default() == "1";
    if !pg_ok {
        assert!(
            !require_db,
            "REQUIRE_DB_TESTS=1 activo pero PostgreSQL no está accesible en {}",
            pg_ep
        );
        eprintln!("Aviso: omitiendo test_live_pg_query_doc (PostgreSQL no disponible)");
        return;
    }

    let src = r#"
fn main(env: EnvCap, net: NetCap) -> Int {
    let ep = env_get_or(env, "PG_ENDPOINT", "127.0.0.1:5432")
    let user = env_get_or(env, "PG_USER", "nokyma")
    let pass = env_get_or(env, "PG_PASS", "nokyma_secret_pg_password")
    let db = env_get_or(env, "PG_DB", "petshop")

    let pg = pg_connect(net, ep, user, pass, db)

    let _ = pg_exec(pg, "CREATE TABLE IF NOT EXISTS jdoc_probe (code TEXT PRIMARY KEY, qty INTEGER NOT NULL)", [])
    let _ = pg_exec(pg, "DELETE FROM jdoc_probe", [])

    let tx1 = pg_begin(pg)
    let tx2 = pg_tx_exec(tx1, "INSERT INTO jdoc_probe (code, qty) VALUES ($1, CAST($2 AS INTEGER)), ($3, CAST($4 AS INTEGER))", ["A1", "15", "B2", "27"])
    let en_tx = pg_tx_query_doc(tx2, "SELECT code, qty FROM jdoc_probe ORDER BY code ASC", [])
    let suma_tx = jdoc_int(jdoc_at(en_tx, 0), "qty") + jdoc_int(jdoc_at(en_tx, 1), "qty")
    let _ = pg_commit(tx2)

    let fuera_tx = pg_query_doc(pg, "SELECT code, qty FROM jdoc_probe WHERE code = $1", ["B2"])
    let qty_b2 = jdoc_int(jdoc_at(fuera_tx, 0), "qty")
    return suma_tx * 100 + qty_b2
}
"#;
    common::assert_parity_int_with_args(
        src,
        vec![
            common::host_env_cap(&["PG_ENDPOINT", "PG_USER", "PG_PASS", "PG_DB"]),
            common::host_net_cap(&[&pg_ep]),
        ],
        4227,
    );
}
