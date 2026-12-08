use nokyma_postgres::PgCapData;
use nokymac::migrate::{
    MigrationState, migrate_status, migrate_up, migrate_verify, parse_postgres_url,
};
use std::fs;
use std::process::Command;

#[test]
fn p12_02_parse_postgres_url() {
    let (ep, user, pass, db) =
        parse_postgres_url("postgres://nokyma:secret@127.0.0.1:5432/petshop?sslmode=disable")
            .expect("parse url");
    assert_eq!(ep, "127.0.0.1:5432");
    assert_eq!(user, "nokyma");
    assert_eq!(pass, "secret");
    assert_eq!(db, "petshop");
}

#[test]
fn p12_02_transactional_sql_migrations_checksum_and_rollback_live_postgres() {
    let ep = std::env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into());
    let user = std::env::var("PG_USER").unwrap_or_else(|_| "nokyma".into());
    let pass = std::env::var("PG_PASS").unwrap_or_else(|_| "nokyma_secret_pg_password".into());
    let db = std::env::var("PG_DB").unwrap_or_else(|_| "petshop".into());

    let pool = match PgCapData::connect_pooled(ep.clone(), user.clone(), pass.clone(), db.clone()) {
        Ok(p) => p,
        Err(e) => {
            if std::env::var("REQUIRE_DB_TESTS").ok().as_deref() == Some("1") {
                panic!("REQUIRE_DB_TESTS=1 but PostgreSQL unavailable: {}", e);
            }
            return;
        }
    };

    let track_table = "nokyma_mig_test_p12_02";
    let data_table = "nokyma_mig_items_p12_02";
    let _ = pool.exec_pooled(&format!("DROP TABLE IF EXISTS {}", track_table), &[]);
    let _ = pool.exec_pooled(&format!("DROP TABLE IF EXISTS {}", data_table), &[]);

    let dir = std::env::temp_dir().join(format!("nokyma_p12_02_mig_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");

    // 1. Write 2 valid migrations
    fs::write(
        dir.join("001_create_items.sql"),
        format!(
            "CREATE TABLE {} (id INT PRIMARY KEY, name TEXT NOT NULL);",
            data_table
        ),
    )
    .expect("write 001");
    fs::write(
        dir.join("002_seed_item.sql"),
        format!("INSERT INTO {} (id, name) VALUES (1, 'alpha');", data_table),
    )
    .expect("write 002");

    // 2. Status before up: 2 pending
    let st0 = migrate_status(&pool, &dir, track_table).expect("status 0");
    assert_eq!(st0.applied_count, 0);
    assert_eq!(st0.pending_count, 2);

    // 3. Apply up
    let up1 = migrate_up(&pool, &dir, track_table).expect("up 1");
    assert_eq!(
        up1.applied,
        vec!["001_create_items.sql", "002_seed_item.sql"]
    );
    assert!(up1.skipped.is_empty());

    // 4. Idempotent second up skips both
    let up2 = migrate_up(&pool, &dir, track_table).expect("up 2");
    assert!(up2.applied.is_empty());
    assert_eq!(up2.skipped.len(), 2);

    // 5. Verify passes
    let ver = migrate_verify(&pool, &dir, track_table).expect("verify ok");
    assert_eq!(ver.applied_count, 2);
    assert_eq!(ver.mismatch_count, 0);

    // 6. Add a failing migration (valid INSERT followed by invalid SQL) -> linear PgTx ROLLBACK!
    fs::write(
        dir.join("003_broken.sql"),
        format!(
            "INSERT INTO {} (id, name) VALUES (2, 'ghost'); SELECT * FROM non_existent_table_xyz;",
            data_table
        ),
    )
    .expect("write 003");
    let err = migrate_up(&pool, &dir, track_table).expect_err("003 must fail and rollback");
    assert!(err.contains("003_broken.sql"), "error: {}", err);

    // Confirm 'ghost' row (id=2) was rolled back!
    let rows = pool
        .query_rows_pooled(&format!("SELECT id FROM {} ORDER BY id", data_table), &[])
        .expect("query rows");
    assert_eq!(rows.len(), 1, "ghost row must be rolled back by PgTx");

    // Remove 003 and tamper with 001 -> verify detects SHA-256 mismatch!
    let _ = fs::remove_file(dir.join("003_broken.sql"));
    fs::write(
        dir.join("001_create_items.sql"),
        format!(
            "CREATE TABLE {} (id INT PRIMARY KEY, name TEXT NOT NULL, extra INT);",
            data_table
        ),
    )
    .expect("tamper 001");
    let st_bad = migrate_status(&pool, &dir, track_table).expect("status bad");
    assert_eq!(st_bad.mismatch_count, 1);
    assert_eq!(st_bad.migrations[0].state, MigrationState::ChecksumMismatch);
    assert!(migrate_verify(&pool, &dir, track_table).is_err());

    // Also test CLI `nokymac migrate status --json`
    let url = format!("postgres://{}:{}@{}/{}", user, pass, ep, db);
    let cli_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "migrate",
            "status",
            "--json",
            "--url",
            &url,
            "--table",
            track_table,
            dir.to_str().unwrap(),
        ])
        .output()
        .expect("run nokymac migrate status");
    assert!(cli_out.status.success());
    let stdout = String::from_utf8_lossy(&cli_out.stdout);
    assert!(
        stdout.contains("\"mismatch_count\":1"),
        "stdout: {}",
        stdout
    );

    // Cleanup
    let _ = pool.exec_pooled(&format!("DROP TABLE IF EXISTS {}", track_table), &[]);
    let _ = pool.exec_pooled(&format!("DROP TABLE IF EXISTS {}", data_table), &[]);
    let _ = fs::remove_dir_all(&dir);
}
