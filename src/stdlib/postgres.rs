pub use nokyma_postgres::{PgCapData, PgTxHandle, PgTxInner, PgTxState, scram, wire};

use super::caps::{NativeHandle, NetCapData};
use super::json::JsonVal;
use crate::runtime::vm::Value;
use std::sync::Arc;

fn borrow_net<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a NetCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::NetCap(c)) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba NetCap", fn_name)),
    }
}

fn borrow_pg<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a PgCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::PgCap(c)) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba PgCap", fn_name)),
    }
}

fn take_pg_tx(val: Value, fn_name: &str) -> Result<PgTxHandle, String> {
    match val.as_handle() {
        Some(NativeHandle::PgTx(tx)) => Ok(tx.clone()),
        _ => Err(format!("{}: se esperaba unique PgTx", fn_name)),
    }
}

fn extract_string_list(val: Option<&Value>, fn_name: &str) -> Result<Vec<String>, String> {
    match val {
        Some(Value::List(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                match item {
                    Value::String(s) => out.push(s.as_ref().clone()),
                    other => {
                        return Err(format!(
                            "{}: todos los parámetros SQL deben ser String, encontrado {:?}",
                            fn_name, other
                        ));
                    }
                }
            }
            Ok(out)
        }
        _ => Err(format!(
            "{}: se esperaba List[String] para parámetros SQL",
            fn_name
        )),
    }
}

pub fn try_call_postgres(func_name: &str, mut args: Vec<Value>) -> Option<Result<Value, String>> {
    match func_name {
        "pg_connect" => Some({
            let net = match borrow_net(args.first(), "pg_connect") {
                Ok(n) => n,
                Err(e) => return Some(Err(e)),
            };
            match (args.get(1), args.get(2), args.get(3), args.get(4)) {
                (
                    Some(Value::String(endpoint)),
                    Some(Value::String(user)),
                    Some(Value::String(password)),
                    Some(Value::String(database)),
                ) => {
                    if !net.allows(endpoint) {
                        return Some(Err(format!(
                            "Violación NetCap en pg_connect: endpoint PostgreSQL '{}' no autorizado",
                            endpoint
                        )));
                    }
                    PgCapData::connect_pooled(
                        endpoint.as_ref().clone(),
                        user.as_ref().clone(),
                        password.as_ref().clone(),
                        database.as_ref().clone(),
                    )
                    .map(|cap| Value::handle(NativeHandle::PgCap(Arc::new(cap))))
                }
                _ => Err("pg_connect espera (NetCap, String, String, String, String)".into()),
            }
        }),
        "pg_pool_stats" => Some({
            let pg = match borrow_pg(args.first(), "pg_pool_stats") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            let st = pg.pool_stats();
            let mut m = crate::runtime::vm::new_fast_map_with_capacity(3);
            m.insert("idle".to_string(), Value::Int(st.idle as i64));
            m.insert("max_conns".to_string(), Value::Int(st.max_conns as i64));
            m.insert(
                "total_checkouts".to_string(),
                Value::Int(st.total_checkouts as i64),
            );
            Ok(Value::map(m))
        }),
        "pg_exec" => Some({
            let pg = match borrow_pg(args.first(), "pg_exec") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            let sql = match args.get(1) {
                Some(Value::String(s)) => s,
                _ => return Some(Err("pg_exec espera SQL String en arg 2".into())),
            };
            let params = match extract_string_list(args.get(2), "pg_exec") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            pg.exec_pooled(sql, &params).map(|n| Value::Int(n as i64))
        }),
        "pg_query_json" => Some({
            let pg = match borrow_pg(args.first(), "pg_query_json") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            let sql = match args.get(1) {
                Some(Value::String(s)) => s,
                _ => return Some(Err("pg_query_json espera SQL String en arg 2".into())),
            };
            let params = match extract_string_list(args.get(2), "pg_query_json") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            pg.query_rows_pooled(sql, &params)
                .map(|rows| Value::from_string(JsonVal::Arr(rows).to_canonical_string()))
        }),
        "pg_query_doc" => Some({
            let pg = match borrow_pg(args.first(), "pg_query_doc") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            let sql = match args.get(1) {
                Some(Value::String(s)) => s,
                _ => return Some(Err("pg_query_doc espera SQL String en arg 2".into())),
            };
            let params = match extract_string_list(args.get(2), "pg_query_doc") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            pg.query_rows_pooled(sql, &params).map(|rows| {
                Value::handle(NativeHandle::JsonDoc(Arc::new(
                    crate::runtime::vm::TrackedJsonDoc::new(JsonVal::Arr(rows).into()),
                )))
            })
        }),
        "pg_begin" => Some({
            let pg = match borrow_pg(args.first(), "pg_begin") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            pg.begin_tx()
                .map(|tx| Value::handle(NativeHandle::PgTx(tx)))
        }),
        "pg_tx_exec" => Some({
            if args.len() != 3 {
                return Some(Err(
                    "pg_tx_exec espera (unique PgTx, String, List[String])".into()
                ));
            }
            let params = match extract_string_list(args.get(2), "pg_tx_exec") {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            args.pop();
            let sql = match args.pop() {
                Some(Value::String(s)) => s,
                _ => return Some(Err("pg_tx_exec: sql debe ser String".into())),
            };
            let tx = match take_pg_tx(args.pop().unwrap(), "pg_tx_exec") {
                Ok(t) => t,
                Err(e) => return Some(Err(e)),
            };
            {
                let mut guard = tx.0.lock().unwrap();
                if !guard.can_execute() {
                    return Some(Err(format!(
                        "pg_tx_exec: PgTx no ejecutable en estado {:?}",
                        guard.state
                    )));
                }
                let res = {
                    let conn = guard
                        .conn
                        .as_mut()
                        .expect("can_execute guarantees a connection");
                    if params.is_empty() {
                        conn.simple_exec(&sql).map_err(|e| e.to_string())
                    } else {
                        conn.query_params(&sql, &params)
                            .map(|(n, _)| n)
                            .map_err(|e| e.to_string())
                    }
                };
                guard.sync_state_from_connection();
                if let Err(e) = res {
                    return Some(Err(e));
                }
            }
            Ok(Value::handle(NativeHandle::PgTx(tx)))
        }),
        "pg_tx_query_json" | "pg_tx_query_doc" => Some({
            let tx_ref = match args.first().and_then(Value::as_handle) {
                Some(NativeHandle::PgTx(t)) => t.clone(),
                _ => {
                    return Some(Err(format!(
                        "{} espera (borrow PgTx, String, List[String])",
                        func_name
                    )));
                }
            };
            let sql = match args.get(1) {
                Some(Value::String(s)) => s,
                _ => return Some(Err(format!("{}: sql debe ser String", func_name))),
            };
            let params = match extract_string_list(args.get(2), func_name) {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };
            let mut guard = tx_ref.0.lock().unwrap();
            if !guard.can_execute() {
                return Some(Err(format!(
                    "{}: PgTx no ejecutable en estado {:?}",
                    func_name, guard.state
                )));
            }
            let result = guard
                .conn
                .as_mut()
                .expect("can_execute guarantees a connection")
                .query_params(sql, &params)
                .map_err(|e| e.to_string());
            guard.sync_state_from_connection();
            result.map(|(_, rows)| {
                if func_name == "pg_tx_query_doc" {
                    Value::handle(NativeHandle::JsonDoc(Arc::new(
                        crate::runtime::vm::TrackedJsonDoc::new(JsonVal::Arr(rows).into()),
                    )))
                } else {
                    Value::from_string(JsonVal::Arr(rows).to_canonical_string())
                }
            })
        }),
        "pg_commit" => Some({
            if args.len() != 1 {
                return Some(Err("pg_commit espera (unique PgTx)".into()));
            }
            let tx = match take_pg_tx(args.pop().unwrap(), "pg_commit") {
                Ok(t) => t,
                Err(e) => return Some(Err(e)),
            };
            let mut guard = tx.0.lock().unwrap();
            if guard.state != PgTxState::Active {
                return Some(Err(format!(
                    "pg_commit: PgTx no confirmable en estado {:?}",
                    guard.state
                )));
            }
            guard.state = PgTxState::Finalized;
            let mut conn = match guard.conn.take() {
                Some(c) => c,
                None => return Some(Err("PgTx sin conexión".into())),
            };
            match conn.simple_exec("COMMIT") {
                Ok(_) => {
                    if conn.transaction_status() == Some(wire::ReadyForQueryStatus::Idle) {
                        guard.return_to_pool(conn);
                        Ok(Value::enum_val(
                            "PgCommitResult",
                            "Ok",
                            vec![Value::Bool(true)],
                        ))
                    } else {
                        Ok(Value::enum_val(
                            "PgCommitResult",
                            "Err",
                            vec![Value::str("PostgreSQL: COMMIT no confirmó estado Idle")],
                        ))
                    }
                }
                Err(e) => {
                    // A server-confirmed aborted transaction can be rolled back safely.
                    // A missing ReadyForQuery leaves the outcome uncertain: discard it.
                    if conn.transaction_status()
                        == Some(wire::ReadyForQueryStatus::FailedTransaction)
                        && conn.simple_exec("ROLLBACK").is_ok()
                        && conn.transaction_status() == Some(wire::ReadyForQueryStatus::Idle)
                    {
                        guard.return_to_pool(conn);
                    }
                    Ok(Value::enum_val(
                        "PgCommitResult",
                        "Err",
                        vec![Value::from_string(e.to_string())],
                    ))
                }
            }
        }),
        "pg_rollback" => Some({
            if args.len() != 1 {
                return Some(Err("pg_rollback espera (unique PgTx)".into()));
            }
            let tx = match take_pg_tx(args.pop().unwrap(), "pg_rollback") {
                Ok(t) => t,
                Err(e) => return Some(Err(e)),
            };
            let mut guard = tx.0.lock().unwrap();
            if !guard.can_rollback() {
                return Some(Err(format!(
                    "pg_rollback: PgTx no reversible en estado {:?}",
                    guard.state
                )));
            }
            guard.state = PgTxState::Finalized;
            let mut conn = guard
                .conn
                .take()
                .expect("can_rollback guarantees a connection");
            let rolled_back = conn.simple_exec("ROLLBACK").is_ok()
                && conn.transaction_status() == Some(wire::ReadyForQueryStatus::Idle);
            if rolled_back {
                guard.return_to_pool(conn);
            }
            Ok(Value::Bool(rolled_back))
        }),
        "pg_connect_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let net = match borrow_net(args.first(), "pg_connect_try") {
                Ok(n) => n,
                Err(e) => {
                    return Some(Ok(into_result_value(Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "pg_connect_try",
                        e,
                    )))));
                }
            };
            let res = match (args.get(1), args.get(2), args.get(3), args.get(4)) {
                (
                    Some(Value::String(endpoint)),
                    Some(Value::String(user)),
                    Some(Value::String(password)),
                    Some(Value::String(database)),
                ) => {
                    if !net.allows(endpoint) {
                        Err(DriverFailure::new(
                            ErrorKind::PermissionDenied,
                            "pg_connect_try",
                            format!("endpoint '{}' not in NetCap allowlist", endpoint),
                        ))
                    } else {
                        PgCapData::connect_pooled(
                            endpoint.as_ref().clone(),
                            user.as_ref().clone(),
                            password.as_ref().clone(),
                            database.as_ref().clone(),
                        )
                        .map(|cap| Value::handle(NativeHandle::PgCap(Arc::new(cap))))
                        .map_err(|e| {
                            DriverFailure::new(
                                nokyma_postgres::classify_pg_connect_err(&e),
                                "pg_connect_try",
                                e,
                            )
                        })
                    }
                }
                _ => Err(DriverFailure::new(
                    ErrorKind::InvalidInput,
                    "pg_connect_try",
                    "expects (NetCap, String, String, String, String)",
                )),
            };
            Ok(into_result_value(res))
        }),
        "pg_exec_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let pg = borrow_pg(args.first(), "pg_exec_try")
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, "pg_exec_try", e))?;
                let sql = match args.get(1) {
                    Some(Value::String(s)) => s,
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            "pg_exec_try",
                            "SQL must be String",
                        ));
                    }
                };
                let params = extract_string_list(args.get(2), "pg_exec_try")
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, "pg_exec_try", e))?;
                pg.exec_pooled_typed(sql, &params)
                    .map(|n| Value::Int(n as i64))
                    .map_err(|e| DriverFailure::from_driver_error("pg_exec_try", &e))
            })();
            Ok(into_result_value(res))
        }),
        "pg_query_json_try" | "pg_query_doc_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let pg = borrow_pg(args.first(), func_name)
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, func_name, e))?;
                let sql = match args.get(1) {
                    Some(Value::String(s)) => s,
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            func_name,
                            "SQL must be String",
                        ));
                    }
                };
                let params = extract_string_list(args.get(2), func_name)
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, func_name, e))?;
                pg.query_rows_pooled_typed(sql, &params)
                    .map(|rows| {
                        if func_name == "pg_query_doc_try" {
                            Value::handle(NativeHandle::JsonDoc(Arc::new(
                                crate::runtime::vm::TrackedJsonDoc::new(JsonVal::Arr(rows).into()),
                            )))
                        } else {
                            Value::from_string(JsonVal::Arr(rows).to_canonical_string())
                        }
                    })
                    .map_err(|e| DriverFailure::from_driver_error(func_name, &e))
            })();
            Ok(into_result_value(res))
        }),
        "pg_begin_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let pg = borrow_pg(args.first(), "pg_begin_try")
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, "pg_begin_try", e))?;
                pg.begin_tx_typed()
                    .map(|tx| Value::handle(NativeHandle::PgTx(tx)))
                    .map_err(|e| DriverFailure::from_driver_error("pg_begin_try", &e))
            })();
            Ok(into_result_value(res))
        }),
        "pg_tx_exec_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let tx_ref = match args.first().and_then(Value::as_handle) {
                    Some(NativeHandle::PgTx(t)) => t.clone(),
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            "pg_tx_exec_try",
                            "expects (borrow mut PgTx, String, List[String])",
                        ));
                    }
                };
                let sql = match args.get(1) {
                    Some(Value::String(s)) => s.clone(),
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            "pg_tx_exec_try",
                            "SQL must be String",
                        ));
                    }
                };
                let params = extract_string_list(args.get(2), "pg_tx_exec_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "pg_tx_exec_try", e)
                })?;
                let mut guard = tx_ref.0.lock().map_err(|_| {
                    DriverFailure::new(ErrorKind::Internal, "pg_tx_exec_try", "PgTx mutex poisoned")
                })?;
                if !guard.can_execute() {
                    return Err(DriverFailure::new(
                        ErrorKind::Conflict,
                        "pg_tx_exec_try",
                        format!("PgTx not executable in state {:?}", guard.state),
                    ));
                }
                let exec_res = {
                    let conn = guard
                        .conn
                        .as_mut()
                        .expect("can_execute guarantees a connection");
                    if params.is_empty() {
                        conn.simple_exec(&sql)
                    } else {
                        conn.query_params(&sql, &params).map(|(n, _)| n)
                    }
                };
                guard.sync_state_from_connection();
                exec_res
                    .map(|n| Value::Int(n as i64))
                    .map_err(|e| DriverFailure::from_driver_error("pg_tx_exec_try", &e))
            })();
            Ok(into_result_value(res))
        }),
        "pg_tx_query_json_try" | "pg_tx_query_doc_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let tx_ref = match args.first().and_then(Value::as_handle) {
                    Some(NativeHandle::PgTx(t)) => t.clone(),
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            func_name,
                            "expects (borrow mut PgTx, String, List[String])",
                        ));
                    }
                };
                let sql = match args.get(1) {
                    Some(Value::String(s)) => s.clone(),
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            func_name,
                            "SQL must be String",
                        ));
                    }
                };
                let params = extract_string_list(args.get(2), func_name)
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, func_name, e))?;
                let mut guard = tx_ref.0.lock().map_err(|_| {
                    DriverFailure::new(ErrorKind::Internal, func_name, "PgTx mutex poisoned")
                })?;
                if !guard.can_execute() {
                    return Err(DriverFailure::new(
                        ErrorKind::Conflict,
                        func_name,
                        format!("PgTx not executable in state {:?}", guard.state),
                    ));
                }
                let q_res = guard
                    .conn
                    .as_mut()
                    .expect("can_execute guarantees a connection")
                    .query_params(&sql, &params);
                guard.sync_state_from_connection();
                q_res
                    .map(|(_, rows)| {
                        if func_name == "pg_tx_query_doc_try" {
                            Value::handle(NativeHandle::JsonDoc(Arc::new(
                                crate::runtime::vm::TrackedJsonDoc::new(JsonVal::Arr(rows).into()),
                            )))
                        } else {
                            Value::from_string(JsonVal::Arr(rows).to_canonical_string())
                        }
                    })
                    .map_err(|e| DriverFailure::from_driver_error(func_name, &e))
            })();
            Ok(into_result_value(res))
        }),
        "pg_commit_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                if args.len() != 1 {
                    return Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "pg_commit_try",
                        "expects (unique PgTx)",
                    ));
                }
                let tx = take_pg_tx(args.pop().unwrap(), "pg_commit_try")
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, "pg_commit_try", e))?;
                let mut guard = tx.0.lock().map_err(|_| {
                    DriverFailure::new(ErrorKind::Internal, "pg_commit_try", "PgTx mutex poisoned")
                })?;
                if guard.state != PgTxState::Active {
                    return Err(DriverFailure::new(
                        ErrorKind::Conflict,
                        "pg_commit_try",
                        format!("PgTx cannot commit in state {:?}", guard.state),
                    ));
                }
                guard.state = PgTxState::Finalized;
                let mut conn = match guard.conn.take() {
                    Some(c) => c,
                    None => {
                        return Err(DriverFailure::new(
                            ErrorKind::Conflict,
                            "pg_commit_try",
                            "PgTx has no active connection",
                        ));
                    }
                };
                match conn.simple_exec("COMMIT") {
                    Ok(_) => {
                        if conn.transaction_status() == Some(wire::ReadyForQueryStatus::Idle) {
                            guard.return_to_pool(conn);
                            Ok(Value::Bool(true))
                        } else {
                            Err(DriverFailure::new(
                                ErrorKind::AmbiguousWrite,
                                "pg_commit_try",
                                "COMMIT did not confirm Idle transaction state",
                            ))
                        }
                    }
                    Err(e) => {
                        if conn.transaction_status()
                            == Some(wire::ReadyForQueryStatus::FailedTransaction)
                            && conn.simple_exec("ROLLBACK").is_ok()
                            && conn.transaction_status() == Some(wire::ReadyForQueryStatus::Idle)
                        {
                            guard.return_to_pool(conn);
                            return Err(DriverFailure::from_driver_error("pg_commit_try", &e));
                        }
                        // Missing ReadyForQuery or transport loss during COMMIT leaves outcome uncertain.
                        let kind = if conn.transaction_status().is_none() || e.is_post_send() {
                            ErrorKind::AmbiguousWrite
                        } else {
                            e.kind
                        };
                        Err(DriverFailure::new(kind, "pg_commit_try", e.to_string()))
                    }
                }
            })();
            Ok(into_result_value(res))
        }),
        "pg_rollback_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                if args.len() != 1 {
                    return Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "pg_rollback_try",
                        "expects (unique PgTx)",
                    ));
                }
                let tx = take_pg_tx(args.pop().unwrap(), "pg_rollback_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "pg_rollback_try", e)
                })?;
                let mut guard = tx.0.lock().map_err(|_| {
                    DriverFailure::new(
                        ErrorKind::Internal,
                        "pg_rollback_try",
                        "PgTx mutex poisoned",
                    )
                })?;
                if !guard.can_rollback() {
                    return Err(DriverFailure::new(
                        ErrorKind::Conflict,
                        "pg_rollback_try",
                        format!("PgTx cannot rollback in state {:?}", guard.state),
                    ));
                }
                guard.state = PgTxState::Finalized;
                let mut conn = guard
                    .conn
                    .take()
                    .expect("can_rollback guarantees a connection");
                match conn.simple_exec("ROLLBACK") {
                    Ok(_) if conn.transaction_status() == Some(wire::ReadyForQueryStatus::Idle) => {
                        guard.return_to_pool(conn);
                        Ok(Value::Bool(true))
                    }
                    Ok(_) => Err(DriverFailure::new(
                        ErrorKind::AmbiguousWrite,
                        "pg_rollback_try",
                        "ROLLBACK did not confirm Idle transaction state",
                    )),
                    Err(e) => Err(DriverFailure::from_driver_error("pg_rollback_try", &e)),
                }
            })();
            Ok(into_result_value(res))
        }),
        _ => None,
    }
}
