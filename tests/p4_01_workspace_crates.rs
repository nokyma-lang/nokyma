mod common;

use common::make_temp_dir;
use nokyma_json::{JsonVal, count_json_nodes, parse_json_str};
use nokyma_kv::KvStoreHandle;
use nokyma_mongodb::{MongoCapData, bson::BsonVal};
use nokyma_postgres::PgCapData;
use nokyma_queue::QueueCapHandle;
use nokyma_sec::{FsCapData, NetCapData, bytes_to_hex, hex_to_bytes, sha256_bytes};
use nokyma_sftp::SftpCapData;
use nokyma_tensor::{ComputeBackend, MatrixData, TensorNd};
use std::collections::HashSet;
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

#[test]
fn test_crates_independientes_json_sec_tensor_nd_queue_kv_sftp() {
    // 1. nokyma-json + nokyma-sec roundtrip hexadecimal
    let parsed = parse_json_str("{\"b\":2,\"a\":[true,null]}").expect("JSON válido");
    assert_eq!(parsed.to_canonical_string(), "{\"a\":[true,null],\"b\":2}");
    assert_eq!(count_json_nodes(&parsed), 5);

    let digest = sha256_bytes(b"nokyma-workspace");
    let hex = bytes_to_hex(&digest);
    assert_eq!(hex_to_bytes(&hex).unwrap(), digest);

    // 2. nokyma-tensor: TensorNd N-dimensional (3D -> reshape 2D O(1) cero-copia) + Matrix SIMD paralelo
    let mut seq = Vec::with_capacity(24);
    for i in 0..24 {
        seq.push(i as f64);
    }
    let t3d = TensorNd::from_vec(vec![2, 3, 4], seq).expect("Tensor 3D válido");
    assert_eq!(t3d.strides, vec![12, 4, 1]);
    assert_eq!(t3d.get(&[1, 2, 3]).unwrap(), 23.0);

    let ptr_before = Arc::as_ptr(&t3d.data);
    let t2d = t3d.reshape(vec![6, 4]).expect("reshape cero-copia");
    assert_eq!(Arc::as_ptr(&t2d.data), ptr_before);
    assert_eq!(t2d.get(&[5, 3]).unwrap(), 23.0);

    let a = MatrixData::fill(96, 96, 2.0);
    let b = MatrixData::identity(96);
    let c_seq = a.matmul_with_backend(&b, ComputeBackend::CpuSimd).unwrap();
    let c_par = a
        .matmul_with_backend(&b, ComputeBackend::CpuParallelSimd)
        .unwrap();
    assert_eq!(c_seq.sum(), c_par.sum());
    assert_eq!(c_par.sum(), 96.0 * 96.0 * 2.0);

    // 3. nokyma-queue + nokyma-kv + nokyma-sftp desacoplados del compilador
    let q = QueueCapHandle::open(2);
    q.push("job-1".into());
    {
        let _unacked = q.lease().unwrap(); // Drop dispara auto-requeue
    }
    assert_eq!(q.0.lock().unwrap().requeued, 1);
    let msg2 = q.lease().unwrap();
    msg2.0.lock().unwrap().ack().unwrap();
    assert_eq!(q.0.lock().unwrap().acked, 1);

    let tmp = make_temp_dir("p4_crates");
    let fs_cap = Arc::new(FsCapData::new_sandbox(tmp.to_str().unwrap()).unwrap());
    let mut eps = HashSet::new();
    eps.insert("sftp.internal:22".into());
    let net_cap = NetCapData {
        allowed_endpoints: eps,
    };
    let sftp =
        SftpCapData::connect(&net_cap, "sftp.internal:22".into(), Arc::clone(&fs_cap)).unwrap();
    assert!(sftp.put_verified("lote.csv", "id,val\n1,99").unwrap());
    assert_eq!(
        sftp.get_verified("lote.csv", Some(1024)).unwrap(),
        "id,val\n1,99"
    );

    let kv = KvStoreHandle::open();
    {
        let tx = kv.begin().unwrap();
        tx.0.lock()
            .unwrap()
            .staged_puts
            .insert("k".into(), "v".into());
        // Sin commit -> Drop incrementa rollbacks
    }
    assert_eq!(kv.0.lock().unwrap().rollbacks, 1);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_live_pool_conexiones_y_consultas_asincronas_postgres_y_mongodb() {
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

    let require_db = std::env::var("REQUIRE_DB_TESTS").unwrap_or_default() == "1";
    if !(pg_ok && mongo_ok) {
        assert!(
            !require_db,
            "REQUIRE_DB_TESTS=1 activo pero PostgreSQL/MongoDB no están disponibles"
        );
        return;
    }

    let pg_user = std::env::var("PG_USER").unwrap_or_else(|_| "nokyma".into());
    let pg_pass = std::env::var("PG_PASS").unwrap_or_else(|_| "nokyma_secret_pg_password".into());
    let pg_db = std::env::var("PG_DB").unwrap_or_else(|_| "petshop".into());

    let pg = PgCapData::connect_pooled(pg_ep, pg_user, pg_pass, pg_db).expect("pool PG conectado");
    assert_eq!(pg.idle_pool_len(), 1);

    // Ejecutar consulta y transacción verificando reciclaje de conexiones al pool
    let rows = pg
        .query_rows_pooled("SELECT 21 + 21 AS total", &[])
        .unwrap();
    assert_eq!(pg.idle_pool_len(), 1);
    if let Some(JsonVal::Obj(m)) = rows.first() {
        assert_eq!(m.get("total"), Some(&JsonVal::Num(42.0)));
    } else {
        panic!("Fila inesperada en pool PG");
    }

    // Consulta asíncrona en hilo de fondo
    let fut_pg = pg.query_rows_async("SELECT $1 AS saludo".into(), vec!["hola-async".into()]);
    let async_rows = fut_pg.join().unwrap().unwrap();
    if let Some(JsonVal::Obj(m)) = async_rows.first() {
        assert_eq!(m.get("saludo"), Some(&JsonVal::Str("hola-async".into())));
    }

    // Pool de sockets MongoDB + comando asíncrono
    let mongo = MongoCapData::connect_pooled(mongo_ep, "petshop_pool_test".into())
        .expect("pool Mongo conectado");
    assert!(mongo.idle_pool_len() >= 1);
    let fut_m = mongo.send_command_async(vec![
        ("ping".into(), BsonVal::Int32(1)),
        ("$db".into(), BsonVal::Str("petshop_pool_test".into())),
    ]);
    let pong = fut_m.join().unwrap().unwrap();
    assert!(pong.contains_key("ok"));
}
