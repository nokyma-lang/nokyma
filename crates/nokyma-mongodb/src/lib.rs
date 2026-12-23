//! # `nokyma-mongodb` — Driver Binario MongoDB `OP_MSG` + `BSON` con Pool de Sockets
//!
//! Diseñado para proyecciones de lectura CQRS idempotentes (`upsert_doc`, `find_one`, `find_all`, `delete_one`)
//! y ejecución asíncrona en hilos de fondo.

pub mod bson;

use bson::{BsonVal, decode_bson_doc, encode_bson_doc, json_to_bson};
use nokyma_json::{JsonVal, parse_json_str};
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

/// Configuración de transporte, autenticación SCRAM-SHA-256 y pool para `MongoCapData`.
#[derive(Debug, Clone)]
pub struct MongoConfig {
    pub max_idle_streams: usize,
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub write_timeout_ms: u64,
    pub tls: bool,
    pub ca_file: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub auth_source: String,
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
            username: None,
            password: None,
            auth_source: "admin".into(),
        }
    }
}

/// Parsea `user:pass@host:port` devolviendo `(host:port, Option<(user, pass)>)`.
pub fn split_mongo_endpoint_credentials(endpoint: &str) -> (String, Option<(String, String)>) {
    let stripped = endpoint.strip_prefix("mongodb://").unwrap_or(endpoint);
    if let Some((userinfo, host_rest)) = stripped.split_once('@')
        && let Some((user, pass)) = userinfo.split_once(':')
    {
        let host = host_rest.split('/').next().unwrap_or(host_rest).to_string();
        return (host, Some((user.to_string(), pass.to_string())));
    }
    (
        stripped.split('/').next().unwrap_or(stripped).to_string(),
        None,
    )
}

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err("SCRAM-SHA-256: base64 inválido".into()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn scram_escape_user(user: &str) -> String {
    user.replace('=', "=3D").replace(',', "=2C")
}

fn build_op_msg_wire(cmd_fields: &[(String, BsonVal)]) -> Vec<u8> {
    let doc_bytes = encode_bson_doc(cmd_fields);
    let req_id = MONGO_REQ_ID.fetch_add(1, Ordering::SeqCst);
    let total_len = (16 + 4 + 1 + doc_bytes.len()) as i32;
    let mut wire = Vec::with_capacity(total_len as usize);
    wire.extend_from_slice(&total_len.to_le_bytes());
    wire.extend_from_slice(&req_id.to_le_bytes());
    wire.extend_from_slice(&0i32.to_le_bytes());
    wire.extend_from_slice(&OP_MSG_CODE.to_le_bytes());
    wire.extend_from_slice(&0u32.to_le_bytes());
    wire.push(0x00);
    wire.extend_from_slice(&doc_bytes);
    wire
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
    if let Some(rest) = endpoint.strip_prefix('[')
        && let Some((host, _)) = rest.split_once(']')
    {
        return host.to_string();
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

/// Capacidad de acceso a MongoDB (`MongoCap`) confinada por `NetCap` con pool reutilizable (TCP o TLS + SCRAM-SHA-256).
#[derive(Clone)]
pub struct MongoCapData {
    pub endpoint: String,
    pub database: String,
    cfg: MongoConfig,
    pool: Arc<Mutex<Vec<MongoStream>>>,
}

impl MongoCapData {
    pub fn connect_pooled(endpoint: String, database: String) -> Result<Self, String> {
        let (clean_ep, creds) = split_mongo_endpoint_credentials(&endpoint);
        let mut cfg = MongoConfig::default();
        if let Some((u, p)) = creds {
            cfg.username = Some(u);
            cfg.password = Some(p);
        } else if let (Ok(u), Ok(p)) = (
            std::env::var("MONGO_INITDB_ROOT_USERNAME").or_else(|_| std::env::var("MONGO_USER")),
            std::env::var("MONGO_INITDB_ROOT_PASSWORD")
                .or_else(|_| std::env::var("MONGO_PASSWORD")),
        ) && !u.is_empty()
        {
            cfg.username = Some(u);
            cfg.password = Some(p);
        }
        if let Ok(auth_db) = std::env::var("MONGO_AUTH_DB")
            && !auth_db.is_empty()
        {
            cfg.auth_source = auth_db;
        }
        Self::connect_with_config(clean_ep, database, cfg)
    }

    /// Conecta y crea un pool con configuración explícita de TLS, SCRAM-SHA-256 y timeouts.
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

    fn authenticate_scram_sha256(
        &self,
        stream: &mut MongoStream,
        user: &str,
        password: &str,
    ) -> Result<(), String> {
        let nonce_seed = format!(
            "nk:{}:{}",
            std::process::id(),
            MONGO_REQ_ID.fetch_add(1, Ordering::SeqCst)
        );
        let client_nonce = b64_encode(&nokyma_sec::sha256_bytes(nonce_seed.as_bytes())[..18]);
        let client_first_bare = format!("n={},r={}", scram_escape_user(user), client_nonce);
        let client_first_msg = format!("n,,{}", client_first_bare);

        let start_wire = build_op_msg_wire(&[
            ("saslStart".into(), BsonVal::Int32(1)),
            ("mechanism".into(), BsonVal::Str("SCRAM-SHA-256".into())),
            (
                "payload".into(),
                BsonVal::Binary(client_first_msg.into_bytes()),
            ),
            ("autoAuthorize".into(), BsonVal::Int32(1)),
            ("$db".into(), BsonVal::Str(self.cfg.auth_source.clone())),
        ]);
        let resp1 = Self::send_on_stream(stream, &start_wire)?;
        if resp1.get("ok") != Some(&JsonVal::Num(1.0)) {
            return Err(format!("MongoDB SCRAM saslStart falló: {:?}", resp1));
        }
        let conv_id = match resp1.get("conversationId") {
            Some(JsonVal::Num(n)) => *n as i32,
            _ => return Err("MongoDB SCRAM: falta conversationId".into()),
        };
        let server_first = match resp1.get("payload") {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => return Err("MongoDB SCRAM: falta payload en saslStart".into()),
        };

        let mut server_nonce = String::new();
        let mut salt_b64 = String::new();
        let mut iterations = 0u32;
        for part in server_first.split(',') {
            if let Some(v) = part.strip_prefix("r=") {
                server_nonce = v.to_string();
            } else if let Some(v) = part.strip_prefix("s=") {
                salt_b64 = v.to_string();
            } else if let Some(v) = part.strip_prefix("i=") {
                iterations = v.parse::<u32>().unwrap_or(0);
            }
        }
        if !server_nonce.starts_with(&client_nonce) || salt_b64.is_empty() || iterations < 4096 {
            return Err("MongoDB SCRAM: server-first inválido o iteraciones inseguras".into());
        }
        let salt = b64_decode(&salt_b64)?;
        let salted_pw =
            nokyma_sec::jwt::pbkdf2_hmac_sha256_32(password.as_bytes(), &salt, iterations);
        let client_key = nokyma_sec::hmac_sha256_bytes(&salted_pw, b"Client Key");
        let stored_key = nokyma_sec::sha256_bytes(&client_key);
        let server_key = nokyma_sec::hmac_sha256_bytes(&salted_pw, b"Server Key");

        let client_final_no_proof = format!("c=biws,r={}", server_nonce);
        let auth_msg = format!(
            "{},{},{}",
            client_first_bare, server_first, client_final_no_proof
        );
        let client_sig = nokyma_sec::hmac_sha256_bytes(&stored_key, auth_msg.as_bytes());
        let mut proof = [0u8; 32];
        for i in 0..32 {
            proof[i] = client_key[i] ^ client_sig[i];
        }
        let client_final = format!("{},p={}", client_final_no_proof, b64_encode(&proof));

        let cont_wire = build_op_msg_wire(&[
            ("saslContinue".into(), BsonVal::Int32(1)),
            ("conversationId".into(), BsonVal::Int32(conv_id)),
            ("payload".into(), BsonVal::Binary(client_final.into_bytes())),
            ("$db".into(), BsonVal::Str(self.cfg.auth_source.clone())),
        ]);
        let resp2 = Self::send_on_stream(stream, &cont_wire)?;
        if resp2.get("ok") != Some(&JsonVal::Num(1.0)) {
            return Err(format!("MongoDB SCRAM saslContinue falló: {:?}", resp2));
        }
        let server_final = match resp2.get("payload") {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => return Err("MongoDB SCRAM: falta payload en saslContinue".into()),
        };
        let expected_sig = b64_encode(&nokyma_sec::hmac_sha256_bytes(
            &server_key,
            auth_msg.as_bytes(),
        ));
        if server_final.strip_prefix("v=") != Some(expected_sig.as_str()) {
            return Err("MongoDB SCRAM: verificación de firma del servidor falló".into());
        }
        if resp2.get("done") != Some(&JsonVal::Bool(true)) {
            let fin_wire = build_op_msg_wire(&[
                ("saslContinue".into(), BsonVal::Int32(1)),
                ("conversationId".into(), BsonVal::Int32(conv_id)),
                ("payload".into(), BsonVal::Binary(Vec::new())),
                ("$db".into(), BsonVal::Str(self.cfg.auth_source.clone())),
            ]);
            let resp3 = Self::send_on_stream(stream, &fin_wire)?;
            if resp3.get("ok") != Some(&JsonVal::Num(1.0)) {
                return Err(format!("MongoDB SCRAM finalización falló: {:?}", resp3));
            }
        }
        Ok(())
    }

    fn dial_stream(&self) -> Result<MongoStream, String> {
        let tcp = connect_tcp_with_timeout(
            &self.endpoint,
            Duration::from_millis(self.cfg.connect_timeout_ms.max(1)),
            Duration::from_millis(self.cfg.read_timeout_ms.max(1)),
            Duration::from_millis(self.cfg.write_timeout_ms.max(1)),
        )?;
        let mut stream = if self.cfg.tls {
            let tls_cfg = build_mongo_tls_config(self.cfg.ca_file.as_deref())?;
            let host = extract_host(&self.endpoint);
            let server_name = rustls::pki_types::ServerName::try_from(host.clone())
                .map_err(|_| format!("MongoDB TLS: nombre de servidor inválido '{}'", host))?;
            let client_conn = rustls::ClientConnection::new(tls_cfg, server_name)
                .map_err(|e| format!("MongoDB TLS: fallo iniciando sesión TLS: {}", e))?;
            MongoStream::Tls(Box::new(rustls::StreamOwned::new(client_conn, tcp)))
        } else {
            MongoStream::Plain(tcp)
        };
        if let (Some(u), Some(p)) = (&self.cfg.username, &self.cfg.password) {
            self.authenticate_scram_sha256(&mut stream, u, p)?;
        }
        Ok(stream)
    }

    fn acquire_stream(&self) -> Result<MongoStream, String> {
        if let Ok(mut guard) = self.pool.lock()
            && let Some(s) = guard.pop()
        {
            return Ok(s);
        }
        self.dial_stream()
    }

    fn release_stream(&self, stream: MongoStream) {
        if let Ok(mut guard) = self.pool.lock()
            && guard.len() < self.cfg.max_idle_streams.max(1)
        {
            guard.push(stream);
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
            Ok(doc) => {
                self.release_stream(stream);
                doc
            }
            Err(error) => {
                // Once write_all/flush has started, the server may have received the
                // command even if the response is lost. Never replay an OP_MSG here.
                // The failed stream is deliberately dropped instead of returned to the pool.
                return Err(error);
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
        if let Some(JsonVal::Arr(w_errs)) = doc.get("writeErrors")
            && let Some(first) = w_errs.first()
        {
            return Err(format!(
                "Error de escritura MongoDB: {}",
                first.to_canonical_string()
            ));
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
            _ => return Err("mongo_upsert_doc: doc_json debe ser un objeto JSON válido".into()),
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
        if let Some(JsonVal::Obj(cursor)) = doc.get("cursor")
            && let Some(JsonVal::Arr(batch)) = cursor.get("firstBatch")
            && let Some(first) = batch.first()
        {
            return Ok(first.to_canonical_string());
        }
        Ok(String::new())
    }

    pub fn find_all_canonical(
        &self,
        collection: &str,
        filter_json: &str,
    ) -> Result<String, String> {
        let filter_bson = if filter_json.trim().is_empty() {
            BsonVal::Doc(vec![])
        } else {
            match parse_json_str(filter_json) {
                Ok(jv @ JsonVal::Obj(_)) => json_to_bson(&jv),
                _ => {
                    return Err("mongo_find_all: filter_json debe ser '{}' o un objeto JSON".into());
                }
            }
        };
        let doc = self.send_command(vec![
            ("find".into(), BsonVal::Str(collection.to_string())),
            ("filter".into(), filter_bson),
            ("$db".into(), BsonVal::Str(self.database.clone())),
        ])?;
        if let Some(JsonVal::Obj(cursor)) = doc.get("cursor")
            && let Some(JsonVal::Arr(batch)) = cursor.get("firstBatch")
        {
            return Ok(JsonVal::Arr(batch.clone()).to_canonical_string());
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

    pub fn connect_pooled_typed(
        endpoint: String,
        database: String,
    ) -> Result<Self, nokyma_driver_error::DriverError> {
        Self::connect_pooled(endpoint, database).map_err(|e| classify_mongo_error(&e, true))
    }

    pub fn upsert_doc_typed(
        &self,
        collection: &str,
        id: &str,
        doc_json: &str,
    ) -> Result<bool, nokyma_driver_error::DriverError> {
        self.upsert_doc(collection, id, doc_json)
            .map_err(|e| classify_mongo_error(&e, false))
    }

    pub fn find_one_option_typed(
        &self,
        collection: &str,
        id: &str,
    ) -> Result<Option<String>, nokyma_driver_error::DriverError> {
        match self.find_one_canonical(collection, id) {
            Ok(s) if s.is_empty() => Ok(None),
            Ok(s) => Ok(Some(s)),
            Err(e) => Err(classify_mongo_error(&e, false)),
        }
    }

    pub fn find_all_canonical_typed(
        &self,
        collection: &str,
        filter_json: &str,
    ) -> Result<String, nokyma_driver_error::DriverError> {
        self.find_all_canonical(collection, filter_json)
            .map_err(|e| classify_mongo_error(&e, false))
    }

    pub fn delete_one_typed(
        &self,
        collection: &str,
        id: &str,
    ) -> Result<bool, nokyma_driver_error::DriverError> {
        self.delete_one(collection, id)
            .map_err(|e| classify_mongo_error(&e, false))
    }
}

pub fn classify_mongo_error(msg: &str, connecting: bool) -> nokyma_driver_error::DriverError {
    use nokyma_driver_error::{DriverError, ErrorKind, FailurePhase, RetryDisposition};
    let lower = msg.to_ascii_lowercase();
    let phase = if connecting {
        FailurePhase::Connecting
    } else if lower.contains("debe ser") {
        FailurePhase::BeforeSend
    } else if lower.contains("enviando") {
        FailurePhase::Sending
    } else if lower.contains("leyendo") {
        FailurePhase::AwaitingResponse
    } else {
        FailurePhase::ProcessingResponse
    };
    let (kind, retry) = if lower.contains("scram")
        || lower.contains("auth")
        || lower.contains("unauthorized")
        || lower.contains("requires authentication")
        || lower.contains("credencial")
    {
        (ErrorKind::AuthFailed, RetryDisposition::Never)
    } else if lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("wouldblock")
    {
        (
            ErrorKind::Timeout,
            if connecting {
                RetryDisposition::Safe
            } else {
                RetryDisposition::Unknown
            },
        )
    } else if lower.contains("debe ser") || lower.contains("nombre de servidor inválido") {
        (ErrorKind::InvalidInput, RetryDisposition::Never)
    } else if lower.contains("bson")
        || lower.contains("op_msg inválida")
        || lower.contains("section kind")
        || lower.contains("pem inválido")
    {
        (ErrorKind::Malformed, RetryDisposition::Unknown)
    } else if lower.contains("error conectando")
        || lower.contains("error resolviendo")
        || lower.contains("sin direcciones")
        || lower.contains("refused")
        || lower.contains("reset")
        || lower.contains("eof")
        || lower.contains("tls:")
    {
        (
            ErrorKind::Unavailable,
            if connecting {
                RetryDisposition::Safe
            } else {
                RetryDisposition::Unknown
            },
        )
    } else if lower.contains("duplicate") || lower.contains("e11000") {
        (ErrorKind::Conflict, RetryDisposition::Never)
    } else {
        (ErrorKind::Internal, RetryDisposition::Unknown)
    };
    DriverError::new(kind, phase, msg).with_retry(retry)
}
