mod common;

use common::{assert_parity_int_with_args, host_env_cap, host_net_cap};

#[test]
fn p13_05_pg_commit_returns_err_on_deferred_constraint_violation() {
    let require_db = std::env::var("REQUIRE_DB_TESTS").unwrap_or_default() == "1";
    let pg_ep = std::env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into());
    if std::net::TcpStream::connect(&pg_ep).is_err() {
        if require_db {
            panic!(
                "REQUIRE_DB_TESTS=1 pero PostgreSQL no responde en {}",
                pg_ep
            );
        }
        eprintln!(
            "Skipping p13_05_pg_commit_returns_err_on_deferred_constraint_violation: PostgreSQL unavailable at {}",
            pg_ep
        );
        return;
    }

    let src = r#"
fn main(env: EnvCap, net: NetCap) -> Int {
    let ep = env_get_or(env, "PG_ENDPOINT", "127.0.0.1:5432")
    let user = env_get_or(env, "PG_USER", "nokyma")
    let pass = env_get_or(env, "PG_PASS", "nokyma_secret_pg_password")
    let db = env_get_or(env, "PG_DB", "petshop")
    let pg = pg_connect(net, ep, user, pass, db)

    let _ = pg_exec(pg, "DROP TABLE IF EXISTS p13_deferred_child", [])
    let _ = pg_exec(pg, "DROP TABLE IF EXISTS p13_deferred_parent", [])
    let _ = pg_exec(pg, "CREATE TABLE p13_deferred_parent (id INT PRIMARY KEY)", [])
    let _ = pg_exec(pg, "CREATE TABLE p13_deferred_child (id INT PRIMARY KEY, parent_id INT NOT NULL REFERENCES p13_deferred_parent(id) DEFERRABLE INITIALLY DEFERRED)", [])

    // 1. Valid commit returns PgCommitResult::Ok(true)
    let tx_ok = pg_begin(pg)
    let tx_ok = pg_tx_exec(tx_ok, "INSERT INTO p13_deferred_parent (id) VALUES (1)", [])
    let ok_flag = match pg_commit(tx_ok) {
        PgCommitResult::Ok(b) => if b { 10 } else { 0 },
        PgCommitResult::Err(_) => 0
    }

    // 2. Deferred FK violation succeeds on INSERT, fails at COMMIT -> PgCommitResult::Err(msg)
    let tx_bad = pg_begin(pg)
    let tx_bad = pg_tx_exec(tx_bad, "INSERT INTO p13_deferred_child (id, parent_id) VALUES (100, 999999)", [])
    let err_flag = match pg_commit(tx_bad) {
        PgCommitResult::Ok(_) => 0,
        PgCommitResult::Err(msg) => if msg.length > 0 { 5 } else { 0 }
    }

    let _ = pg_exec(pg, "DROP TABLE IF EXISTS p13_deferred_child", [])
    let _ = pg_exec(pg, "DROP TABLE IF EXISTS p13_deferred_parent", [])

    return ok_flag + err_flag
}
"#;

    assert_parity_int_with_args(
        src,
        vec![
            host_env_cap(&["PG_ENDPOINT", "PG_USER", "PG_PASS", "PG_DB"]),
            host_net_cap(&[&pg_ep]),
        ],
        15,
    );
}
