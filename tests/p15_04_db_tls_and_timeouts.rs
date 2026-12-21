use nokyma_mongodb::{MongoCapData, MongoConfig};
use nokyma_postgres::{PgCapData, PgConn, PgConnConfig, PgPoolConfig, PgSslMode};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn p15_04_pg_ssl_request_wire_and_fail_closed_on_rejection() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock pg");
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut req = [0u8; 8];
        stream.read_exact(&mut req).unwrap();
        assert_eq!(
            req,
            [0x00, 0x00, 0x00, 0x08, 0x04, 0xd2, 0x16, 0x2f],
            "PostgreSQL client must send exact 8-byte SSLRequest message"
        );
        // Server refuses TLS with 'N'
        stream.write_all(b"N").unwrap();
        stream.flush().unwrap();
    });

    let cfg = PgConnConfig {
        connect_timeout_ms: 1_000,
        read_timeout_ms: 1_000,
        write_timeout_ms: 1_000,
        ssl_mode: PgSslMode::VerifyFull,
        ca_file: None,
    };

    let err = PgConn::connect_with_config(&addr.to_string(), "nokyma", "secret", "petshop", &cfg)
        .err()
        .expect("PgSslMode::VerifyFull must fail closed when server replies 'N'");

    assert!(
        err.contains("rechazó la negociación SSLRequest"),
        "unexpected error: {}",
        err
    );
    server.join().unwrap();
}

#[test]
fn p15_04_pg_read_timeout_enforced_on_stalled_socket() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind stalled pg");
    let addr = listener.local_addr().unwrap();

    let _server = thread::spawn(move || {
        let (_stream, _) = listener.accept().unwrap();
        // Hold socket open without replying so client must hit read_timeout_ms
        thread::sleep(Duration::from_secs(3));
    });

    let cfg = PgConnConfig {
        connect_timeout_ms: 500,
        read_timeout_ms: 150,
        write_timeout_ms: 500,
        ssl_mode: PgSslMode::Require,
        ca_file: None,
    };

    let t0 = Instant::now();
    let res = PgConn::connect_with_config(&addr.to_string(), "nokyma", "secret", "petshop", &cfg);
    let elapsed = t0.elapsed();

    assert!(res.is_err(), "stalled PG socket must fail with timeout");
    assert!(
        elapsed < Duration::from_secs(2),
        "PG read_timeout_ms=150 took too long: {:?}",
        elapsed
    );
}

#[test]
fn p15_04_mongo_does_not_replay_op_msg_after_lost_response() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind stalled mongo");
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept initial Mongo connection");
        let mut header = [0u8; 4];
        stream
            .read_exact(&mut header)
            .expect("read OP_MSG length: client must send the ping");
        listener
            .set_nonblocking(true)
            .expect("enable nonblocking accept");

        // A buggy retry implementation opens a second connection while this
        // first socket is still waiting for its response.
        let deadline = Instant::now() + Duration::from_millis(500);
        let mut replayed = false;
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((_second, _)) => {
                    replayed = true;
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("unexpected accept error: {error}"),
            }
        }
        assert!(
            !replayed,
            "MongoDB command was replayed on a second connection"
        );
        drop(stream);
    });

    let cfg = MongoConfig {
        max_idle_streams: 2,
        connect_timeout_ms: 500,
        read_timeout_ms: 150,
        write_timeout_ms: 500,
        tls: false,
        ca_file: None,
        ..MongoConfig::default()
    };

    let t0 = Instant::now();
    let res = MongoCapData::connect_with_config(addr.to_string(), "test_db".into(), cfg);
    let elapsed = t0.elapsed();

    assert!(res.is_err(), "Mongo read timeout must fail");
    assert!(
        elapsed < Duration::from_secs(2),
        "Mongo read_timeout_ms=150 took too long: {:?}",
        elapsed
    );
    server
        .join()
        .expect("Mongo fake server must observe no replay");
}

#[test]
fn p15_04_pg_does_not_reexecute_query_after_lost_response() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock pg");
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept initial PG connection");

        // Consume the startup packet (length prefix plus payload).
        let mut startup_len = [0u8; 4];
        stream
            .read_exact(&mut startup_len)
            .expect("read startup length");
        let startup_len = i32::from_be_bytes(startup_len) as usize;
        assert!(startup_len >= 8, "invalid PostgreSQL startup packet");
        let mut startup_body = vec![0u8; startup_len - 4];
        stream
            .read_exact(&mut startup_body)
            .expect("read startup body");

        // Complete the minimal unauthenticated startup exchange.
        stream
            .write_all(&[b'R', 0, 0, 0, 8, 0, 0, 0, 0, b'Z', 0, 0, 0, 5, b'I'])
            .expect("send AuthenticationOk and ReadyForQuery");

        // Read one frame from the extended-query batch, then drop the socket
        // before any response. The query may already have reached the server.
        let mut frame_header = [0u8; 5];
        stream
            .read_exact(&mut frame_header)
            .expect("read Parse frame");
        let frame_len = i32::from_be_bytes(frame_header[1..5].try_into().unwrap()) as usize;
        let mut frame_body = vec![0u8; frame_len - 4];
        stream
            .read_exact(&mut frame_body)
            .expect("read Parse frame body");
        let _ = stream.shutdown(std::net::Shutdown::Both);
        drop(stream);

        listener
            .set_nonblocking(true)
            .expect("enable nonblocking accept");
        let deadline = Instant::now() + Duration::from_millis(500);
        let mut replayed = false;
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((_second, _)) => {
                    replayed = true;
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("unexpected accept error: {error}"),
            }
        }
        assert!(
            !replayed,
            "PostgreSQL SQL was re-executed on a second connection"
        );
    });

    let cfg = PgPoolConfig {
        max_conns: 1,
        connect_timeout_ms: 500,
        read_timeout_ms: 250,
        write_timeout_ms: 500,
        ssl_mode: PgSslMode::Disable,
        ..PgPoolConfig::default()
    };
    let pg = PgCapData::connect_with_config(
        addr.to_string(),
        "nokyma".into(),
        "secret".into(),
        "petshop".into(),
        cfg,
    )
    .expect("mock PostgreSQL startup should succeed");

    let result = pg.query_rows_pooled("SELECT 1", &[]);
    assert!(result.is_err(), "query must fail when response is lost");
    server
        .join()
        .expect("PG fake server must observe no replay");
}

#[test]
fn p15_04_mongo_tls_rejects_missing_ca_and_plain_server() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind plain mongo");
    let addr = listener.local_addr().unwrap();

    let _server = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 64];
            let _ = stream.read(&mut buf);
            // Send garbage non-TLS bytes
            let _ = stream.write_all(b"NOT_TLS_HANDSHAKE");
        }
    });

    // 1) Missing CA file must fail clearly
    let bad_ca_cfg = MongoConfig {
        tls: true,
        ca_file: Some("/nonexistent/nokyma_missing_ca.pem".into()),
        connect_timeout_ms: 500,
        read_timeout_ms: 500,
        write_timeout_ms: 500,
        ..MongoConfig::default()
    };
    let err = MongoCapData::connect_with_config(addr.to_string(), "test_db".into(), bad_ca_cfg)
        .err()
        .expect("missing CA file must fail");
    assert!(
        err.contains("fallo leyendo CA"),
        "unexpected missing-CA error: {}",
        err
    );

    // 2) TLS against plain/non-TLS server must fail TLS handshake
    let tls_cfg = MongoConfig {
        tls: true,
        ca_file: None,
        connect_timeout_ms: 500,
        read_timeout_ms: 500,
        write_timeout_ms: 500,
        ..MongoConfig::default()
    };
    let err2 = MongoCapData::connect_with_config(addr.to_string(), "test_db".into(), tls_cfg)
        .err()
        .expect("TLS against non-TLS server must fail");
    assert!(
        err2.contains("MongoDB") || err2.contains("TLS") || err2.contains("OP_MSG"),
        "unexpected TLS handshake error: {}",
        err2
    );
}

#[test]
fn p15_04_live_pg_and_mongo_with_explicit_timeouts() {
    if std::env::var("REQUIRE_DB_TESTS").is_err() {
        return;
    }
    let pg_cfg = PgPoolConfig {
        max_conns: 4,
        connect_timeout_ms: 2_000,
        read_timeout_ms: 3_000,
        write_timeout_ms: 3_000,
        ssl_mode: PgSslMode::Disable,
        ..PgPoolConfig::default()
    };
    let pg = PgCapData::connect_with_config(
        "127.0.0.1:5432".into(),
        "nokyma".into(),
        "nokyma_secret_pg_password".into(),
        "petshop".into(),
        pg_cfg,
    )
    .expect("live PG connect_with_config should succeed");
    let rows = pg
        .query_rows_pooled("SELECT 1 AS ok", &[])
        .expect("live PG query should succeed");
    assert_eq!(rows.len(), 1);

    let mongo_cfg = MongoConfig {
        max_idle_streams: 4,
        connect_timeout_ms: 2_000,
        read_timeout_ms: 3_000,
        write_timeout_ms: 3_000,
        tls: false,
        ca_file: None,
        ..MongoConfig::default()
    };
    let mongo =
        MongoCapData::connect_with_config("127.0.0.1:27017".into(), "petshop".into(), mongo_cfg)
            .expect("live Mongo connect_with_config should succeed");
    assert!(mongo.idle_pool_len() >= 1);
}
