pub use nokyma_queue::{QueueCapHandle, QueueMsgHandle, QueueMsgInner, QueueState, QueuedItem};

use super::caps::NativeHandle;
use crate::runtime::vm::Value;

fn borrow_queue<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a QueueCapHandle, String> {
    match val {
        Some(Value::Handle(NativeHandle::QueueCap(q))) => Ok(q),
        _ => Err(format!("{}: se esperaba QueueCap", fn_name)),
    }
}

fn borrow_msg<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a QueueMsgHandle, String> {
    match val {
        Some(Value::Handle(NativeHandle::QueueMsg(m))) => Ok(m),
        _ => Err(format!("{}: se esperaba QueueMsg", fn_name)),
    }
}

fn take_msg(val: Value, fn_name: &str) -> Result<QueueMsgHandle, String> {
    match val {
        Value::Handle(NativeHandle::QueueMsg(m)) => Ok(m),
        _ => Err(format!("{}: se esperaba unique QueueMsg", fn_name)),
    }
}

pub fn try_call_queue(func_name: &str, mut args: Vec<Value>) -> Option<Result<Value, String>> {
    match func_name {
        "queue_open" => Some(match args.first() {
            Some(Value::Int(max_att)) if *max_att > 0 => Ok(Value::Handle(NativeHandle::QueueCap(
                QueueCapHandle::open(*max_att as u32),
            ))),
            _ => Err("queue_open espera (Int > 0) como max_attempts".into()),
        }),
        "queue_push" => Some(
            match (borrow_queue(args.first(), "queue_push"), args.get(1)) {
                (Ok(q), Some(Value::String(payload))) => {
                    q.push(payload.clone());
                    Ok(Value::Bool(true))
                }
                (Err(e), _) => Err(e),
                _ => Err("queue_push espera (QueueCap, String)".into()),
            },
        ),
        "queue_lease" => Some(match borrow_queue(args.first(), "queue_lease") {
            Ok(q) => match q.lease() {
                Some(msg) => Ok(Value::Enum {
                    enum_name: "QueueLease".into(),
                    variant: "QueueItem".into(),
                    args: vec![Value::Handle(NativeHandle::QueueMsg(msg))],
                }),
                None => Ok(Value::Enum {
                    enum_name: "QueueLease".into(),
                    variant: "QueueEmpty".into(),
                    args: vec![],
                }),
            },
            Err(e) => Err(e),
        }),
        "queue_msg_body" => Some(borrow_msg(args.first(), "queue_msg_body").and_then(|m| {
            let guard = m.0.lock().unwrap();
            guard
                .item
                .as_ref()
                .map(|it| Value::String(it.body.clone()))
                .ok_or_else(|| "QueueMsg ya consumido".into())
        })),
        "queue_msg_attempts" => Some(borrow_msg(args.first(), "queue_msg_attempts").and_then(
            |m| {
                let guard = m.0.lock().unwrap();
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
            let mut inner = msg.0.lock().unwrap();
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
            let mut inner = msg.0.lock().unwrap();
            inner.reject_into_queue();
            Ok(Value::Bool(true))
        }),
        "queue_len" => Some(borrow_queue(args.first(), "queue_len").map(|q| {
            let guard = q.0.lock().unwrap();
            Value::Int(guard.ready.len() as i64)
        })),
        "queue_dlq_len" => Some(borrow_queue(args.first(), "queue_dlq_len").map(|q| {
            let guard = q.0.lock().unwrap();
            Value::Int(guard.dlq.len() as i64)
        })),
        "queue_acked_count" => Some(borrow_queue(args.first(), "queue_acked_count").map(|q| {
            let guard = q.0.lock().unwrap();
            Value::Int(guard.acked as i64)
        })),
        "queue_requeued_count" => {
            Some(borrow_queue(args.first(), "queue_requeued_count").map(|q| {
                let guard = q.0.lock().unwrap();
                Value::Int(guard.requeued as i64)
            }))
        }
        _ => None,
    }
}
