pub use nokyma_kv::{KvState, KvStoreHandle, KvTxHandle, KvTxInner};

use super::caps::{FsCapData, NativeHandle};
use crate::runtime::vm::Value;

fn borrow_store<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a KvStoreHandle, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::KvStore(s)) => Ok(s),
        _ => Err(format!("{}: se esperaba KvStore", fn_name)),
    }
}

fn take_tx(val: Value, fn_name: &str) -> Result<KvTxHandle, String> {
    match val.as_handle() {
        Some(NativeHandle::KvTx(tx)) => Ok(tx.clone()),
        _ => Err(format!("{}: se esperaba unique KvTx", fn_name)),
    }
}

fn borrow_fs<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a FsCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::FsCap(c)) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba FsCap", fn_name)),
    }
}

pub fn try_call_kv(func_name: &str, mut args: Vec<Value>) -> Option<Result<Value, String>> {
    match func_name {
        "kv_open" => Some(Ok(Value::handle(NativeHandle::KvStore(
            KvStoreHandle::open(),
        )))),
        "kv_get" => Some(match (borrow_store(args.first(), "kv_get"), args.get(1)) {
            (Ok(store), Some(Value::String(key))) => {
                let guard = store
                    .0
                    .lock()
                    .map_err(|_| "Mutex KvStore envenenado".to_string());
                guard.map(|g| {
                    Value::from_string(g.data.get(key.as_str()).cloned().unwrap_or_default())
                })
            }
            (Err(e), _) => Err(e),
            _ => Err("kv_get espera (KvStore, String)".into()),
        }),
        "kv_has" => Some(match (borrow_store(args.first(), "kv_has"), args.get(1)) {
            (Ok(store), Some(Value::String(key))) => store
                .0
                .lock()
                .map_err(|_| "Mutex KvStore envenenado".to_string())
                .map(|guard| Value::Bool(guard.data.contains_key(key.as_str()))),
            (Err(e), _) => Err(e),
            _ => Err("kv_has espera (KvStore, String)".into()),
        }),
        "kv_len" => Some(borrow_store(args.first(), "kv_len").and_then(|s| {
            s.0.lock()
                .map_err(|_| "Mutex KvStore envenenado".to_string())
                .map(|guard| Value::Int(guard.data.len() as i64))
        })),
        "kv_commit_count" => Some(borrow_store(args.first(), "kv_commit_count").and_then(|s| {
            s.0.lock()
                .map_err(|_| "Mutex KvStore envenenado".to_string())
                .map(|guard| Value::Int(guard.commits as i64))
        })),
        "kv_rollback_count" => Some(borrow_store(args.first(), "kv_rollback_count").and_then(
            |s| {
                s.0.lock()
                    .map_err(|_| "Mutex KvStore envenenado".to_string())
                    .map(|guard| Value::Int(guard.rollbacks as i64))
            },
        )),
        "kv_begin" => Some(
            borrow_store(args.first(), "kv_begin")
                .and_then(|s| s.begin())
                .map(|tx| Value::handle(NativeHandle::KvTx(tx))),
        ),
        "kv_tx_put" => Some({
            if args.len() != 3 {
                return Some(Err("kv_tx_put espera (unique KvTx, String, String)".into()));
            }
            let val = match args.pop() {
                Some(Value::String(v)) => v.as_ref().clone(),
                _ => return Some(Err("kv_tx_put: valor debe ser String".into())),
            };
            let key = match args.pop() {
                Some(Value::String(k)) => k.as_ref().clone(),
                _ => return Some(Err("kv_tx_put: clave debe ser String".into())),
            };
            let tx = match take_tx(args.pop().unwrap(), "kv_tx_put") {
                Ok(t) => t,
                Err(e) => return Some(Err(e)),
            };
            {
                let mut inner = match tx.0.lock() {
                    Ok(g) => g,
                    Err(_) => return Some(Err("Mutex KvTx envenenado".into())),
                };
                if inner.finalized {
                    return Some(Err("kv_tx_put: la transacción ya fue finalizada".into()));
                }
                inner.staged_deletes.remove(&key);
                inner.staged_puts.insert(key, val);
            }
            Ok(Value::handle(NativeHandle::KvTx(tx)))
        }),
        "kv_tx_delete" => Some({
            if args.len() != 2 {
                return Some(Err("kv_tx_delete espera (unique KvTx, String)".into()));
            }
            let key = match args.pop() {
                Some(Value::String(k)) => k.as_ref().clone(),
                _ => return Some(Err("kv_tx_delete: clave debe ser String".into())),
            };
            let tx = match take_tx(args.pop().unwrap(), "kv_tx_delete") {
                Ok(t) => t,
                Err(e) => return Some(Err(e)),
            };
            {
                let mut inner = match tx.0.lock() {
                    Ok(g) => g,
                    Err(_) => return Some(Err("Mutex KvTx envenenado".into())),
                };
                if inner.finalized {
                    return Some(Err("kv_tx_delete: la transacción ya fue finalizada".into()));
                }
                inner.staged_puts.remove(&key);
                inner.staged_deletes.insert(key);
            }
            Ok(Value::handle(NativeHandle::KvTx(tx)))
        }),
        "kv_commit" => Some({
            if args.len() != 1 {
                return Some(Err("kv_commit espera (unique KvTx)".into()));
            }
            let tx = match take_tx(args.pop().unwrap(), "kv_commit") {
                Ok(t) => t,
                Err(e) => return Some(Err(e)),
            };
            let mut inner = match tx.0.lock() {
                Ok(g) => g,
                Err(_) => return Some(Err("Mutex KvTx envenenado".into())),
            };
            if inner.finalized {
                return Some(Err("kv_commit: la transacción ya fue finalizada".into()));
            }
            inner.finalized = true;
            let mut store_guard = match inner.store.lock() {
                Ok(g) => g,
                Err(_) => return Some(Err("Mutex KvStore envenenado".into())),
            };
            for del_k in &inner.staged_deletes {
                store_guard.data.remove(del_k);
            }
            for (k, v) in &inner.staged_puts {
                store_guard.data.insert(k.clone(), v.clone());
            }
            store_guard.active_tx = false;
            store_guard.commits += 1;
            Ok(Value::Bool(true))
        }),
        "kv_rollback" => Some({
            if args.len() != 1 {
                return Some(Err("kv_rollback espera (unique KvTx)".into()));
            }
            let tx = match take_tx(args.pop().unwrap(), "kv_rollback") {
                Ok(t) => t,
                Err(e) => return Some(Err(e)),
            };
            let mut inner = match tx.0.lock() {
                Ok(g) => g,
                Err(_) => return Some(Err("Mutex KvTx envenenado".into())),
            };
            if !inner.finalized {
                inner.finalized = true;
                let mut store_guard = match inner.store.lock() {
                    Ok(g) => g,
                    Err(_) => return Some(Err("Mutex KvStore envenenado".into())),
                };
                store_guard.active_tx = false;
                store_guard.rollbacks += 1;
            }
            Ok(Value::Bool(true))
        }),
        "kv_save_snapshot" => Some({
            let store = match borrow_store(args.first(), "kv_save_snapshot") {
                Ok(s) => s,
                Err(e) => return Some(Err(e)),
            };
            let cap = match borrow_fs(args.get(1), "kv_save_snapshot") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match args.get(2) {
                Some(Value::String(rel_path)) => {
                    store.save_snapshot(cap, rel_path).map(Value::Bool)
                }
                _ => Err("kv_save_snapshot espera (KvStore, FsCap, String)".into()),
            }
        }),
        "kv_load_snapshot" => Some({
            let cap = match borrow_fs(args.first(), "kv_load_snapshot") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match args.get(1) {
                Some(Value::String(rel_path)) => KvStoreHandle::load_snapshot(cap, rel_path)
                    .map(|s| Value::handle(NativeHandle::KvStore(s))),
                _ => Err("kv_load_snapshot espera (FsCap, String)".into()),
            }
        }),
        "kv_begin_try"
        | "kv_commit_try"
        | "kv_rollback_try"
        | "kv_save_snapshot_try"
        | "kv_load_snapshot_try" => {
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let base = func_name.strip_suffix("_try").unwrap();
            let outcome = match try_call_kv(base, args) {
                Some(Ok(v)) => Ok(v),
                Some(Err(e)) => Err(DriverFailure::from_message(func_name, &e)),
                None => Err(DriverFailure::new(
                    ErrorKind::Internal,
                    func_name,
                    "missing base kv handler",
                )),
            };
            Some(Ok(into_result_value(outcome)))
        }
        _ => None,
    }
}
