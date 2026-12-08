//! # `nokyma-mongodb` — Driver Binario MongoDB `OP_MSG` + `BSON` con Pool de Sockets
//!
//! Diseñado para proyecciones de lectura CQRS idempotentes (`upsert_doc`, `find_one`, `find_all`, `delete_one`)
//! y ejecución asíncrona en hilos de fondo.

pub mod bson;

use bson::{decode_bson_doc, encode_bson_doc, json_to_bson, BsonVal};
use nokyma_json::{parse_json_str, JsonVal};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

static MONGO_REQ_ID: AtomicI32 = AtomicI32::new(1);
const OP_MSG_CODE: i32 = 2013;
const MAX_IDLE_STREAMS: usize = 8;

/// Configuración de transporte y pool para `MongoCapData` (TLS + timeouts explícitos).
#[derive(Debug, Clone)]
pub struct MongoConfig {
    pub max_idle_streams: usize,
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub write_timeout_ms: u64,
    pub tls: bool,
    pub ca_file: Option<String>,
}

impl Default for MongoConfig {
    fn default() -> Self {
        Self {
            max_idle_streams: MAX_IDLE_STREAMS,
            connect_timeout_ms: 5_000,
            read_timeout_ms: 10_000,
            write_timeout_ms: 10_000,
            tls: false,
            ca_file: None,
        }
    }
}

enum MongoStream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Read for MongoStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            MongoStream::Plain(s) => s.read(buf),
            MongoStream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for MongoStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            MongoStream::Plain(s) => s.write(buf),
            MongoStream::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            MongoStream::Plain(s) => s.flush(),
            MongoStream::Tls(s) => s.flush(),
        }
    }
}

fn extract_host(endpoint: &str) -> String {
    if let Some(rest) = endpoint.strip_prefix('[') {
        if let Some((host, _)) = rest.split_once(']') {
            return host.to_string();
        }
    }
    match endpoint.rsplit_once(':') {
        Some((host, _port)) => host.to_string(),
        None => endpoint.to_string(),
    }
}

fn build_mongo_tls_config(ca_file: Option<&str>) -> Result<Arc<rustls::ClientConfig>, String> {
    let mut root_store = rustls::RootCertStore::empty();
    if let Some(ca_path) = ca_file {
        let pem_bytes = std::fs::read(ca_path)
            .map_err(|e| format!("MongoDB TLS: fallo leyendo CA '{}': {}", ca_path, e))?;
        let mut cursor = std::io::Cursor::new(pem_bytes);
        let certs: Vec<_> = rustls_pemfile::certs(&mut cursor)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("MongoDB TLS: PEM inválido en '{}': {}", ca_path, e))?;
        if certs.is_empty() {
            return Err(format!(
                "MongoDB TLS: no se encontraron certificados PEM en '{}'",
                ca_path
            ));
        }
        let (added, _) = root_store.add_parsable_certificates(certs);
        if added == 0 {
            return Err(format!(
                "MongoDB TLS: ningún certificado raíz válido en '{}'",
                ca_path
            ));
        }
    } else {
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }

    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("MongoDB TLS: error de configuración: {}", e))?
        .with_root_certificates(root_store)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

fn connect_tcp_with_timeout(
    endpoint: &str,
    connect_timeout: Duration,
    read_timeout: Duration,
    write_timeout: Duration,
) -> Result<TcpStream, String> {
    let addrs: Vec<_> = endpoint
        .to_socket_addrs()
        .map_err(|e| format!("MongoDB: error resolviendo '{}': {}", endpoint, e))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("MongoDB: sin direcciones para '{}'", endpoint));
    }
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, connect_timeout) {
            Ok(stream) => {
                let _ = stream.set_read_timeout(Some(read_timeout));
                let _ = stream.set_write_timeout(Some(write_timeout));
                return Ok(stream);
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(format!(
        "MongoDB: error conectando a '{}': {}",
        endpoint,
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "timeout".into())
    ))
}

/// Capacidad de acceso a MongoDB (`MongoCap`) confinada por `NetCap` con pool reutilizable (TCP o TLS).
#[derive(Clone)]
pub struct MongoCapData {
    pub endpoint: String,
    pub database: String,
    cfg: MongoConfig,
    pool: Arc<Mutex<Vec<MongoStream>>>,
}

impl MongoCapData {
    pub fn connect_pooled(endpoint: String, database: String) -> Result<Self, String> {
        Self::connect_with_config(endpoint, database, MongoConfig::default())
    }

    /// Conecta y crea un pool con configuración explícita de TLS y timeouts.
    pub fn connect_with_config(
        endpoint: String,
        database: String,
        cfg: MongoConfig,
    ) -> Result<Self, String> {
        let cap = Self {
            endpoint,
            database: database.clone(),
            cfg,
            pool: Arc::new(Mutex::new(Vec::new())),
        };
        cap.send_command(vec![
            ("ping".into(), BsonVal::Int32(1)),
            ("$db".into(), BsonVal::Str(database)),
        ])?;
        Ok(cap)
    }

    pub fn idle_pool_len(&self) -> usize {
        self.pool.lock().map(|g| g.len()).unwrap_or(0)
    }

    fn dial_stream(&self) -> Result<MongoStream, String> {
        let tcp = connect_tcp_with_timeout(
            &self.endpoint,
            Duration::from_millis(self.cfg.connect_timeout_ms.max(1)),
            Duration::from_millis(self.cfg.read_timeout_ms.max(1)),
            Duration::from_millis(self.cfg.write_timeout_ms.max(1)),
        )?;
        if self.cfg.tls {
            let tls_cfg = build_mongo_tls_config(self.cfg.ca_file.as_deref())?;
            let host = extract_host(&self.endpoint);
            let server_name = rustls::pki_types::ServerName::try_from(host.clone())
                .map_err(|_| format!("MongoDB TLS: nombre de servidor inválido '{}'", host))?;
            let client_conn = rustls::ClientConnection::new(tls_cfg, server_name)
                .map_err(|e| format!("MongoDB TLS: fallo iniciando sesión TLS: {}", e))?;
            Ok(MongoStream::Tls(Box::new(rustls::StreamOwned::new(
                client_conn,
                tcp,
            ))))
        } else {
            Ok(MongoStream::Plain(tcp))
        }
    }

    fn acquire_stream(&self) -> Result<MongoStream, String> {
        if let Ok(mut guard) = self.pool.lock() {
            if let Some(s) = guard.pop() {
                return Ok(s);
            }
        }
        self.dial_stream()
    }

    fn release_stream(&self, stream: MongoStream) {
        if let Ok(mut guard) = self.pool.lock() {
            if guard.len() < self.cfg.max_idle_streams.max(1) {
                guard.push(stream);
            }
        }
    }

    fn send_on_stream(
        stream: &mut MongoStream,
        wire: &[u8],
    ) -> Result<BTreeMap<String, JsonVal>, String> {
        stream
            .write_all(wire)
            .and_then(|_| stream.flush())
            .map_err(|e| format!("MongoDB: error enviando OP_MSG: {}", e))?;

        let mut hdr = [0u8; 16];
        stream
            .read_exact(&mut hdr)
            .map_err(|e| format!("MongoDB: error leyendo cabecera respuesta: {}", e))?;
        let resp_len = i32::from_le_bytes(hdr[0..4].try_into().unwrap()) as usize;
        let op_code = i32::from_le_bytes(hdr[12..16].try_into().unwrap());
        if op_code != OP_MSG_CODE || resp_len < 21 {
            return Err(format!(
                "MongoDB: respuesta OP_MSG inválida (opCode={}, len={})",
                op_code, resp_len
            ));
        }

        let mut body = vec![0u8; resp_len - 16];
        stream
            .read_exact(&mut body)
            .map_err(|e| format!("MongoDB: error leyendo cuerpo OP_MSG: {}", e))?;
        if body[4] != 0x00 {
            return Err(format!("MongoDB: Section Kind {} inesperado", body[4]));
        }

        let (doc, _) = decode_bson_doc(&body[5..])?;
        Ok(doc)
    }

    pub fn send_command(
        &self,
        cmd_fields: Vec<(String, BsonVal)>,
    ) -> Result<BTreeMap<String, JsonVal>, String> {
        let bson_bytes = encode_bson_doc(&cmd_fields);
        let msg_len = (16 + 4 + 1 + bson_bytes.len()) as i32;
        let req_id = MONGO_REQ_ID.fetch_add(1, Ordering::Relaxed);

        let mut wire = Vec::with_capacity(msg_len as usize);
        wire.extend_from_slice(&msg_len.to_le_bytes());
        wire.extend_from_slice(&req_id.to_le_bytes());
        wire.extend_from_slice(&0i32.to_le_bytes());
        wire.extend_from_slice(&OP_MSG_CODE.to_le_bytes());
        wire.extend_from_slice(&0u32.to_le_bytes());
        wire.push(0x00);
        wire.extend_from_slice(&bson_bytes);

        let mut stream = self.acquire_stream()?;
        let doc = match Self::send_on_stream(&mut stream, &wire) {
            Ok(d) => {
                self.release_stream(stream);
                d
            }
            Err(_) => {
                let mut fresh = self.dial_stream()?;
                let d = Self::send_on_stream(&mut fresh, &wire)?;
                self.release_stream(fresh);
                d
            }
        };

        let ok_flag = match doc.get("ok") {
            Some(JsonVal::Num(n)) => *n >= 1.0,
            Some(JsonVal::Bool(b)) => *b,
            _ => false,
        };
        if !ok_flag {
            let msg = match doc.get("errmsg") {
                Some(JsonVal::Str(s)) => s.clone(),
                _ => "comando rechazado".into(),
            };
            return Err(format!("Error MongoDB: {}", msg));
        }
        if let Some(JsonVal::Arr(w_errs)) = doc.get("writeErrors") {
            if let Some(first) = w_errs.first() {
                return Err(format!(
                    "Error de escritura MongoDB: {}",
                    first.to_canonical_string()
                ));
            }
        }
        Ok(doc)
    }

    pub fn send_command_async(
        &self,
        cmd_fields: Vec<(String, BsonVal)>,
    ) -> JoinHandle<Result<BTreeMap<String, JsonVal>, String>> {
        let cap = self.clone();
        std::thread::spawn(move || cap.send_command(cmd_fields))
    }

    pub fn upsert_doc(&self, collection: &str, id: &str, doc_json: &str) -> Result<bool, String> {
        let mut obj = match parse_json_str(doc_json) {
            Ok(JsonVal::Obj(m)) => m,
            _ => {
                return Err(
                    "mongo_upsert_doc: doc_json debe ser un objeto JSON válido".into(),
                )
            }
        };
        obj.insert("_id".into(), JsonVal::Str(id.to_string()));
        let set_doc = json_to_bson(&JsonVal::Obj(obj));

        let update_spec = BsonVal::Doc(vec![
            (
                "q".into(),
                BsonVal::Doc(vec![("_id".into(), BsonVal::Str(id.to_string()))]),
            ),
            ("u".into(), BsonVal::Doc(vec![("$set".into(), set_doc)])),
            ("upsert".into(), BsonVal::Bool(true)),
        ]);

        self.send_command(vec![
            ("update".into(), BsonVal::Str(collection.to_string())),
            ("updates".into(), BsonVal::Arr(vec![update_spec])),
            ("$db".into(), BsonVal::Str(self.database.clone())),
        ])
        .map(|_| true)
    }

    pub fn find_one_canonical(&self, collection: &str, id: &str) -> Result<String, String> {
        let doc = self.send_command(vec![
            ("find".into(), BsonVal::Str(collection.to_string())),
            (
                "filter".into(),
                BsonVal::Doc(vec![("_id".into(), BsonVal::Str(id.to_string()))]),
            ),
            ("limit".into(), BsonVal::Int32(1)),
            ("$db".into(), BsonVal::Str(self.database.clone())),
        ])?;
        if let Some(JsonVal::Obj(cursor)) = doc.get("cursor") {
            if let Some(JsonVal::Arr(batch)) = cursor.get("firstBatch") {
                if let Some(first) = batch.first() {
                    return Ok(first.to_canonical_string());
                }
            }
        }
        Ok(String::new())
    }

    pub fn find_all_canonical(&self, collection: &str, filter_json: &str) -> Result<String, String> {
        let filter_bson = if filter_json.trim().is_empty() {
            BsonVal::Doc(vec![])
        } else {
            match parse_json_str(filter_json) {
                Ok(jv @ JsonVal::Obj(_)) => json_to_bson(&jv),
                _ => {
                    return Err(
                        "mongo_find_all: filter_json debe ser '{}' o un objeto JSON".into(),
                    )
                }
            }
        };
        let doc = self.send_command(vec![
            ("find".into(), BsonVal::Str(collection.to_string())),
            ("filter".into(), filter_bson),
            ("$db".into(), BsonVal::Str(self.database.clone())),
        ])?;
        if let Some(JsonVal::Obj(cursor)) = doc.get("cursor") {
            if let Some(JsonVal::Arr(batch)) = cursor.get("firstBatch") {
                return Ok(JsonVal::Arr(batch.clone()).to_canonical_string());
            }
        }
        Ok("[]".into())
    }

    pub fn delete_one(&self, collection: &str, id: &str) -> Result<bool, String> {
        let del_spec = BsonVal::Doc(vec![
            (
                "q".into(),
                BsonVal::Doc(vec![("_id".into(), BsonVal::Str(id.to_string()))]),
            ),
            ("limit".into(), BsonVal::Int32(1)),
        ]);
        let doc = self.send_command(vec![
            ("delete".into(), BsonVal::Str(collection.to_string())),
            ("deletes".into(), BsonVal::Arr(vec![del_spec])),
            ("$db".into(), BsonVal::Str(self.database.clone())),
        ])?;
        Ok(matches!(doc.get("n"), Some(JsonVal::Num(n)) if *n >= 1.0))
    }
}
