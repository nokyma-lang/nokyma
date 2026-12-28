pub use nokyma_queue::{QueueCapHandle, QueueMsgHandle, QueueMsgInner, QueueState, QueuedItem};

use super::caps::NativeHandle;
use crate::runtime::vm::Value;

fn borrow_queue<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a QueueCapHandle, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::QueueCap(q)) => Ok(q),
        _ => Err(format!("{}: se esperaba QueueCap", fn_name)),
    }
}

fn borrow_msg<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a QueueMsgHandle, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::QueueMsg(m)) => Ok(m),
        _ => Err(format!("{}: se esperaba QueueMsg", fn_name)),
    }
}

fn take_msg(val: Value, fn_name: &str) -> Result<QueueMsgHandle, String> {
    match val.as_handle() {
        Some(NativeHandle::QueueMsg(m)) => Ok(m.clone()),
        _ => Err(format!("{}: se esperaba unique QueueMsg", fn_name)),
    }
}

pub fn try_call_queue(func_name: &str, mut args: Vec<Value>) -> Option<Result<Value, String>> {
    match func_name {
        "queue_open" => Some(match args.first() {
            Some(Value::Int(max_att)) if *max_att > 0 => Ok(Value::handle(NativeHandle::QueueCap(
                QueueCapHandle::open(*max_att as u32),
            ))),
            _ => Err("queue_open espera (Int > 0) como max_attempts".into()),
        }),
        "queue_open_durable" => Some(
            match (
                args.first().and_then(Value::as_handle),
                args.get(1),
                args.get(2),
            ) {
                (
                    Some(NativeHandle::FsCap(fs_cap)),
                    Some(Value::String(rel_path)),
                    Some(Value::Int(max_att)),
                ) if *max_att > 0 => match fs_cap.resolve_confined(rel_path, true) {
                    Ok(full_path) => QueueCapHandle::open_durable(full_path, *max_att as u32)
                        .map(|q| Value::handle(NativeHandle::QueueCap(q))),
                    Err(e) => Err(e),
                },
                _ => Err("queue_open_durable espera (FsCap, String, Int > 0)".into()),
            },
        ),
        "queue_open_pg" => Some(
            match (
                args.first().and_then(Value::as_handle),
                args.get(1),
                args.get(2),
            ) {
                (
                    Some(NativeHandle::PgCap(pg)),
                    Some(Value::String(topic)),
                    Some(Value::Int(max_att)),
                ) if *max_att > 0 => QueueCapHandle::open_pg(pg.clone(), topic, *max_att as u32)
                    .map(|q| Value::handle(NativeHandle::QueueCap(q))),
                _ => Err("queue_open_pg espera (PgCap, String, Int > 0)".into()),
            },
        ),
        "queue_push" => Some(
            match (borrow_queue(args.first(), "queue_push"), args.get(1)) {
                (Ok(q), Some(Value::String(payload))) => {
                    q.push(payload.as_ref().clone());
                    Ok(Value::Bool(true))
                }
                (Err(e), _) => Err(e),
                _ => Err("queue_push espera (QueueCap, String)".into()),
            },
        ),
        "queue_push_idempotent" => Some(
            match (
                borrow_queue(args.first(), "queue_push_idempotent"),
                args.get(1),
                args.get(2),
                args.get(3),
            ) {
                (
                    Ok(q),
                    Some(Value::String(payload)),
                    Some(Value::String(idem_key)),
                    Some(Value::String(traceparent)),
                ) => q
                    .push_with_meta(
                        payload.as_ref().clone(),
                        Some(idem_key.as_ref().clone()),
                        Some(traceparent.as_ref().clone()),
                    )
                    .map(Value::Bool),
                (Err(e), _, _, _) => Err(e),
                _ => Err("queue_push_idempotent espera (QueueCap, String, String, String)".into()),
            },
        ),
        "queue_lease" => Some(match borrow_queue(args.first(), "queue_lease") {
            Ok(q) => match q.lease() {
                Some(msg) => Ok(Value::enum_val(
                    "QueueLease",
                    "QueueItem",
                    vec![Value::handle(NativeHandle::QueueMsg(msg))],
                )),
                None => Ok(Value::enum_val("QueueLease", "QueueEmpty", vec![])),
            },
            Err(e) => Err(e),
        }),
        "queue_msg_body" => Some(borrow_msg(args.first(), "queue_msg_body").and_then(|m| {
            let guard =
                m.0.lock()
                    .map_err(|_| "Mutex QueueMsg envenenado".to_string())?;
            guard
                .item
                .as_ref()
                .map(|it| Value::from_string(it.body.clone()))
                .ok_or_else(|| "QueueMsg ya consumido".into())
        })),
        "queue_msg_traceparent" => Some(
            borrow_msg(args.first(), "queue_msg_traceparent").and_then(|m| {
                let guard =
                    m.0.lock()
                        .map_err(|_| "Mutex QueueMsg envenenado".to_string())?;
                guard
                    .item
                    .as_ref()
                    .map(|it| Value::from_string(it.traceparent.clone().unwrap_or_default()))
                    .ok_or_else(|| "QueueMsg ya consumido".into())
            }),
        ),
        "queue_msg_idempotency_key" => Some(
            borrow_msg(args.first(), "queue_msg_idempotency_key").and_then(|m| {
                let guard =
                    m.0.lock()
                        .map_err(|_| "Mutex QueueMsg envenenado".to_string())?;
                guard
                    .item
                    .as_ref()
                    .map(|it| Value::from_string(it.idempotency_key.clone().unwrap_or_default()))
                    .ok_or_else(|| "QueueMsg ya consumido".into())
            }),
        ),
        "queue_msg_attempts" => Some(borrow_msg(args.first(), "queue_msg_attempts").and_then(
            |m| {
                let guard =
                    m.0.lock()
                        .map_err(|_| "Mutex QueueMsg envenenado".to_string())?;
                guard
                    .item
                    .as_ref()
                    .map(|it| Value::Int(it.attempts as i64))
                    .ok_or_else(|| "QueueMsg ya consumido".into())
            },
        )),
        "queue_ack" => Some({
            if args.len() != 1 {
                return Some(Err("queue_ack espera (unique QueueMsg)".into()));
            }
            let msg = match take_msg(args.pop().unwrap(), "queue_ack") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            let mut inner = match msg.0.lock() {
                Ok(g) => g,
                Err(_) => return Some(Err("Mutex QueueMsg envenenado".into())),
            };
            inner.ack().map(|_| Value::Bool(true))
        }),
        "queue_nack" => Some({
            if args.len() != 1 {
                return Some(Err("queue_nack espera (unique QueueMsg)".into()));
            }
            let msg = match take_msg(args.pop().unwrap(), "queue_nack") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            let mut inner = match msg.0.lock() {
                Ok(g) => g,
                Err(_) => return Some(Err("Mutex QueueMsg envenenado".into())),
            };
            inner.reject_into_queue();
            Ok(Value::Bool(true))
        }),
        "queue_len" => {
            Some(borrow_queue(args.first(), "queue_len").map(|q| Value::Int(q.ready_len() as i64)))
        }
        "queue_dlq_len" => Some(
            borrow_queue(args.first(), "queue_dlq_len").map(|q| Value::Int(q.dlq_len() as i64)),
        ),
        "queue_acked_count" => Some(borrow_queue(args.first(), "queue_acked_count").and_then(
            |q| {
                q.0.lock()
                    .map_err(|_| "Mutex QueueCap envenenado".to_string())
                    .map(|guard| Value::Int(guard.acked as i64))
            },
        )),
        "queue_requeued_count" => Some(
            borrow_queue(args.first(), "queue_requeued_count").and_then(|q| {
                q.0.lock()
                    .map_err(|_| "Mutex QueueCap envenenado".to_string())
                    .map(|guard| Value::Int(guard.requeued as i64))
            }),
        ),
        "queue_lease_try" => {
            use super::failure::{
                DriverFailure, ErrorKind, into_result_value, option_none, option_some,
            };
            let outcome = match borrow_queue(args.first(), "queue_lease_try") {
                Ok(q) => match q.lease() {
                    Some(msg) => Ok(option_some(Value::handle(NativeHandle::QueueMsg(msg)))),
                    None => Ok(option_none()),
                },
                Err(e) => Err(DriverFailure::new(
                    ErrorKind::InvalidInput,
                    "queue_lease_try",
                    e,
                )),
            };
            Some(Ok(into_result_value(outcome)))
        }
        "queue_open_try" | "queue_push_try" | "queue_ack_try" | "queue_nack_try" => {
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let base = func_name.strip_suffix("_try").unwrap();
            let outcome = match try_call_queue(base, args) {
                Some(Ok(v)) => Ok(v),
                Some(Err(e)) => Err(DriverFailure::from_message(func_name, &e)),
                None => Err(DriverFailure::new(
                    ErrorKind::Internal,
                    func_name,
                    "missing base queue handler",
                )),
            };
            Some(Ok(into_result_value(outcome)))
        }
        _ => None,
    }
}
