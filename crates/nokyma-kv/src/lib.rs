//! # `nokyma-kv` — Almacén Transaccional en Memoria con `unique KvTx` y Snapshots

use nokyma_json::{JsonVal, escape_json_str, parse_json_str};
use nokyma_sec::FsCapData;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct KvState {
    pub data: BTreeMap<String, String>,
    pub active_tx: bool,
    pub commits: usize,
    pub rollbacks: usize,
}

#[derive(Clone)]
pub struct KvStoreHandle(pub Arc<Mutex<KvState>>);

impl KvStoreHandle {
    pub fn open() -> Self {
        Self(Arc::new(Mutex::new(KvState::default())))
    }

    pub fn begin(&self) -> Result<KvTxHandle, String> {
        let mut guard = self.0.lock().unwrap();
        if guard.active_tx {
            return Err("kv_begin: ya existe una transacción activa sobre este KvStore".into());
        }
        guard.active_tx = true;
        drop(guard);
        Ok(KvTxHandle(Arc::new(Mutex::new(KvTxInner {
            store: Arc::clone(&self.0),
            staged_puts: BTreeMap::new(),
            staged_deletes: HashSet::new(),
            finalized: false,
        }))))
    }

    pub fn save_snapshot(&self, cap: &FsCapData, rel_path: &str) -> Result<bool, String> {
        if cap.read_only {
            return Err("Violación FsCap: snapshot requiere capacidad de escritura".into());
        }
        let target = cap.resolve_confined(rel_path, true)?;
        let guard = self.0.lock().unwrap();
        let parts: Vec<String> = guard
            .data
            .iter()
            .map(|(k, v)| format!("{}:{}", escape_json_str(k), escape_json_str(v)))
            .collect();
        let json = format!("{{{}}}", parts.join(","));
        fs::write(&target, json.as_bytes())
            .map(|_| true)
            .map_err(|e| format!("Error guardando snapshot: {}", e))
    }

    pub fn load_snapshot(cap: &FsCapData, rel_path: &str) -> Result<Self, String> {
        let target = cap.resolve_confined(rel_path, false)?;
        let raw =
            fs::read_to_string(&target).map_err(|e| format!("Error leyendo snapshot: {}", e))?;
        match parse_json_str(&raw) {
            Ok(JsonVal::Obj(map)) => {
                let mut st = KvState::default();
                for (k, v) in map {
                    if let JsonVal::Str(sv) = v {
                        st.data.insert(k, sv);
                    }
                }
                Ok(Self(Arc::new(Mutex::new(st))))
            }
            _ => Err("Snapshot KvStore corrupto: no es un objeto JSON válido".into()),
        }
    }
}

pub struct KvTxInner {
    pub store: Arc<Mutex<KvState>>,
    pub staged_puts: BTreeMap<String, String>,
    pub staged_deletes: HashSet<String>,
    pub finalized: bool,
}

impl Drop for KvTxInner {
    fn drop(&mut self) {
        if !self.finalized {
            self.finalized = true;
            if let Ok(mut st) = self.store.lock() {
                st.active_tx = false;
                st.rollbacks += 1;
            }
        }
    }
}

#[derive(Clone)]
pub struct KvTxHandle(pub Arc<Mutex<KvTxInner>>);
