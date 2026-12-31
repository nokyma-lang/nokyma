mod common;

#[test]
fn p14_05_http_worker_contract_violation_rolls_back_pgtx_sends_500_and_keeps_server_alive() {
    let require_db = std::env::var("REQUIRE_DB_TESTS").unwrap_or_default() == "1";
    let pg_ep = std::env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into());
    if std::net::TcpStream::connect(&pg_ep).is_err() {
        if require_db {
            panic!(
                "REQUIRE_DB_TESTS=1 pero PostgreSQL no responde en {}",
                pg_ep
            );
        }
        eprintln!("Skipping p14_05: PostgreSQL unavailable at {}", pg_ep);
        return;
    }

    let src = r#"
fn assert_positive(price: Float) -> Float
    requires price > 0.0
{
    return price
}

fn handle_one(req: HttpInbound, pg: PgCap) -> Int {
    match req {
        HttpInbound::HttpReq(_method, path, _tok, _body, reply) => {
            if path == "/fail" {
                let tx = pg_begin(pg)
                let tx = pg_tx_exec(tx, "INSERT INTO p14_05_orders (id, amount) VALUES ($1, CAST($2 AS DOUBLE PRECISION))", ["ghost-1", "-99.0"])
                // Violates `requires price > 0.0` while `tx` and `reply` are BOTH live!
                // Task boundary must catch it, drop `tx` (ROLLBACK) and drop `reply` (HTTP 500).
                let _bad = assert_positive(-99.0)
                let _ = pg_commit(tx)
                let _ = http_respond(reply, 200, "SHOULD_NOT_REACH")
                return 0
            }
            let _ = http_respond(reply, 200, "SERVER_HEALTHY")
            return 1
        }
    }
}

fn run_server(srv: HttpListener, pg: PgCap, ch: Channel[String]) -> Int {
    let mut i = 0
    while i < 2 {
        let req = http_accept_once(srv)
        sync {
            spawn handle_one(req, pg)
        }
        i = i + 1
    }
    send(ch, "DONE")
    return 0
}

fn run_client(client_net: NetCap, addr: String, ch: Channel[String]) -> Int {
    let r1 = http_get(client_net, "http://" + addr + "/fail")
    let s1 = match r1 {
        HttpResult::HttpOk(code, _body) => to_string(code),
        HttpResult::HttpErr(e) => "ERR:" + e
    }
    let r2 = http_get(client_net, "http://" + addr + "/health")
    let s2 = match r2 {
        HttpResult::HttpOk(code, body) => to_string(code) + ":" + body,
        HttpResult::HttpErr(e) => "ERR:" + e
    }
    send(ch, s1 + "|" + s2)
    return 0
}

fn main(env: EnvCap, net: NetCap) -> String {
    let ep = env_get_or(env, "PG_ENDPOINT", "127.0.0.1:5432")
    let user = env_get_or(env, "PG_USER", "nokyma")
    let pass = env_get_or(env, "PG_PASS", "nokyma_secret_pg_password")
    let db = env_get_or(env, "PG_DB", "petshop")
    let pg = pg_connect(net, ep, user, pass, db)

    let _ = pg_exec(pg, "CREATE TABLE IF NOT EXISTS p14_05_orders (id TEXT PRIMARY KEY, amount DOUBLE PRECISION NOT NULL)", [])
    let _ = pg_exec(pg, "DELETE FROM p14_05_orders", [])

    let srv = http_listen(net, "127.0.0.1:0")
    let addr = http_listener_addr(srv)
    let client_net = net_narrow(net, [addr])

    let ch: Channel[String] = channel()
    sync {
        spawn run_server(srv, pg, ch)
        spawn run_client(client_net, addr, ch)
    }

    let a = recv(ch)
    let b = recv(ch)
    let trace = if a == "DONE" { b } else { a }
    let rows = pg_query_doc(pg, "SELECT id FROM p14_05_orders WHERE id = $1", ["ghost-1"])
    let count = jdoc_len(rows)
    let _ = pg_exec(pg, "DROP TABLE IF EXISTS p14_05_orders", [])
    return trace + "|ROWS=" + to_string(count)
}
"#;

    let pg_ep = std::env::var("PG_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:5432".into());
    common::assert_parity_str_with_args(
        src,
        vec![
            common::host_env_cap(&["PG_ENDPOINT", "PG_USER", "PG_PASS", "PG_DB"]),
            common::host_net_cap(&[&pg_ep, "127.0.0.1:*"]),
        ],
        "500|200:SERVER_HEALTHY|ROWS=0",
    );
}

#[test]
fn p14_07_http_worker_runtime_trap_isolated_sends_500_and_keeps_server_alive() {
    let src = r#"
fn handle_one(req: HttpInbound) -> Int {
    match req {
        HttpInbound::HttpReq(_method, path, _tok, _body, reply) => {
            if path == "/fail" {
                // The reply remains owned by this worker when the runtime trap occurs.
                let _bad = 1 / 0
                let _ = http_respond(reply, 200, "SHOULD_NOT_REACH")
                return 0
            }
            let _ = http_respond(reply, 200, "SERVER_HEALTHY")
            return 1
        }
    }
}

fn run_server(srv: HttpListener, ch: Channel[String]) -> Int {
    let mut i = 0
    while i < 2 {
        let req = http_accept_once(srv)
        sync {
            spawn handle_one(req)
        }
        i = i + 1
    }
    send(ch, "DONE")
    return 0
}

fn run_client(client_net: NetCap, addr: String, ch: Channel[String]) -> Int {
    let r1 = http_get(client_net, "http://" + addr + "/fail")
    let s1 = match r1 {
        HttpResult::HttpOk(code, _body) => to_string(code),
        HttpResult::HttpErr(e) => "ERR:" + e
    }
    let r2 = http_get(client_net, "http://" + addr + "/health")
    let s2 = match r2 {
        HttpResult::HttpOk(code, body) => to_string(code) + ":" + body,
        HttpResult::HttpErr(e) => "ERR:" + e
    }
    send(ch, s1 + "|" + s2)
    return 0
}

fn main(net: NetCap) -> String {
    let srv = http_listen(net, "127.0.0.1:0")
    let addr = http_listener_addr(srv)
    let client_net = net_narrow(net, [addr])

    let ch: Channel[String] = channel()
    sync {
        spawn run_server(srv, ch)
        spawn run_client(client_net, addr, ch)
    }

    let a = recv(ch)
    let b = recv(ch)
    return if a == "DONE" { b } else { a }
}
"#;

    common::assert_parity_str_with_args(
        src,
        vec![common::host_net_cap(&["127.0.0.1:*"])],
        "500|200:SERVER_HEALTHY",
    );
}
