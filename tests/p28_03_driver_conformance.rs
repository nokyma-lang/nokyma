//! Fase 28 (#113) — Suite de conformidad de drivers independiente de implementación.
//!
//! Define contratos ejecutables por subsistema (éxito/no-encontrado, credenciales/permisos,
//! no disponible/timeout, parámetros inválidos/límites, transacción/rollback/recurso,
//! cola ack/nack/DLQ y redacción de secretos) ejecutados a través de programas Nokyma
//! contra los adaptadores actuales (`*_try`). Cualquier driver nativo futuro en `.nk`
//! deberá pasar esta misma suite verificando:
//!   1. Valor Nokyma devuelto (`Result[T, DriverError]` / `Option[T]`).
//!   2. Categoría cerrada `ErrorKind`.
//!   3. Estado final de recursos (rollback en `Drop`, liberación de `active_tx`, DLQ).
//!   4. Ausencia total de filtración de secretos en `DriverError::Failure(_, detail)`.

use nokyma_mongodb::bson::{BsonVal, encode_bson_doc};
use nokymac::frontend::loader;
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VirtualMachine};
use nokymac::semantic::typecheck::TypeChecker;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn host_fs(root: &str) -> Value {
    let cap = nokymac::stdlib::caps::FsCapData::new_sandbox(root).expect("host_fs");
    Value::handle(nokymac::stdlib::caps::NativeHandle::FsCap(
        std::sync::Arc::new(cap),
    ))
}

fn host_net(eps: &[&str]) -> Value {
    let set: std::collections::HashSet<String> = eps.iter().map(|s| s.to_string()).collect();
    Value::handle(nokymac::stdlib::caps::NativeHandle::NetCap(
        std::sync::Arc::new(nokymac::stdlib::caps::NetCapData {
            allowed_endpoints: set,
        }),
    ))
}

fn run_contract(src: &str) -> (String, String) {
    run_contract_with_args(src, vec![])
}

fn run_contract_with_args(src: &str, args: Vec<Value>) -> (String, String) {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "nokyma_p28_conf_run_{}_{}.nk",
        std::process::id(),
        seq
    ));
    std::fs::write(&path, src).expect("write conformance script");
    let (ast, _) = loader::load_program_raw_no_policy(&path).expect("load conformance program");
    let _ = std::fs::remove_file(&path);
    TypeChecker::new()
        .check_program(&ast)
        .expect("typecheck conformance program");
    let mut ir = lower::LoweringContext::new().lower_program(&ast);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main fn");
    let vm_val = VirtualMachine::new(&ir)
        .execute_function(main_fn, args.clone())
        .expect("ref VM conformance run");
    let bc = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    let bc_val = BytecodeVm::new(bc)
        .execute_function("main", args)
        .expect("bytecode VM conformance run");

    let s_vm = format_val(&vm_val);
    let s_bc = format_val(&bc_val);
    assert_eq!(s_vm, s_bc, "VM and Bytecode diverged on driver contract");
    (s_vm, s_bc)
}

fn format_val(v: &Value) -> String {
    match v {
        Value::String(s) => s.as_ref().clone(),
        Value::Int(i) => i.to_string(),
        Value::Bool(b) => b.to_string(),
        other => format!("{other:?}"),
    }
}

fn closed_loopback_addr() -> String {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let addr = l.local_addr().unwrap().to_string();
    drop(l);
    addr
}

fn build_pg_error_packet(sqlstate: &str, message: &str) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.push(b'S');
    payload.extend_from_slice(b"ERROR\0");
    payload.push(b'C');
    payload.extend_from_slice(sqlstate.as_bytes());
    payload.push(0);
    payload.push(b'M');
    payload.extend_from_slice(message.as_bytes());
    payload.push(0);
    payload.push(0);
    let len = (payload.len() + 4) as i32;
    let mut pkt = Vec::with_capacity(payload.len() + 5);
    pkt.push(b'E');
    pkt.extend_from_slice(&len.to_be_bytes());
    pkt.extend_from_slice(&payload);
    pkt
}

fn build_pg_cmd_complete(tag: &str) -> Vec<u8> {
    let mut payload = tag.as_bytes().to_vec();
    payload.push(0);
    let len = (payload.len() + 4) as i32;
    let mut pkt = Vec::with_capacity(payload.len() + 5);
    pkt.push(b'C');
    pkt.extend_from_slice(&len.to_be_bytes());
    pkt.extend_from_slice(&payload);
    pkt
}

fn build_pg_ready(status: u8) -> [u8; 6] {
    [b'Z', 0, 0, 0, 5, status]
}

fn read_pg_startup(stream: &mut std::net::TcpStream) {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf).expect("pg startup len");
    let len = i32::from_be_bytes(len_buf) as usize;
    let mut body = vec![0u8; len - 4];
    stream.read_exact(&mut body).expect("pg startup body");
}

fn read_pg_query(stream: &mut std::net::TcpStream) -> String {
    let mut hdr = [0u8; 5];
    stream.read_exact(&mut hdr).expect("pg msg hdr");
    let len = i32::from_be_bytes(hdr[1..5].try_into().unwrap()) as usize;
    let mut body = vec![0u8; len - 4];
    stream.read_exact(&mut body).expect("pg msg body");
    while body.last() == Some(&0) {
        body.pop();
    }
    String::from_utf8_lossy(&body).to_string()
}

fn write_mongo_op_msg(stream: &mut std::net::TcpStream, fields: &[(String, BsonVal)]) {
    let doc = encode_bson_doc(fields);
    let total_len = (16 + 4 + 1 + doc.len()) as i32;
    let mut wire = Vec::with_capacity(total_len as usize);
    wire.extend_from_slice(&total_len.to_le_bytes());
    wire.extend_from_slice(&1i32.to_le_bytes());
    wire.extend_from_slice(&1i32.to_le_bytes());
    wire.extend_from_slice(&2013i32.to_le_bytes());
    wire.extend_from_slice(&0u32.to_le_bytes());
    wire.push(0x00);
    wire.extend_from_slice(&doc);
    stream.write_all(&wire).expect("write mongo OP_MSG");
    stream.flush().expect("flush mongo OP_MSG");
}

fn read_mongo_op_msg(stream: &mut std::net::TcpStream) {
    let mut hdr = [0u8; 16];
    stream.read_exact(&mut hdr).expect("read mongo hdr");
    let len = i32::from_le_bytes(hdr[0..4].try_into().unwrap()) as usize;
    let mut body = vec![0u8; len - 16];
    stream.read_exact(&mut body).expect("read mongo body");
}

#[test]
fn conformance_01_success_and_negative_domain_results() {
    let dir = std::env::temp_dir().join(format!("nokyma_p28_conf_01_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Mock MongoDB returning ping ok + empty find cursor (served twice: ref VM + bytecode VM).
    let mongo_listener = TcpListener::bind("127.0.0.1:0").expect("bind mock mongo");
    let mongo_addr = mongo_listener.local_addr().unwrap().to_string();
    let mongo_srv = thread::spawn(move || {
        for _ in 0..2 {
            let (mut s, _) = mongo_listener.accept().unwrap();
            read_mongo_op_msg(&mut s); // ping
            write_mongo_op_msg(&mut s, &[("ok".into(), BsonVal::Int32(1))]);
            read_mongo_op_msg(&mut s); // find
            write_mongo_op_msg(
                &mut s,
                &[
                    ("ok".into(), BsonVal::Int32(1)),
                    (
                        "cursor".into(),
                        BsonVal::Doc(vec![("firstBatch".into(), BsonVal::Arr(vec![]))]),
                    ),
                ],
            );
        }
    });

    let src = format!(
        r#"
import "std/result"

fn main(fs: FsCap, net: NetCap) -> String {{
    let exists_missing = match fs_exists_try(fs, "ghost.txt") {{
        Result::Ok(b) => if b {{ "true" }} else {{ "false" }},
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let read_missing = match fs_read_text_try(fs, "ghost.txt") {{
        Result::Ok(_) => "unexpected_ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let q = queue_open(2)
    let empty_lease = match queue_lease_try(q) {{
        Result::Ok(opt) => match opt {{
            Option::None => "none",
            Option::Some(_) => "some"
        }},
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let mc = match mongo_connect_try(net, "{mongo_addr}", "shop") {{
        Result::Ok(c) => c,
        Result::Err(e) => {{ return "mongo_conn:" + error_kind_code(driver_error_kind(e)) }}
    }}
    let mongo_missing = match mongo_find_one_try(mc, "pets", "missing-id") {{
        Result::Ok(opt) => match opt {{
            Option::None => "none",
            Option::Some(_) => "some"
        }},
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    return exists_missing + "|" + read_missing + "|" + empty_lease + "|" + mongo_missing
}}
"#,
        mongo_addr = mongo_addr
    );

    let (out, _) = run_contract_with_args(
        &src,
        vec![host_fs(&dir.to_string_lossy()), host_net(&[&mongo_addr])],
    );
    mongo_srv.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out, "false|not_found|none|none");
}

#[test]
fn conformance_02_credentials_and_permissions() {
    let dir = std::env::temp_dir().join(format!("nokyma_p28_conf_02_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Mock PostgreSQL returning SQLSTATE 28P01 authentication failure (twice: ref VM + bytecode VM).
    let pg_listener = TcpListener::bind("127.0.0.1:0").expect("bind mock pg auth");
    let pg_addr = pg_listener.local_addr().unwrap().to_string();
    let pg_srv = thread::spawn(move || {
        for _ in 0..2 {
            let (mut s, _) = pg_listener.accept().unwrap();
            read_pg_startup(&mut s);
            let err = build_pg_error_packet("28P01", "password authentication failed for user app");
            s.write_all(&err).unwrap();
            s.flush().unwrap();
        }
    });

    // Mock MongoDB rejecting command with auth error (twice: ref VM + bytecode VM).
    let mongo_listener = TcpListener::bind("127.0.0.1:0").expect("bind mock mongo auth");
    let mongo_addr = mongo_listener.local_addr().unwrap().to_string();
    let mongo_srv = thread::spawn(move || {
        for _ in 0..2 {
            let (mut s, _) = mongo_listener.accept().unwrap();
            read_mongo_op_msg(&mut s);
            write_mongo_op_msg(
                &mut s,
                &[
                    ("ok".into(), BsonVal::Int32(0)),
                    (
                        "errmsg".into(),
                        BsonVal::Str("Command ping requires authentication".into()),
                    ),
                ],
            );
        }
    });

    let src = format!(
        r#"
import "std/result"

fn main(rw: FsCap, net_deny: NetCap, email_net: NetCap, pg_net: NetCap, m_net: NetCap) -> String {{
    let ro = fs_readonly(rw)
    let ro_err = match fs_write_text_try(ro, "x.txt", "data") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let trav_err = match fs_read_text_try(ro, "../secret.txt") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let net_err = match tcp_connect_try(net_deny, "127.0.0.1:2") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let email_cap = match email_sandbox_try(email_net, "smtp.local:25", ["allowed.example"], rw) {{
        Result::Ok(c) => c,
        Result::Err(e) => {{ return "email_init:" + error_kind_code(driver_error_kind(e)) }}
    }}
    let email_err = match email_send_try(email_cap, "x@evil.example", "hi", "body") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let pg_auth = match pg_connect_try(pg_net, "{pg_addr}", "app", "s3cr3t_pw_val", "db") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let m_auth = match mongo_connect_try(m_net, "{mongo_addr}", "db") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    return ro_err + "|" + trav_err + "|" + net_err + "|" + email_err + "|" + pg_auth + "|" + m_auth
}}
"#,
        pg_addr = pg_addr,
        mongo_addr = mongo_addr
    );

    let (out, _) = run_contract_with_args(
        &src,
        vec![
            host_fs(&dir.to_string_lossy()),
            host_net(&["127.0.0.1:1"]),
            host_net(&["smtp.local:25"]),
            host_net(&[&pg_addr]),
            host_net(&[&mongo_addr]),
        ],
    );
    pg_srv.join().unwrap();
    mongo_srv.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        out,
        "permission_denied|permission_denied|permission_denied|permission_denied|auth_failed|auth_failed"
    );
}

#[test]
fn conformance_03_unavailable_and_timeout() {
    let closed_addr = closed_loopback_addr();

    // Stall TCP server to confirm Timeout classification.
    let stall_listener = TcpListener::bind("127.0.0.1:0").expect("bind stall http");
    let stall_addr = stall_listener.local_addr().unwrap().to_string();
    let stall_srv = thread::spawn(move || {
        if let Ok((_s, _)) = stall_listener.accept() {
            thread::sleep(Duration::from_millis(600));
        }
    });

    let src = format!(
        r#"
import "std/result"

fn main(net: NetCap) -> String {{
    let tcp_refused = match tcp_connect_try(net, "{closed}") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let pg_refused = match pg_connect_try(net, "{closed}", "u", "p", "d") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let mongo_refused = match mongo_connect_try(net, "{closed}", "d") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let http_refused = match http_get_try(net, "http://{closed}/health") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    return tcp_refused + "|" + pg_refused + "|" + mongo_refused + "|" + http_refused
}}
"#,
        closed = closed_addr
    );

    let (out, _) = run_contract_with_args(&src, vec![host_net(&[&closed_addr, &stall_addr])]);
    assert_eq!(out, "unavailable|unavailable|unavailable|unavailable");

    // Verify timeout path directly via DriverFailure::from_io on a real stalled socket.
    let mut conn = std::net::TcpStream::connect(&stall_addr).expect("connect stall");
    conn.set_read_timeout(Some(Duration::from_millis(120)))
        .unwrap();
    let t0 = Instant::now();
    let mut buf = [0u8; 8];
    let err = conn.read(&mut buf).expect_err("must time out");
    assert!(t0.elapsed() < Duration::from_secs(2));
    let failure = nokymac::stdlib::failure::DriverFailure::from_io("tcp_read_try", &err);
    assert_eq!(failure.kind, nokyma_driver_error::ErrorKind::Timeout);
    drop(conn);
    stall_srv.join().unwrap();
}

#[test]
fn conformance_04_invalid_parameters_and_limits() {
    let dir = std::env::temp_dir().join(format!("nokyma_p28_conf_04_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let src = r#"
import "std/result"

fn main(net: NetCap, fs: FsCap) -> String {
    let q_bad = match queue_open_try(0) {
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }
    let http_bad = match http_get_try(net, "ftp://127.0.0.1:8080/x") {
        Result::Ok(_) => "ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }
    let _ = fs_write_text_try(fs, "ok.txt", "1234")
    let ok_val = match fs_read_text_try(fs, "ok.txt") {
        Result::Ok(s) => s,
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }
    return q_bad + "|" + http_bad + "|" + ok_val
}
"#;

    let (out, _) = run_contract_with_args(
        src,
        vec![
            host_net(&["127.0.0.1:8080"]),
            host_fs(&dir.to_string_lossy()),
        ],
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out, "invalid_input|invalid_input|1234");
}

#[test]
fn conformance_05_transaction_failure_rollback_and_ambiguous_write() {
    // Part A: KV active-tx conflict, explicit rollback, and commit persistence.
    let kv_src = r#"
import "std/result"

fn fail_inside_tx(store: KvStore) -> Result[Bool, DriverError] {
    let tx = kv_begin_try(store)?
    let conflict = match kv_begin_try(store) {
        Result::Ok(_) => false,
        Result::Err(e) => error_kind_code(driver_error_kind(e)) == "conflict"
    }
    assert(conflict, "second concurrent kv_begin_try must return Conflict")
    let _ = kv_rollback_try(tx)?
    return Result::Ok(true)
}

fn main() -> String {
    let s = kv_open()
    let r = match fail_inside_tx(s) {
        Result::Ok(b) => if b { "ok" } else { "bad" },
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }
    let tx2 = match kv_begin_try(s) {
        Result::Ok(t) => t,
        Result::Err(e) => { return error_kind_code(driver_error_kind(e)) }
    }
    let tx2 = kv_tx_put(tx2, "k", "v1")
    let c = match kv_commit_try(tx2) {
        Result::Ok(b) => if b { "committed" } else { "no" },
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }
    return r + "|" + c + "|" + kv_get(s, "k") + "|" + to_string(kv_rollback_count(s)) + "|" + to_string(kv_commit_count(s))
}
"#;
    let (kv_out, _) = run_contract(kv_src);
    assert_eq!(kv_out, "ok|committed|v1|1|1");

    // Part B: Mock PostgreSQL exercising `borrow mut PgTx` + early `?` rollback + AmbiguousWrite on COMMIT disconnect.
    let pg_listener = TcpListener::bind("127.0.0.1:0").expect("bind mock pg tx");
    let pg_addr = pg_listener.local_addr().unwrap().to_string();
    let pg_srv = thread::spawn(move || {
        for _ in 0..2 {
            let (mut s, _) = pg_listener.accept().unwrap();
            read_pg_startup(&mut s);
            s.write_all(&[b'R', 0, 0, 0, 8, 0, 0, 0, 0]).unwrap();
            s.write_all(&build_pg_ready(b'I')).unwrap();
            s.flush().unwrap();

            // Connection flow 1: BEGIN -> UPDATE (ok) -> INSERT (fails) -> ROLLBACK on Drop
            let q1 = read_pg_query(&mut s);
            assert_eq!(q1, "BEGIN");
            s.write_all(&build_pg_cmd_complete("BEGIN")).unwrap();
            s.write_all(&build_pg_ready(b'T')).unwrap();
            s.flush().unwrap();

            let q2 = read_pg_query(&mut s);
            assert!(q2.contains("UPDATE accounts"), "got {q2}");
            s.write_all(&build_pg_cmd_complete("UPDATE 1")).unwrap();
            s.write_all(&build_pg_ready(b'T')).unwrap();
            s.flush().unwrap();

            let q3 = read_pg_query(&mut s);
            assert!(q3.contains("INSERT bad"), "got {q3}");
            s.write_all(&build_pg_error_packet("23505", "duplicate key value"))
                .unwrap();
            s.write_all(&build_pg_ready(b'E')).unwrap();
            s.flush().unwrap();

            let q4 = read_pg_query(&mut s);
            assert_eq!(q4, "ROLLBACK");
            s.write_all(&build_pg_cmd_complete("ROLLBACK")).unwrap();
            s.write_all(&build_pg_ready(b'I')).unwrap();
            s.flush().unwrap();

            // Connection flow 2: BEGIN -> drop socket during COMMIT -> AmbiguousWrite
            let q5 = read_pg_query(&mut s);
            assert_eq!(q5, "BEGIN");
            s.write_all(&build_pg_cmd_complete("BEGIN")).unwrap();
            s.write_all(&build_pg_ready(b'T')).unwrap();
            s.flush().unwrap();

            let q6 = read_pg_query(&mut s);
            assert_eq!(q6, "COMMIT");
            let _ = s.shutdown(std::net::Shutdown::Both);
            drop(s);
        }
    });

    let pg_src = format!(
        r#"
import "std/result"

fn run_aborted_tx(pg: borrow PgCap) -> Result[Int, DriverError] {{
    let tx = pg_begin_try(pg)?
    let _ = pg_tx_exec_try(tx, "UPDATE accounts SET bal = 10", [])?
    let _ = pg_tx_exec_try(tx, "INSERT bad VALUES (1)", [])?
    let _ = pg_commit_try(tx)?
    return Result::Ok(1)
}}

fn run_ambiguous_commit(pg: borrow PgCap) -> Result[Bool, DriverError] {{
    let tx = pg_begin_try(pg)?
    return pg_commit_try(tx)
}}

fn main(net: NetCap) -> String {{
    let pg = match pg_connect_try(net, "{pg_addr}", "app", "pw", "db") {{
        Result::Ok(c) => c,
        Result::Err(e) => {{ return "conn:" + error_kind_code(driver_error_kind(e)) }}
    }}
    let aborted_kind = match run_aborted_tx(pg) {{
        Result::Ok(_) => "unexpected_ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    let ambig_kind = match run_ambiguous_commit(pg) {{
        Result::Ok(_) => "unexpected_ok",
        Result::Err(e) => error_kind_code(driver_error_kind(e))
    }}
    return aborted_kind + "|" + ambig_kind
}}
"#,
        pg_addr = pg_addr
    );

    let (pg_out, _) = run_contract_with_args(&pg_src, vec![host_net(&[&pg_addr])]);
    pg_srv.join().unwrap();
    assert_eq!(pg_out, "conflict|ambiguous_write");
}

#[test]
fn conformance_06_queue_ack_nack_requeue_and_dlq() {
    let src = r#"
import "std/result"

fn main() -> String {
    let q = match queue_open_try(2) {
        Result::Ok(c) => c,
        Result::Err(e) => { return error_kind_code(driver_error_kind(e)) }
    }
    let _ = queue_push_try(q, "job-1")
    let _ = queue_push_try(q, "job-poison")

    // Lease job-1, nack (requeue), lease job-poison, nack (requeue), lease job-1, ack, lease job-poison, nack (DLQ).
    let m1 = match queue_lease_try(q) {
        Result::Ok(Option::Some(m)) => m,
        _ => { return "fail_lease_1" }
    }
    let _ = queue_nack_try(m1)

    let m2 = match queue_lease_try(q) {
        Result::Ok(Option::Some(m)) => m,
        _ => { return "fail_lease_2" }
    }
    let _ = queue_nack_try(m2)

    let m3 = match queue_lease_try(q) {
        Result::Ok(Option::Some(m)) => m,
        _ => { return "fail_lease_3" }
    }
    let body3 = queue_msg_body(m3)
    let _ = queue_ack_try(m3)

    let m4 = match queue_lease_try(q) {
        Result::Ok(Option::Some(m)) => m,
        _ => { return "fail_lease_4" }
    }
    let _ = queue_nack_try(m4)

    return body3 + "|" + to_string(queue_acked_count(q)) + "|" + to_string(queue_requeued_count(q)) + "|" + to_string(queue_dlq_len(q)) + "|" + to_string(queue_len(q))
}
"#;
    let (out, _) = run_contract(src);
    assert_eq!(out, "job-1|1|2|1|0");
}

#[test]
fn conformance_07_driver_errors_never_leak_secrets() {
    let closed_addr = closed_loopback_addr();
    let secret_pw = "SUPER_SECRET_PASSWORD_9876";
    let secret_tok = "eyJhbGciOiJIUzI1NiJ9.TOP_SECRET_JWT.SIG";

    let src = format!(
        r#"
import "std/result"

fn main(net: NetCap) -> String {{
    let pg_detail = match pg_connect_try(net, "{closed}", "admin", "{secret_pw}", "app") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => driver_error_detail(e)
    }}
    let mongo_detail = match mongo_connect_try(net, "mongodb://admin:{secret_pw}@{closed}/app", "app") {{
        Result::Ok(_) => "ok",
        Result::Err(e) => driver_error_detail(e)
    }}
    let d1 = driver_error_detail(DriverError::Failure(ErrorKind::AuthFailed, "pg"))
    return pg_detail + "||" + mongo_detail + "||" + d1
}}
"#,
        closed = closed_addr,
        secret_pw = secret_pw
    );
    let auth_ep = format!("user:{secret_pw}@{closed_addr}");
    let (out, _) = run_contract_with_args(&src, vec![host_net(&[&closed_addr, &auth_ep])]);
    assert!(!out.contains(secret_pw), "secret password leaked: {out}");

    let f = nokymac::stdlib::failure::DriverFailure::new(
        nokyma_driver_error::ErrorKind::AuthFailed,
        "http_get_try",
        format!(
            "Authorization: Bearer {secret_tok} password={secret_pw} mongodb://u:{secret_pw}@db:27017/a"
        ),
    );
    assert!(
        !f.detail().contains(secret_tok),
        "JWT leaked: {}",
        f.detail()
    );
    assert!(!f.detail().contains(secret_pw), "pw leaked: {}", f.detail());
}
