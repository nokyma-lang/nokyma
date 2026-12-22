use super::protocol::{PgServerError, parse_error_response};
pub use super::protocol::ReadyForQueryStatus;
use super::scram::ScramClient;
use nokyma_driver_error::{DriverError, ErrorKind, FailurePhase, RetryDisposition};
use nokyma_json::JsonVal;
use nokyma_sec::{bytes_to_hex, sha256_bytes};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static NONCE_SEQ: AtomicU64 = AtomicU64::new(1);

/// PostgreSQL SSLRequest wire message (length = 8, code = 80877103 = 0x04d2162f).
const PG_SSL_REQUEST: [u8; 8] = [0x00, 0x00, 0x00, 0x08, 0x04, 0xd2, 0x16, 0x2f];

/// TLS negotiation mode for PostgreSQL connections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PgSslMode {
    /// Plain TCP connection (for trusted loopback/private dev networks).
    Disable,
    /// Require TLS upgrade via PostgreSQL `SSLRequest` using `rustls` + trusted roots (`ca_file` or `webpki-roots`).
    Require,
    /// Require TLS upgrade via `SSLRequest` with strict RFC 6125 hostname & certificate verification.
    VerifyFull,
}

/// Transport-level connection options for `PgConn`.
#[derive(Debug, Clone)]
pub struct PgConnConfig {
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub write_timeout_ms: u64,
    pub ssl_mode: PgSslMode,
    pub ca_file: Option<String>,
}

impl Default for PgConnConfig {
    fn default() -> Self {
        Self {
            connect_timeout_ms: 5_000,
            read_timeout_ms: 10_000,
            write_timeout_ms: 10_000,
            ssl_mode: PgSslMode::Disable,
            ca_file: None,
        }
    }
}

enum PgStream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Read for PgStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            PgStream::Plain(s) => s.read(buf),
            PgStream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for PgStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            PgStream::Plain(s) => s.write(buf),
            PgStream::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            PgStream::Plain(s) => s.flush(),
            PgStream::Tls(s) => s.flush(),
        }
    }
}

fn connect_tcp_with_timeout(
    endpoint: &str,
    connect_timeout: Duration,
    read_timeout: Duration,
    write_timeout: Duration,
) -> Result<TcpStream, String> {
    let addrs: Vec<_> = endpoint
        .to_socket_addrs()
        .map_err(|e| format!("PostgreSQL: error resolviendo '{}': {}", endpoint, e))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("PostgreSQL: sin direcciones para '{}'", endpoint));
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
        "PostgreSQL: error conectando a '{}': {}",
        endpoint,
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "timeout".into())
    ))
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

fn build_tls_client_config(ca_file: Option<&str>) -> Result<Arc<rustls::ClientConfig>, String> {
    let mut root_store = rustls::RootCertStore::empty();
    if let Some(ca_path) = ca_file {
        let pem_bytes = std::fs::read(ca_path)
            .map_err(|e| format!("PostgreSQL TLS: fallo leyendo CA '{}': {}", ca_path, e))?;
        let mut cursor = std::io::Cursor::new(pem_bytes);
        let certs: Vec<_> = rustls_pemfile::certs(&mut cursor)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("PostgreSQL TLS: PEM inválido en '{}': {}", ca_path, e))?;
        if certs.is_empty() {
            return Err(format!(
                "PostgreSQL TLS: no se encontraron certificados PEM en '{}'",
                ca_path
            ));
        }
        let (added, _) = root_store.add_parsable_certificates(certs);
        if added == 0 {
            return Err(format!(
                "PostgreSQL TLS: ningún certificado raíz válido en '{}'",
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
        .map_err(|e| format!("PostgreSQL TLS: error de configuración: {}", e))?
        .with_root_certificates(root_store)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

fn upgrade_pg_tls(
    mut tcp: TcpStream,
    endpoint: &str,
    ca_file: Option<&str>,
) -> Result<PgStream, String> {
    tcp.write_all(&PG_SSL_REQUEST)
        .and_then(|_| tcp.flush())
        .map_err(|e| format!("PostgreSQL TLS: error enviando SSLRequest: {}", e))?;

    let mut reply = [0u8; 1];
    tcp.read_exact(&mut reply)
        .map_err(|e| format!("PostgreSQL TLS: error leyendo respuesta SSLRequest: {}", e))?;

    match reply[0] {
        b'S' => {
            let tls_cfg = build_tls_client_config(ca_file)?;
            let host = extract_host(endpoint);
            let server_name = rustls::pki_types::ServerName::try_from(host.clone())
                .map_err(|_| format!("PostgreSQL TLS: nombre de servidor inválido '{}'", host))?;
            let client_conn = rustls::ClientConnection::new(tls_cfg, server_name)
                .map_err(|e| format!("PostgreSQL TLS: fallo iniciando sesión TLS: {}", e))?;
            Ok(PgStream::Tls(Box::new(rustls::StreamOwned::new(
                client_conn,
                tcp,
            ))))
        }
        b'N' => Err(format!(
            "PostgreSQL TLS: el servidor '{}' rechazó la negociación SSLRequest (respondió 'N')",
            endpoint
        )),
        other => Err(format!(
            "PostgreSQL TLS: respuesta SSLRequest inesperada: 0x{:02x}",
            other
        )),
    }
}

pub struct PgConn {
    stream: PgStream,
    ready_status: Option<ReadyForQueryStatus>,
}

impl PgConn {
    pub fn connect(
        endpoint: &str,
        user: &str,
        password: &str,
        database: &str,
    ) -> Result<Self, String> {
        Self::connect_with_config(endpoint, user, password, database, &PgConnConfig::default())
    }

    pub fn connect_with_config(
        endpoint: &str,
        user: &str,
        password: &str,
        database: &str,
        cfg: &PgConnConfig,
    ) -> Result<Self, String> {
        let tcp = connect_tcp_with_timeout(
            endpoint,
            Duration::from_millis(cfg.connect_timeout_ms.max(1)),
            Duration::from_millis(cfg.read_timeout_ms.max(1)),
            Duration::from_millis(cfg.write_timeout_ms.max(1)),
        )?;

        let mut stream = match cfg.ssl_mode {
            PgSslMode::Disable => PgStream::Plain(tcp),
            PgSslMode::Require | PgSslMode::VerifyFull => {
                upgrade_pg_tls(tcp, endpoint, cfg.ca_file.as_deref())?
            }
        };

        let mut startup_body = Vec::new();
        startup_body.extend_from_slice(&196608i32.to_be_bytes());
        push_cstring(&mut startup_body, "user");
        push_cstring(&mut startup_body, user);
        push_cstring(&mut startup_body, "database");
        push_cstring(&mut startup_body, database);
        startup_body.push(0);

        let total_len = (startup_body.len() + 4) as i32;
        stream
            .write_all(&total_len.to_be_bytes())
            .and_then(|_| stream.write_all(&startup_body))
            .and_then(|_| stream.flush())
            .map_err(|e| format!("PostgreSQL: fallo enviando StartupMessage: {}", e))?;

        let mut conn = Self {
            stream,
            ready_status: None,
        };
        conn.complete_auth(user, password)?;
        Ok(conn)
    }

    fn complete_auth(&mut self, user: &str, password: &str) -> Result<(), String> {
        let mut scram_state: Option<(ScramClient, String)> = None;
        let mut expected_server_sig: Option<String> = None;

        loop {
            let (tag, payload) = self.read_message()?;
            match tag {
                b'R' => {
                    if payload.len() < 4 {
                        return Err("PostgreSQL: mensaje Authentication truncado".into());
                    }
                    let auth_code = i32::from_be_bytes(payload[0..4].try_into().unwrap());
                    match auth_code {
                        0 => {}
                        3 => {
                            let mut body = Vec::with_capacity(password.len() + 1);
                            push_cstring(&mut body, password);
                            self.send_tagged(b'p', &body)?;
                        }
                        10 => {
                            let mechs = String::from_utf8_lossy(&payload[4..]);
                            if !mechs.contains("SCRAM-SHA-256") {
                                return Err(format!(
                                    "PostgreSQL: mecanismo SASL no soportado: {}",
                                    mechs
                                ));
                            }
                            let nonce = generate_client_nonce(user);
                            let (scram, initial_bytes) = ScramClient::new_initial(user, &nonce);
                            let mut sasl_init = Vec::new();
                            push_cstring(&mut sasl_init, "SCRAM-SHA-256");
                            sasl_init
                                .extend_from_slice(&(initial_bytes.len() as i32).to_be_bytes());
                            sasl_init.extend_from_slice(&initial_bytes);
                            self.send_tagged(b'p', &sasl_init)?;
                            scram_state = Some((scram, nonce));
                        }
                        11 => {
                            let (scram, nonce) = scram_state
                                .as_ref()
                                .ok_or("PostgreSQL: SASLContinue inesperado")?;
                            let server_first = std::str::from_utf8(&payload[4..])
                                .map_err(|_| "PostgreSQL: SASLContinue UTF-8 inválido")?;
                            let (client_final, srv_sig) =
                                scram.process_server_first(password, nonce, server_first)?;
                            expected_server_sig = Some(srv_sig);
                            self.send_tagged(b'p', client_final.as_bytes())?;
                        }
                        12 => {
                            let server_final = std::str::from_utf8(&payload[4..])
                                .map_err(|_| "PostgreSQL: SASLFinal UTF-8 inválido")?;
                            if let Some(exp) = &expected_server_sig {
                                let want = format!("v={}", exp);
                                if !server_final.split(',').any(|p| p == want) {
                                    return Err(
                                        "PostgreSQL: firma final SCRAM del servidor inválida"
                                            .into(),
                                    );
                                }
                            }
                        }
                        other => {
                            return Err(format!(
                                "PostgreSQL: tipo de autenticación {} no soportado",
                                other
                            ));
                        }
                    }
                }
                b'Z' => {
                    let status = ReadyForQueryStatus::parse(&payload).map_err(|e| e.to_string())?;
                    self.ready_status = Some(status);
                    return Ok(());
                }
                b'E' => return Err(parse_pg_error(&payload)),
                _ => {}
            }
        }
    }

    /// Last transaction status confirmed by PostgreSQL ReadyForQuery.
    pub fn transaction_status(&self) -> Option<ReadyForQueryStatus> {
        self.ready_status
    }

    pub fn simple_exec(&mut self, sql: &str) -> Result<u64, DriverError> {
        self.ready_status = None;
        let mut body = Vec::with_capacity(sql.len() + 1);
        push_cstring(&mut body, sql);
        self.send_tagged_typed(b'Q', &body)?;

        let mut affected = 0u64;
        let mut server_error: Option<PgServerError> = None;

        loop {
            let (tag, payload) = self.read_message_typed()?;
            match tag {
                b'C' => affected = parse_command_tag_count(&payload),
                b'E' => server_error = Some(parse_error_response(&payload)?),
                b'Z' => {
                    let status = ReadyForQueryStatus::parse(&payload)?;
                    self.ready_status = Some(status);
                    if let Some(error) = server_error {
                        return Err(error.into_driver_error(FailurePhase::AwaitingResponse, status));
                    }
                    return Ok(affected);
                }
                _ => {}
            }
        }
    }

    pub fn query_params(
        &mut self,
        sql: &str,
        params: &[String],
    ) -> Result<(u64, Vec<JsonVal>), DriverError> {
        self.ready_status = None;
        let mut p_body = Vec::new();
        push_cstring(&mut p_body, "");
        push_cstring(&mut p_body, sql);
        p_body.extend_from_slice(&0i16.to_be_bytes());

        let mut b_body = Vec::new();
        push_cstring(&mut b_body, "");
        push_cstring(&mut b_body, "");
        b_body.extend_from_slice(&0i16.to_be_bytes());
        b_body.extend_from_slice(&(params.len() as i16).to_be_bytes());
        for param in params {
            let bytes = param.as_bytes();
            b_body.extend_from_slice(&(bytes.len() as i32).to_be_bytes());
            b_body.extend_from_slice(bytes);
        }
        b_body.extend_from_slice(&0i16.to_be_bytes());

        let mut d_body = vec![b'P'];
        push_cstring(&mut d_body, "");

        let mut e_body = Vec::new();
        push_cstring(&mut e_body, "");
        e_body.extend_from_slice(&0i32.to_be_bytes());

        let mut batch = Vec::new();
        append_framed(&mut batch, b'P', &p_body);
        append_framed(&mut batch, b'B', &b_body);
        append_framed(&mut batch, b'D', &d_body);
        append_framed(&mut batch, b'E', &e_body);
        append_framed(&mut batch, b'S', &[]);

        self.stream
            .write_all(&batch)
            .and_then(|_| self.stream.flush())
            .map_err(|error| {
                DriverError::new(
                    ErrorKind::from_io(&error),
                    FailurePhase::Sending,
                    format!(
                        "PostgreSQL: error enviando consulta parametrizada: {}",
                        error
                    ),
                )
                .with_retry(RetryDisposition::Unknown)
            })?;

        let mut col_names: Vec<(String, i32)> = Vec::new();
        let mut rows: Vec<JsonVal> = Vec::new();
        let mut affected = 0u64;
        let mut server_error: Option<PgServerError> = None;

        loop {
            let (tag, payload) = self.read_message_typed()?;
            match tag {
                b'T' => col_names = parse_row_description(&payload),
                b'D' => {
                    if let Some(row_obj) = parse_data_row(&payload, &col_names) {
                        rows.push(JsonVal::Obj(row_obj));
                    }
                }
                b'C' => affected = parse_command_tag_count(&payload),
                b'E' => server_error = Some(parse_error_response(&payload)?),
                b'Z' => {
                    let status = ReadyForQueryStatus::parse(&payload)?;
                    self.ready_status = Some(status);
                    if let Some(error) = server_error {
                        return Err(error.into_driver_error(FailurePhase::AwaitingResponse, status));
                    }
                    return Ok((affected, rows));
                }
                _ => {}
            }
        }
    }

    fn send_tagged_typed(&mut self, tag: u8, body: &[u8]) -> Result<(), DriverError> {
        let mut buf = Vec::with_capacity(body.len() + 5);
        append_framed(&mut buf, tag, body);
        self.stream
            .write_all(&buf)
            .and_then(|_| self.stream.flush())
            .map_err(|error| {
                DriverError::new(
                    ErrorKind::from_io(&error),
                    FailurePhase::Sending,
                    format!("PostgreSQL: error de escritura TCP: {}", error),
                )
                .with_retry(RetryDisposition::Unknown)
            })
    }

    fn read_message_typed(&mut self) -> Result<(u8, Vec<u8>), DriverError> {
        let mut hdr = [0u8; 5];
        self.stream.read_exact(&mut hdr).map_err(|error| {
            DriverError::new(
                ErrorKind::from_io(&error),
                FailurePhase::AwaitingResponse,
                format!("PostgreSQL: error leyendo cabecera: {}", error),
            )
            .with_retry(RetryDisposition::Unknown)
        })?;
        let tag = hdr[0];
        let len = i32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]);
        if len < 4 {
            return Err(DriverError::new(
                ErrorKind::Malformed,
                FailurePhase::ProcessingResponse,
                "PostgreSQL: longitud de paquete inválida",
            )
            .with_retry(RetryDisposition::Unknown));
        }
        let body_len = (len - 4) as usize;
        let mut body = vec![0u8; body_len];
        if body_len > 0 {
            self.stream.read_exact(&mut body).map_err(|error| {
                DriverError::new(
                    ErrorKind::from_io(&error),
                    FailurePhase::AwaitingResponse,
                    format!("PostgreSQL: error leyendo cuerpo: {}", error),
                )
                .with_retry(RetryDisposition::Unknown)
            })?;
        }
        Ok((tag, body))
    }

    fn send_tagged(&mut self, tag: u8, body: &[u8]) -> Result<(), String> {
        let mut buf = Vec::with_capacity(body.len() + 5);
        append_framed(&mut buf, tag, body);
        self.stream
            .write_all(&buf)
            .and_then(|_| self.stream.flush())
            .map_err(|e| format!("PostgreSQL: error de escritura TCP: {}", e))
    }

    fn read_message(&mut self) -> Result<(u8, Vec<u8>), String> {
        let mut hdr = [0u8; 5];
        self.stream
            .read_exact(&mut hdr)
            .map_err(|e| format!("PostgreSQL: error leyendo cabecera: {}", e))?;
        let tag = hdr[0];
        let len = i32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]);
        if len < 4 {
            return Err("PostgreSQL: longitud de paquete inválida".into());
        }
        let body_len = (len - 4) as usize;
        let mut body = vec![0u8; body_len];
        if body_len > 0 {
            self.stream
                .read_exact(&mut body)
                .map_err(|e| format!("PostgreSQL: error leyendo cuerpo: {}", e))?;
        }
        Ok((tag, body))
    }
}

fn append_framed(buf: &mut Vec<u8>, tag: u8, body: &[u8]) {
    buf.push(tag);
    let len = (body.len() + 4) as i32;
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(body);
}

fn push_cstring(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

fn generate_client_nonce(user: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = NONCE_SEQ.fetch_add(1, Ordering::Relaxed);
    let seed = format!("{}:{}:{}:{}", user, std::process::id(), nanos, seq);
    bytes_to_hex(&sha256_bytes(seed.as_bytes()))[..24].to_string()
}

fn parse_pg_error(payload: &[u8]) -> String {
    match parse_error_response(payload) {
        Ok(error) => format!("Error PostgreSQL [{}]: {}", error.sqlstate, error.message),
        Err(error) => error.to_string(),
    }
}

fn parse_command_tag_count(payload: &[u8]) -> u64 {
    let end = payload
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(payload.len());
    let tag_str = String::from_utf8_lossy(&payload[..end]);
    tag_str
        .split_whitespace()
        .last()
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0)
}

fn parse_row_description(payload: &[u8]) -> Vec<(String, i32)> {
    if payload.len() < 2 {
        return Vec::new();
    }
    let count = i16::from_be_bytes([payload[0], payload[1]]) as usize;
    let mut cols = Vec::with_capacity(count);
    let mut pos = 2;
    for _ in 0..count {
        if pos >= payload.len() {
            break;
        }
        let end = match payload[pos..].iter().position(|&b| b == 0) {
            Some(rel) => pos + rel,
            None => break,
        };
        let name = String::from_utf8_lossy(&payload[pos..end]).to_string();
        pos = end + 1;
        if pos + 18 > payload.len() {
            break;
        }
        let type_oid = i32::from_be_bytes(payload[pos + 6..pos + 10].try_into().unwrap());
        pos += 18;
        cols.push((name, type_oid));
    }
    cols
}

fn parse_data_row(payload: &[u8], cols: &[(String, i32)]) -> Option<BTreeMap<String, JsonVal>> {
    if payload.len() < 2 {
        return None;
    }
    let count = i16::from_be_bytes([payload[0], payload[1]]) as usize;
    let mut pos = 2;
    let mut map = BTreeMap::new();

    for i in 0..count {
        if pos + 4 > payload.len() {
            break;
        }
        let col_len = i32::from_be_bytes(payload[pos..pos + 4].try_into().unwrap());
        pos += 4;
        let (col_name, oid) = cols
            .get(i)
            .cloned()
            .unwrap_or_else(|| (format!("col_{}", i), 25));

        if col_len < 0 {
            map.insert(col_name, JsonVal::Null);
        } else {
            let ulen = col_len as usize;
            if pos + ulen > payload.len() {
                break;
            }
            let raw = String::from_utf8_lossy(&payload[pos..pos + ulen]).to_string();
            pos += ulen;
            let jval = match oid {
                16 => JsonVal::Bool(raw == "t" || raw == "true"),
                20 | 21 | 23 | 700 | 701 | 1700 => raw
                    .parse::<f64>()
                    .map(JsonVal::Num)
                    .unwrap_or(JsonVal::Str(raw)),
                _ => JsonVal::Str(raw),
            };
            map.insert(col_name, jval);
        }
    }
    Some(map)
}

#[cfg(test)]
mod typed_wire_tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    fn connection_pair() -> (PgConn, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        (
            PgConn {
                stream: PgStream::Plain(client),
                ready_status: Some(ReadyForQueryStatus::Idle),
            },
            server,
        )
    }

    fn read_frontend_message(stream: &mut TcpStream) {
        let mut header = [0u8; 5];
        stream.read_exact(&mut header).unwrap();
        let len = i32::from_be_bytes(header[1..5].try_into().unwrap()) as usize;
        let mut body = vec![0; len - 4];
        stream.read_exact(&mut body).unwrap();
    }

    #[test]
    fn simple_exec_preserves_server_error_and_confirmed_transaction_status() {
        let (mut conn, mut server) = connection_pair();
        let server_thread = thread::spawn(move || {
            read_frontend_message(&mut server);
            let mut error = Vec::new();
            error.push(b'C');
            error.extend_from_slice(b"40001\0");
            error.push(b'M');
            error.extend_from_slice(b"serialization failure\0");
            error.push(0);
            let mut response = Vec::new();
            append_framed(&mut response, b'E', &error);
            append_framed(&mut response, b'Z', b"E");
            server.write_all(&response).unwrap();
        });

        let error = conn
            .simple_exec("UPDATE accounts SET balance = 1")
            .unwrap_err();
        server_thread.join().unwrap();

        assert_eq!(error.kind, ErrorKind::Conflict);
        assert_eq!(error.code.as_deref(), Some("40001"));
        assert_eq!(error.phase, FailurePhase::AwaitingResponse);
        assert_eq!(error.retry, RetryDisposition::AfterRollback);
        assert_eq!(
            conn.transaction_status(),
            Some(ReadyForQueryStatus::FailedTransaction)
        );
    }

    #[test]
    fn transport_failure_clears_previous_transaction_status() {
        let (mut conn, server) = connection_pair();
        drop(server);

        let error = conn
            .simple_exec("UPDATE accounts SET balance = 1")
            .unwrap_err();

        assert_eq!(error.phase, FailurePhase::AwaitingResponse);
        assert_eq!(error.retry, RetryDisposition::Unknown);
        assert_eq!(conn.transaction_status(), None);
    }

    fn tx_with_status(status: Option<ReadyForQueryStatus>) -> crate::PgTxInner {
        let (mut conn, server) = connection_pair();
        drop(server);
        conn.ready_status = status;
        crate::PgTxInner {
            conn: Some(conn),
            pool: Some(std::sync::Arc::new(std::sync::Mutex::new(Vec::new()))),
            state: crate::PgTxState::Active,
        }
    }

    #[test]
    fn transaction_state_tracks_confirmed_ready_for_query_status() {
        let mut active = tx_with_status(Some(ReadyForQueryStatus::InTransaction));
        active.sync_state_from_connection();
        assert_eq!(active.state, crate::PgTxState::Active);

        let mut aborted = tx_with_status(Some(ReadyForQueryStatus::FailedTransaction));
        aborted.sync_state_from_connection();
        assert_eq!(aborted.state, crate::PgTxState::Aborted);

        let mut finalized = tx_with_status(Some(ReadyForQueryStatus::Idle));
        let pool = finalized.pool.as_ref().unwrap().clone();
        finalized.sync_state_from_connection();
        assert_eq!(finalized.state, crate::PgTxState::Finalized);
        assert!(finalized.conn.is_none());
        assert_eq!(pool.lock().unwrap().len(), 1);
    }

    #[test]
    fn uncertain_transaction_discards_connection_without_pooling() {
        let mut uncertain = tx_with_status(None);
        let pool = uncertain.pool.as_ref().unwrap().clone();
        uncertain.sync_state_from_connection();
        assert_eq!(uncertain.state, crate::PgTxState::Uncertain);
        assert!(uncertain.conn.is_none());
        assert!(pool.lock().unwrap().is_empty());
    }
}
