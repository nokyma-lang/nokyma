//! # `nokyma-queue` — Cola Multi-Agente Durable y Distribuida con `unique QueueMsg`,
//! Claves de Idempotencia, Dead-Letter Queue Persistente y W3C `traceparent`
//!
//! Soporta 3 modos detrás de la misma semántica lineal `unique QueueMsg`:
//! 1. **En memoria** (`QueueCapHandle::open`): ultrarrápida para tests y workers locales.
//! 2. **Durable en disco** (`QueueCapHandle::open_durable`): snapshot atómico JSON (rename + temp)
//!    que sobrevive reinicios y comparte estado entre procesos con DLQ e idempotencia persistentes.
//! 3. **Distribuida en PostgreSQL** (`QueueCapHandle::open_pg`): tablas transaccionales
//!    `nokyma_queue_messages` y `nokyma_queue_dlq` con `FOR UPDATE SKIP LOCKED`, `NOTIFY`,
//!    deduplicación por `idempotency_key` y propagación W3C `traceparent`.
//!
//! Si un agente consumidor aborta o retorna sin invocar `ack()`, el `Drop` de [`QueueMsgInner`]
//! reencola automáticamente el mensaje o lo deriva a la `dlq` al alcanzar `max_attempts`.

use nokyma_json::{JsonVal, parse_json_str};
use nokyma_postgres::PgCapData;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn lock_path_for(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".lock");
    PathBuf::from(os)
}

fn acquire_durable_lock(path: &Path) -> Result<File, String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Error creando directorio '{}': {}", parent.display(), e))?;
    }
    let lpath = lock_path_for(path);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lpath)
        .map_err(|e| format!("Error abriendo lockfile '{}': {}", lpath.display(), e))?;
    file.lock()
        .map_err(|e| format!("Error bloqueando lockfile '{}': {}", lpath.display(), e))?;
    Ok(file)
}

#[derive(Clone, Debug)]
pub struct QueuedItem {
    pub id: u64,
    pub body: String,
    pub attempts: u32,
    pub idempotency_key: Option<String>,
    pub traceparent: Option<String>,
}

pub struct PgQueueBackend {
    pub pg: Arc<PgCapData>,
    pub topic: String,
}

pub struct QueueState {
    pub ready: VecDeque<QueuedItem>,
    pub dlq: Vec<QueuedItem>,
    pub max_attempts: u32,
    pub acked: usize,
    pub requeued: usize,
    pub next_id: u64,
    pub seen_idempotency: HashSet<String>,
    pub durable_path: Option<PathBuf>,
    pub pg_backend: Option<PgQueueBackend>,
}

impl QueueState {
    fn reload_from_disk_locked(&mut self) {
        let Some(ref path) = self.durable_path else {
            return;
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        let Ok(JsonVal::Obj(map)) = parse_json_str(&raw) else {
            return;
        };
        if let Some(JsonVal::Num(n)) = map.get("acked") {
            self.acked = *n as usize;
        }
        if let Some(JsonVal::Num(n)) = map.get("requeued") {
            self.requeued = *n as usize;
        }
        if let Some(JsonVal::Num(n)) = map.get("next_id") {
            self.next_id = (*n as u64).max(1);
        }
        self.ready.clear();
        if let Some(JsonVal::Arr(arr)) = map.get("ready") {
            for v in arr {
                if let Some(it) = item_from_json(v) {
                    self.ready.push_back(it);
                }
            }
        }
        self.dlq.clear();
        if let Some(JsonVal::Arr(arr)) = map.get("dlq") {
            for v in arr {
                if let Some(it) = item_from_json(v) {
                    self.dlq.push(it);
                }
            }
        }
        self.seen_idempotency.clear();
        if let Some(JsonVal::Arr(arr)) = map.get("seen_idempotency") {
            for v in arr {
                if let JsonVal::Str(s) = v {
                    self.seen_idempotency.insert(s.clone());
                }
            }
        }
    }

    fn persist_if_durable(&self) {
        let Some(ref path) = self.durable_path else {
            return;
        };
        let mut root = BTreeMap::new();
        root.insert("acked".into(), JsonVal::Num(self.acked as f64));
        root.insert(
            "dlq".into(),
            JsonVal::Arr(self.dlq.iter().map(item_to_json).collect()),
        );
        root.insert(
            "max_attempts".into(),
            JsonVal::Num(self.max_attempts as f64),
        );
        root.insert("next_id".into(), JsonVal::Num(self.next_id as f64));
        root.insert(
            "ready".into(),
            JsonVal::Arr(self.ready.iter().map(item_to_json).collect()),
        );
        root.insert("requeued".into(), JsonVal::Num(self.requeued as f64));
        let mut seen_sorted: Vec<String> = self.seen_idempotency.iter().cloned().collect();
        seen_sorted.sort();
        root.insert(
            "seen_idempotency".into(),
            JsonVal::Arr(seen_sorted.into_iter().map(JsonVal::Str).collect()),
        );
        let serialized = JsonVal::Obj(root).to_canonical_string();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(format!(".{}.{}.tmp", std::process::id(), seq));
        let tmp = PathBuf::from(tmp_os);
        if fs::write(&tmp, serialized).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

fn item_to_json(it: &QueuedItem) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert("attempts".into(), JsonVal::Num(it.attempts as f64));
    m.insert("body".into(), JsonVal::Str(it.body.clone()));
    m.insert("id".into(), JsonVal::Num(it.id as f64));
    if let Some(ref k) = it.idempotency_key {
        m.insert("idempotency_key".into(), JsonVal::Str(k.clone()));
    }
    if let Some(ref tp) = it.traceparent {
        m.insert("traceparent".into(), JsonVal::Str(tp.clone()));
    }
    JsonVal::Obj(m)
}

fn item_from_json(v: &JsonVal) -> Option<QueuedItem> {
    let JsonVal::Obj(m) = v else { return None };
    let body = match m.get("body") {
        Some(JsonVal::Str(s)) => s.clone(),
        _ => return None,
    };
    let attempts = match m.get("attempts") {
        Some(JsonVal::Num(n)) => *n as u32,
        _ => 0,
    };
    let id = match m.get("id") {
        Some(JsonVal::Num(n)) => *n as u64,
        _ => 0,
    };
    let idempotency_key = match m.get("idempotency_key") {
        Some(JsonVal::Str(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };
    let traceparent = match m.get("traceparent") {
        Some(JsonVal::Str(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };
    Some(QueuedItem {
        id,
        body,
        attempts,
        idempotency_key,
        traceparent,
    })
}

fn sanitize_topic(topic: &str) -> String {
    let cleaned: String = topic
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "default".into()
    } else {
        cleaned
    }
}

#[derive(Clone)]
pub struct QueueCapHandle(pub Arc<Mutex<QueueState>>);

impl QueueCapHandle {
    pub fn open(max_attempts: u32) -> Self {
        Self(Arc::new(Mutex::new(QueueState {
            ready: VecDeque::new(),
            dlq: Vec::new(),
            max_attempts: max_attempts.max(1),
            acked: 0,
            requeued: 0,
            next_id: 1,
            seen_idempotency: HashSet::new(),
            durable_path: None,
            pg_backend: None,
        })))
    }

    /// Abre o restaura una cola durable respaldada por disco (snapshot atómico + lock POSIX + DLQ persistente).
    pub fn open_durable(path: PathBuf, max_attempts: u32) -> Result<Self, String> {
        let _lock = acquire_durable_lock(&path)?;
        let mut state = QueueState {
            ready: VecDeque::new(),
            dlq: Vec::new(),
            max_attempts: max_attempts.max(1),
            acked: 0,
            requeued: 0,
            next_id: 1,
            seen_idempotency: HashSet::new(),
            durable_path: Some(path.clone()),
            pg_backend: None,
        };
        if path.exists() {
            state.reload_from_disk_locked();
        } else {
            state.persist_if_durable();
        }
        Ok(Self(Arc::new(Mutex::new(state))))
    }

    /// Abre una cola durable distribuida sobre PostgreSQL (`FOR UPDATE SKIP LOCKED` + `NOTIFY` + DLQ persistente).
    pub fn open_pg(pg: Arc<PgCapData>, topic: &str, max_attempts: u32) -> Result<Self, String> {
        let clean_topic = sanitize_topic(topic);
        pg.exec_pooled_typed(
            "CREATE TABLE IF NOT EXISTS nokyma_queue_messages (
                id BIGSERIAL PRIMARY KEY,
                topic TEXT NOT NULL,
                body TEXT NOT NULL,
                attempts INT NOT NULL DEFAULT 0,
                idempotency_key TEXT,
                traceparent TEXT,
                status TEXT NOT NULL DEFAULT 'ready',
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                UNIQUE (topic, idempotency_key)
            )",
            &[],
        )
        .map_err(|e| e.to_string())?;
        pg.exec_pooled_typed(
            "CREATE TABLE IF NOT EXISTS nokyma_queue_dlq (
                id BIGSERIAL PRIMARY KEY,
                topic TEXT NOT NULL,
                body TEXT NOT NULL,
                attempts INT NOT NULL,
                idempotency_key TEXT,
                traceparent TEXT,
                failed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
            )",
            &[],
        )
        .map_err(|e| e.to_string())?;

        Ok(Self(Arc::new(Mutex::new(QueueState {
            ready: VecDeque::new(),
            dlq: Vec::new(),
            max_attempts: max_attempts.max(1),
            acked: 0,
            requeued: 0,
            next_id: 1,
            seen_idempotency: HashSet::new(),
            durable_path: None,
            pg_backend: Some(PgQueueBackend {
                pg,
                topic: clean_topic,
            }),
        }))))
    }

    pub fn push(&self, body: String) {
        let _ = self.push_with_meta(body, None, None);
    }

    /// Encola un mensaje con `idempotency_key` opcional (deduplicado) y W3C `traceparent`.
    /// Retorna `Ok(true)` si se encoló o `Ok(false)` si la clave de idempotencia ya existía.
    pub fn push_with_meta(
        &self,
        body: String,
        idempotency_key: Option<String>,
        traceparent: Option<String>,
    ) -> Result<bool, String> {
        let mut guard = self.0.lock().unwrap();
        let norm_idem = idempotency_key.filter(|s| !s.is_empty());
        let norm_tp = traceparent.filter(|s| !s.is_empty());

        if let Some(ref pg_b) = guard.pg_backend {
            let affected = if let Some(ref idem) = norm_idem {
                pg_b.pg
                    .exec_pooled_typed(
                        "INSERT INTO nokyma_queue_messages (topic, body, idempotency_key, traceparent) VALUES ($1, $2, $3, $4) ON CONFLICT (topic, idempotency_key) DO NOTHING",
                        &[
                            pg_b.topic.clone(),
                            body.clone(),
                            idem.clone(),
                            norm_tp.clone().unwrap_or_default(),
                        ],
                    )
                    .map_err(|e| e.to_string())?
            } else {
                pg_b.pg
                    .exec_pooled_typed(
                        "INSERT INTO nokyma_queue_messages (topic, body, traceparent) VALUES ($1, $2, $3)",
                        &[
                            pg_b.topic.clone(),
                            body.clone(),
                            norm_tp.clone().unwrap_or_default(),
                        ],
                    )
                    .map_err(|e| e.to_string())?
            };
            if affected > 0 {
                let notify_sql = format!("NOTIFY nokyma_queue_{}", pg_b.topic);
                let _ = pg_b.pg.exec_pooled_typed(&notify_sql, &[]);
                return Ok(true);
            }
            return Ok(false);
        }

        let _durable_lock = match guard.durable_path.clone() {
            Some(ref p) => {
                let lock = acquire_durable_lock(p)?;
                guard.reload_from_disk_locked();
                Some(lock)
            }
            None => None,
        };

        if let Some(ref idem) = norm_idem {
            if guard.seen_idempotency.contains(idem) {
                return Ok(false);
            }
            guard.seen_idempotency.insert(idem.clone());
        }
        let id = guard.next_id;
        guard.next_id += 1;
        guard.ready.push_back(QueuedItem {
            id,
            body,
            attempts: 0,
            idempotency_key: norm_idem,
            traceparent: norm_tp,
        });
        guard.persist_if_durable();
        Ok(true)
    }

    pub fn lease(&self) -> Option<QueueMsgHandle> {
        let mut guard = self.0.lock().unwrap();
        if let Some(ref pg_b) = guard.pg_backend {
            let rows = pg_b
                .pg
                .query_rows_pooled_typed(
                    "UPDATE nokyma_queue_messages SET status = 'leased', attempts = attempts + 1
                     WHERE id = (
                         SELECT id FROM nokyma_queue_messages
                         WHERE topic = $1 AND status = 'ready'
                         ORDER BY id ASC
                         FOR UPDATE SKIP LOCKED
                         LIMIT 1
                     )
                     RETURNING id, body, attempts, COALESCE(idempotency_key, '') AS idempotency_key, COALESCE(traceparent, '') AS traceparent",
                    std::slice::from_ref(&pg_b.topic),
                )
                .ok()?;
            let JsonVal::Obj(row) = rows.into_iter().next()? else {
                return None;
            };
            let get_str = |k: &str| match row.get(k) {
                Some(JsonVal::Str(s)) => s.clone(),
                Some(JsonVal::Num(n)) => (*n as i64).to_string(),
                _ => String::new(),
            };
            let id = get_str("id").parse::<u64>().unwrap_or(0);
            let body = get_str("body");
            let attempts = get_str("attempts").parse::<u32>().unwrap_or(1);
            let idem = Some(get_str("idempotency_key")).filter(|s| !s.is_empty());
            let tp = Some(get_str("traceparent")).filter(|s| !s.is_empty());
            let q_arc = Arc::clone(&self.0);
            drop(guard);
            return Some(QueueMsgHandle(Arc::new(Mutex::new(QueueMsgInner {
                queue: q_arc,
                item: Some(QueuedItem {
                    id,
                    body,
                    attempts,
                    idempotency_key: idem,
                    traceparent: tp,
                }),
                settled: false,
            }))));
        }

        let _durable_lock = match guard.durable_path.clone() {
            Some(ref p) => {
                let lock = acquire_durable_lock(p).ok()?;
                guard.reload_from_disk_locked();
                Some(lock)
            }
            None => None,
        };

        guard.ready.pop_front().map(|mut item| {
            item.attempts += 1;
            guard.persist_if_durable();
            let q_arc = Arc::clone(&self.0);
            drop(guard);
            QueueMsgHandle(Arc::new(Mutex::new(QueueMsgInner {
                queue: q_arc,
                item: Some(item),
                settled: false,
            })))
        })
    }

    pub fn ready_len(&self) -> usize {
        let mut guard = self.0.lock().unwrap();
        if let Some(ref pg_b) = guard.pg_backend
            && let Ok(rows) = pg_b.pg.query_rows_pooled_typed(
                "SELECT COUNT(*) AS cnt FROM nokyma_queue_messages WHERE topic = $1 AND status = 'ready'",
                std::slice::from_ref(&pg_b.topic),
            )
            && let Some(JsonVal::Obj(m)) = rows.first()
        {
            return match m.get("cnt") {
                Some(JsonVal::Num(n)) => *n as usize,
                Some(JsonVal::Str(s)) => s.parse::<usize>().unwrap_or(0),
                _ => 0,
            };
        }
        if let Some(p) = guard.durable_path.clone()
            && let Ok(_lock) = acquire_durable_lock(&p)
        {
            guard.reload_from_disk_locked();
        }
        guard.ready.len()
    }

    pub fn dlq_len(&self) -> usize {
        let mut guard = self.0.lock().unwrap();
        if let Some(ref pg_b) = guard.pg_backend
            && let Ok(rows) = pg_b.pg.query_rows_pooled_typed(
                "SELECT COUNT(*) AS cnt FROM nokyma_queue_dlq WHERE topic = $1",
                std::slice::from_ref(&pg_b.topic),
            )
            && let Some(JsonVal::Obj(m)) = rows.first()
        {
            return match m.get("cnt") {
                Some(JsonVal::Num(n)) => *n as usize,
                Some(JsonVal::Str(s)) => s.parse::<usize>().unwrap_or(0),
                _ => 0,
            };
        }
        if let Some(p) = guard.durable_path.clone()
            && let Ok(_lock) = acquire_durable_lock(&p)
        {
            guard.reload_from_disk_locked();
        }
        guard.dlq.len()
    }
}

pub struct QueueMsgInner {
    pub queue: Arc<Mutex<QueueState>>,
    pub item: Option<QueuedItem>,
    pub settled: bool,
}

impl QueueMsgInner {
    pub fn reject_into_queue(&mut self) {
        if !self.settled {
            self.settled = true;
            if let Some(item) = self.item.take()
                && let Ok(mut q) = self.queue.lock()
            {
                let pg_pair = q
                    .pg_backend
                    .as_ref()
                    .map(|b| (Arc::clone(&b.pg), b.topic.clone()));
                if let Some((pg, topic)) = pg_pair {
                    let id_str = item.id.to_string();
                    if item.attempts >= q.max_attempts {
                        let _ = pg.exec_pooled_typed(
                            "INSERT INTO nokyma_queue_dlq (topic, body, attempts, idempotency_key, traceparent) VALUES ($1, $2, $3, $4, $5)",
                            &[
                                topic,
                                item.body.clone(),
                                item.attempts.to_string(),
                                item.idempotency_key.clone().unwrap_or_default(),
                                item.traceparent.clone().unwrap_or_default(),
                            ],
                        );
                        let _ = pg.exec_pooled_typed(
                            "DELETE FROM nokyma_queue_messages WHERE id = $1",
                            &[id_str],
                        );
                    } else {
                        q.requeued += 1;
                        let _ = pg.exec_pooled_typed(
                            "UPDATE nokyma_queue_messages SET status = 'ready' WHERE id = $1",
                            &[id_str],
                        );
                    }
                    return;
                }
                let _durable_lock = q.durable_path.clone().and_then(|p| {
                    let lock = acquire_durable_lock(&p).ok()?;
                    q.reload_from_disk_locked();
                    Some(lock)
                });
                if item.attempts >= q.max_attempts {
                    q.dlq.push(item);
                } else {
                    q.requeued += 1;
                    q.ready.push_back(item);
                }
                q.persist_if_durable();
            }
        }
    }

    pub fn ack(&mut self) -> Result<(), String> {
        if self.settled {
            return Err("queue_ack: el mensaje ya fue confirmado".into());
        }
        self.settled = true;
        let item = self.item.take();
        let mut q = self.queue.lock().unwrap();
        if let Some(ref pg_b) = q.pg_backend {
            if let Some(it) = item {
                pg_b.pg
                    .exec_pooled_typed(
                        "DELETE FROM nokyma_queue_messages WHERE id = $1",
                        &[it.id.to_string()],
                    )
                    .map_err(|e| e.to_string())?;
            }
            q.acked += 1;
            return Ok(());
        }
        let _durable_lock = match q.durable_path.clone() {
            Some(ref p) => {
                let lock = acquire_durable_lock(p)?;
                q.reload_from_disk_locked();
                Some(lock)
            }
            None => None,
        };
        q.acked += 1;
        q.persist_if_durable();
        Ok(())
    }
}

impl Drop for QueueMsgInner {
    fn drop(&mut self) {
        self.reject_into_queue();
    }
}

#[derive(Clone)]
pub struct QueueMsgHandle(pub Arc<Mutex<QueueMsgInner>>);
