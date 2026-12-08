mod common;

use common::{
    assert_compile_err, assert_parity_int, assert_parity_str, assert_runtime_err, make_temp_dir,
};
use std::fs;

#[test]
fn test_fscap_escritura_atomica_listado_readonly_y_bloqueo_traversal() {
    let dir = make_temp_dir("fs_ops");
    let root = dir.to_str().unwrap();

    let source = format!(
        r#"
        fn main() -> String {{
            let cap = fs_sandbox("{root}")
            let ok1 = fs_write_text(cap, "notas/b.txt", "Hola")
            let ok2 = fs_append_text(cap, "notas/b.txt", " Mundo")
            let ok3 = fs_write_text(cap, "notas/a.txt", "Primero")

            let lista = fs_list_dir(cap, "notas")
            let ro = fs_readonly(cap)
            let contenido = fs_read_text(ro, "notas/b.txt")

            let borrado = fs_delete(cap, "notas/a.txt")
            let existe_a = fs_exists(cap, "notas/a.txt")

            return lista[0] + "," + lista[1] + "|" + contenido + "|del=" + to_string(borrado) + ",ex=" + to_string(existe_a)
        }}
        "#,
        root = root
    );
    assert_parity_str(&source, "a.txt,b.txt|Hola Mundo|del=true,ex=false");

    // Escribir con capacidad de solo lectura debe fallar
    let ro_write = format!(
        r#"
        fn main() -> Bool {{
            let cap = fs_readonly(fs_sandbox("{root}"))
            return fs_write_text(cap, "prohibido.txt", "x")
        }}
        "#,
        root = root
    );
    assert_runtime_err(&ro_write, "solo lectura");

    // Path traversal fuera del sandbox debe fallar
    let escape = format!(
        r#"
        fn main() -> String {{
            let cap = fs_sandbox("{root}")
            return fs_read_text(cap, "../../etc/passwd")
        }}
        "#,
        root = root
    );
    assert_runtime_err(&escape, "Violación FsCap");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_json_canonico_firmas_identicas_y_extractores_tipados() {
    let source = r#"
        struct Orden {
            zebra: Int,
            alfa: String,
            activa: Bool
        }

        fn main() -> String {
            let o = Orden { zebra: 99, alfa: "bot-7", activa: true }
            // Claves ordenadas alfabéticamente de forma determinista: activa, alfa, zebra
            let canon_struct = json_stringify(o)

            let desordenado_1 = "{ \"z\": 10, \"a\": \"ok\", \"flag\": true, \"pi\": 3.5 }"
            let desordenado_2 = "{\"pi\":3.5,\"a\":\"ok\",\"z\":10,\"flag\":true}"

            let c1 = json_canonicalize(desordenado_1)
            let c2 = json_canonicalize(desordenado_2)
            let misma_firma = constant_time_eq(hmac_sha256("clave1234", c1), hmac_sha256("clave1234", c2))

            let a = json_get_str(c1, "a")
            let z = json_get_int(c1, "z")
            let f = json_get_bool(c1, "flag")
            let invalido = json_valid("{mal_json")

            return canon_struct + "|eq=" + to_string(misma_firma) + "|" + a + ":" + to_string(z) + ":" + to_string(f) + ":inv=" + to_string(invalido)
        }
    "#;

    assert_parity_str(
        source,
        "{\"activa\":true,\"alfa\":\"bot-7\",\"zebra\":99}|eq=true|ok:10:true:inv=false",
    );
}

#[test]
fn test_kv_tx_rollback_automatico_en_perceus_drop_y_persistencia() {
    let dir = make_temp_dir("kv_tx");
    let root = dir.to_str().unwrap();

    let source = format!(
        r#"
        fn registrar_mascota(store: KvStore, id: String, payload_json: String, autorizado: Bool) -> String {{
            let tx = kv_begin(store)
            let tx = kv_tx_put(tx, id, payload_json)

            if not autorizado {{
                // Salida temprana SIN llamar a kv_commit(tx):
                // Perceus inyecta PERCEUS_DROP tx y ejecuta ROLLBACK automático!
                return "DENEGADO"
            }}

            let ok = kv_commit(tx)
            return "CREADO"
        }}

        fn main() -> String {{
            let store = kv_open()
            let cap = fs_sandbox("{root}")

            // 1. Intento no autorizado -> debe revertirse automáticamente y liberar el lock de tx
            let r1 = registrar_mascota(store, "pet:1", "{{\"nombre\":\"Rex\"}}", false)
            let existe_tras_aborto = kv_has(store, "pet:1")
            let rb_count = kv_rollback_count(store)

            // 2. Intento autorizado sobre el mismo store -> debe hacer commit limpio
            let r2 = registrar_mascota(store, "pet:2", "{{\"nombre\":\"Luna\"}}", true)
            let cm_count = kv_commit_count(store)

            // 3. Guardar snapshot a disco con FsCap y recargarlo en otro KvStore
            let saved = kv_save_snapshot(store, cap, "db/snapshot.json")
            let restaurado = kv_load_snapshot(cap, "db/snapshot.json")
            let recuperado = json_get_str(kv_get(restaurado, "pet:2"), "nombre")

            return r1 + ":" + to_string(existe_tras_aborto) + ":rb=" + to_string(rb_count) + "|" + r2 + ":cm=" + to_string(cm_count) + "|" + recuperado
        }}
        "#,
        root = root
    );

    assert_parity_str(&source, "DENEGADO:false:rb=1|CREADO:cm=1|Luna");

    // Verificar que el compilador prohíbe hacer doble commit sobre unique KvTx (use-after-move)
    let double_commit = r#"
        fn main() -> Int {
            let store = kv_open()
            let tx = kv_begin(store)
            let a = kv_commit(tx)
            let b = kv_commit(tx)
            return 0
        }
    "#;
    assert_compile_err(double_commit, "use-after-move");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_kv_tx_delete_y_lectura_aislada_antes_de_commit() {
    let source = r#"
        fn main() -> Int {
            let store = kv_open()
            let tx1 = kv_begin(store)
            let tx1 = tx1 |> kv_tx_put("k1", "v1") |> kv_tx_put("k2", "v2")
            let ok1 = kv_commit(tx1)

            // Borrar k1 y actualizar k2 en nueva transacción
            let tx2 = kv_begin(store)
            let tx2 = tx2 |> kv_tx_delete("k1") |> kv_tx_put("k2", "actualizado")
            // Antes del commit, k1 sigue visible en store (aislamiento de lecturas)
            let visible_antes = kv_has(store, "k1")
            let ok2 = kv_commit(tx2)
            let visible_despues = kv_has(store, "k1")

            if visible_antes and not visible_despues and kv_get(store, "k2") == "actualizado" {
                return kv_len(store)
            }
            return 0
        }
    "#;

    assert_parity_int(source, 1);
}
