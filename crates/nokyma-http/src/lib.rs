//! # `nokyma-http` — Servidor y Cliente HTTP/1.1 Confinados por `NetCap`
//!
//! Incluye el token lineal [`HttpReplyHandle`], cuyo `Drop` envía automáticamente
//! `HTTP/1.1 500 Internal Server Error` si un handler aborta temprano sin responder.

pub mod tls13_zerodep;

use nokyma_sec::NetCapData;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct HttpListenerHandle(pub Arc<TcpListener>);

pub struct HttpReplyInner {
    pub stream: Option<TcpStream>,
}

impl Drop for HttpReplyInner {
    fn drop(&mut self) {
        if let Some(mut stream) = self.stream.take() {
            let fallback = b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 18\r\nConnection: close\r\n\r\nauto_dropped_reply";
            let _ = stream.write_all(fallback);
            let _ = stream.flush();
        }
    }
}

#[derive(Clone)]
pub struct HttpReplyHandle(pub Arc<Mutex<HttpReplyInner>>);

pub struct InboundHttpMessage {
    pub method: String,
    pub path: String,
    pub token: String,
    pub accept_language: String,
    pub body: String,
    pub reply: HttpReplyHandle,
}

#[derive(Debug, Clone)]
pub enum HttpClientOutcome {
    Ok { status: i64, body: String },
    Err(String),
}

pub fn parse_http_url(url: &str) -> Result<(String, String), String> {
    let without_scheme = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("URL HTTP inválida (debe iniciar con http://): '{}'", url))?;
    let (host_port, path) = match without_scheme.split_once('/') {
        Some((hp, p)) => (hp.to_string(), format!("/{}", p)),
        None => (without_scheme.to_string(), "/".to_string()),
    };
    if !host_port.contains(':') {
        return Err(format!(
            "URL HTTP debe especificar puerto explícito (ej. host:8080): '{}'",
            url
        ));
    }
    Ok((host_port, path))
}

pub fn bind_http_listener(cap: &NetCapData, bind_addr: &str) -> Result<HttpListenerHandle, String> {
    if !cap.allows(bind_addr) {
        return Err(format!(
            "Violación NetCap: no autorizado a escuchar en '{}'",
            bind_addr
        ));
    }
    TcpListener::bind(bind_addr)
        .map(|l| HttpListenerHandle(Arc::new(l)))
        .map_err(|e| format!("Error http_listen en '{}': {}", bind_addr, e))
}

pub fn accept_http_once(
    srv: &HttpListenerHandle,
    max_body_bytes: Option<usize>,
) -> Result<InboundHttpMessage, String> {
    let (stream, _) = srv
        .0
        .accept()
        .map_err(|e| format!("Error http_accept_once: {}", e))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let write_stream = stream
        .try_clone()
        .map_err(|e| format!("Error clonando socket HTTP: {}", e))?;

    let mut reader = BufReader::new(stream);
    let mut req_line = String::new();
    let _ = reader.read_line(&mut req_line);
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut content_len = 0usize;
    let mut token_hdr = String::new();
    let mut accept_lang_hdr = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().unwrap_or(0);
            } else if k.eq_ignore_ascii_case("x-nokyma-token") {
                token_hdr = v.trim().to_string();
            } else if k.eq_ignore_ascii_case("accept-language") {
                accept_lang_hdr = v.trim().to_string();
            }
        }
    }

    if let Some(limit) = max_body_bytes {
        if content_len > limit {
            return Err(format!(
                "Cuota de memoria excedida en HttpRequestBody: solicitó {} elementos (máximo permitido: {})",
                content_len, limit
            ));
        }
    }

    let mut body_buf = vec![0u8; content_len];
    if content_len > 0 {
        let _ = reader.read_exact(&mut body_buf);
    }
    let body = String::from_utf8_lossy(&body_buf).to_string();

    let reply = HttpReplyHandle(Arc::new(Mutex::new(HttpReplyInner {
        stream: Some(write_stream),
    })));

    Ok(InboundHttpMessage {
        method,
        path,
        token: token_hdr,
        accept_language: accept_lang_hdr,
        body,
        reply,
    })
}

pub fn write_http_reply(reply: HttpReplyHandle, status: i64, body: &str) -> Result<(), String> {
    let mut guard = reply.0.lock().unwrap();
    let mut stream = match guard.stream.take() {
        Some(s) => s,
        None => return Err("http_respond/http_json: la respuesta ya fue enviada".into()),
    };

    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        500 => "Internal Server Error",
        _ => "Response",
    };
    let wire = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        reason,
        body.len(),
        body
    );
    stream
        .write_all(wire.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Error enviando respuesta HTTP: {}", e))
}

/// Validates that an HTTP token/header value contains no CRLF, NUL, or control characters.
fn reject_control_or_crlf(label: &str, value: &str, allow_spaces: bool) -> Result<(), String> {
    for b in value.bytes() {
        if b == b'\r' || b == b'\n' || b == 0 || b < 0x20 || b == 0x7f || (!allow_spaces && b == b' ')
        {
            return Err(format!(
                "Invalid HTTP {} (forbidden CRLF/control character)",
                label
            ));
        }
    }
    Ok(())
}

/// Centralized, CRLF-safe HTTP/1.1 request builder shared by HTTP and HTTPS clients.
pub fn build_http11_request(
    method: &str,
    path: &str,
    host_header: &str,
    body: Option<&str>,
    token: Option<&str>,
) -> Result<Vec<u8>, String> {
    build_http11_request_with_connection(method, path, host_header, body, token, false)
}

/// Centralized, CRLF-safe HTTP/1.1 request builder with explicit `keep_alive` control (Phase 18.6).
pub fn build_http11_request_with_connection(
    method: &str,
    path: &str,
    host_header: &str,
    body: Option<&str>,
    token: Option<&str>,
    keep_alive: bool,
) -> Result<Vec<u8>, String> {
    if method.is_empty()
        || !method
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b == b'-' || b == b'_')
    {
        return Err(format!("Invalid HTTP method: '{}'", method));
    }
    if !path.starts_with('/') {
        return Err(format!("Invalid HTTP path (must start with '/'): '{}'", path));
    }
    reject_control_or_crlf("path", path, false)?;
    if host_header.is_empty() {
        return Err("Empty HTTP Host header".into());
    }
    reject_control_or_crlf("host", host_header, false)?;
    if let Some(t) = token {
        reject_control_or_crlf("X-Nokyma-Token", t, true)?;
    }

    let payload = body.unwrap_or("");
    let mut req = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\n",
        method, path, host_header
    );
    if let Some(t) = token {
        if !t.is_empty() {
            req.push_str(&format!("X-Nokyma-Token: {}\r\n", t));
        }
    }
    if body.is_some() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    } else {
        req.push_str("Content-Length: 0\r\n");
    }
    if keep_alive {
        req.push_str("Connection: keep-alive\r\n\r\n");
    } else {
        req.push_str("Connection: close\r\n\r\n");
    }
    let mut bytes = req.into_bytes();
    bytes.extend_from_slice(payload.as_bytes());
    Ok(bytes)
}

fn connect_tcp_with_timeout(host_port: &str, timeout: Duration) -> Result<TcpStream, String> {
    use std::net::ToSocketAddrs;
    let mut addrs = host_port
        .to_socket_addrs()
        .map_err(|e| format!("DNS resolution failed for '{}': {}", host_port, e))?;
    let addr = addrs
        .next()
        .ok_or_else(|| format!("No socket addresses resolved for '{}'", host_port))?;
    let stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("Error conectando a '{}': {}", host_port, e))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    Ok(stream)
}

fn read_http11_response<R: Read>(
    stream: R,
    max_body_bytes: Option<usize>,
) -> HttpClientOutcome {
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    if let Err(e) = reader.read_line(&mut status_line) {
        return HttpClientOutcome::Err(format!("Error leyendo respuesta HTTP: {}", e));
    }
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    if status == 0 {
        return HttpClientOutcome::Err("Respuesta HTTP malformada".into());
    }

    let mut content_len: Option<usize> = None;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => return HttpClientOutcome::Err(format!("Error leyendo cabeceras HTTP: {}", e)),
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().ok();
            }
        }
    }

    let resp_body = if let Some(len) = content_len {
        if let Some(limit) = max_body_bytes {
            if len > limit {
                return HttpClientOutcome::Err(format!(
                    "Cuota de memoria excedida en HttpBody: solicitó {} elementos (máximo permitido: {})",
                    len, limit
                ));
            }
        }
        let mut buf = vec![0u8; len];
        if let Err(e) = reader.read_exact(&mut buf) {
            return HttpClientOutcome::Err(format!("Error leyendo cuerpo HTTP: {}", e));
        }
        String::from_utf8_lossy(&buf).to_string()
    } else {
        let mut buf = Vec::new();
        if let Some(limit) = max_body_bytes {
            let mut limited = reader.take((limit + 1) as u64);
            if let Err(e) = limited.read_to_end(&mut buf) {
                if buf.is_empty() {
                    return HttpClientOutcome::Err(format!("Error leyendo cuerpo HTTP: {}", e));
                }
            }
            if buf.len() > limit {
                return HttpClientOutcome::Err(format!(
                    "Cuota de memoria excedida en HttpBody: solicitó {} elementos (máximo permitido: {})",
                    buf.len(),
                    limit
                ));
            }
        } else if let Err(e) = reader.read_to_end(&mut buf) {
            if buf.is_empty() {
                return HttpClientOutcome::Err(format!("Error leyendo cuerpo HTTP: {}", e));
            }
        }
        String::from_utf8_lossy(&buf).to_string()
    };

    HttpClientOutcome::Ok {
        status,
        body: resp_body,
    }
}

pub fn send_http_request(
    cap: &NetCapData,
    method: &str,
    url: &str,
    body: Option<&str>,
    token: Option<&str>,
    max_body_bytes: Option<usize>,
) -> HttpClientOutcome {
    send_http_request_with_timeout(
        cap,
        method,
        url,
        body,
        token,
        max_body_bytes,
        Duration::from_secs(5),
    )
}

pub fn send_http_request_with_timeout(
    cap: &NetCapData,
    method: &str,
    url: &str,
    body: Option<&str>,
    token: Option<&str>,
    max_body_bytes: Option<usize>,
    timeout: Duration,
) -> HttpClientOutcome {
    let (host_port, path) = match parse_http_url(url) {
        Ok(pair) => pair,
        Err(e) => return HttpClientOutcome::Err(e),
    };

    if !cap.allows(&host_port) {
        return HttpClientOutcome::Err(format!(
            "Violación NetCap: conexión HTTP bloqueada hacia endpoint no autorizado '{}'",
            host_port
        ));
    }

    let req = match build_http11_request(method, &path, &host_port, body, token) {
        Ok(r) => r,
        Err(e) => return HttpClientOutcome::Err(e),
    };

    let mut stream = match connect_tcp_with_timeout(&host_port, timeout) {
        Ok(s) => s,
        Err(e) => return HttpClientOutcome::Err(e),
    };

    if let Err(e) = stream.write_all(&req) {
        return HttpClientOutcome::Err(format!("Error enviando petición HTTP: {}", e));
    }
    let _ = stream.flush();

    read_http11_response(stream, max_body_bytes)
}

/// Parses an `https://host[:port]/path` URL (defaulting to port `443`).
pub fn parse_https_url(url: &str) -> Result<(String, String, String), String> {
    let without_scheme = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("Invalid HTTPS URL (must start with https://): '{}'", url))?;
    let (authority, path) = match without_scheme.split_once('/') {
        Some((a, p)) => (a.to_string(), format!("/{}", p)),
        None => (without_scheme.to_string(), "/".to_string()),
    };
    let (host, host_port) = if let Some((h, _p)) = authority.split_once(':') {
        (h.to_string(), authority)
    } else {
        (authority.clone(), format!("{}:443", authority))
    };
    if host.is_empty() {
        return Err(format!("Empty host in HTTPS URL: '{}'", url));
    }
    Ok((host, host_port, path))
}

/// Executes an in-process audited TLS 1.3 / 1.2 (`rustls` + `webpki-roots`) HTTPS request
/// confined by `NetCap` (anti-SSRF) with strict RFC 6125 hostname verification and timeouts.
pub fn send_https_request(
    cap: &NetCapData,
    method: &str,
    url: &str,
    body: Option<&str>,
    token: Option<&str>,
    ca_file: Option<&str>,
    max_body_bytes: Option<usize>,
) -> HttpClientOutcome {
    send_https_request_with_timeout(
        cap,
        method,
        url,
        body,
        token,
        ca_file,
        max_body_bytes,
        Duration::from_secs(5),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn send_https_request_with_timeout(
    cap: &NetCapData,
    method: &str,
    url: &str,
    body: Option<&str>,
    token: Option<&str>,
    ca_file: Option<&str>,
    max_body_bytes: Option<usize>,
    timeout: Duration,
) -> HttpClientOutcome {
    let (host, host_port, path) = match parse_https_url(url) {
        Ok(v) => v,
        Err(e) => return HttpClientOutcome::Err(e),
    };
    if !cap.allows(&host_port) {
        return HttpClientOutcome::Err(format!(
            "NetCap violation: unauthorized HTTPS target '{}'",
            host_port
        ));
    }

    let raw_req = match build_http11_request(method, &path, &host, body, token) {
        Ok(r) => r,
        Err(e) => return HttpClientOutcome::Err(e),
    };

    let mut root_store = rustls::RootCertStore::empty();
    if let Some(ca_path) = ca_file {
        let pem_bytes = match std::fs::read(ca_path) {
            Ok(b) => b,
            Err(e) => {
                return HttpClientOutcome::Err(format!(
                    "Failed to read CA file '{}': {}",
                    ca_path, e
                ))
            }
        };
        let mut cursor = std::io::Cursor::new(pem_bytes);
        let certs: Vec<_> = match rustls_pemfile::certs(&mut cursor).collect::<Result<Vec<_>, _>>()
        {
            Ok(c) if !c.is_empty() => c,
            Ok(_) => {
                return HttpClientOutcome::Err(format!(
                    "No valid PEM certificates found in CA file '{}'",
                    ca_path
                ))
            }
            Err(e) => {
                return HttpClientOutcome::Err(format!(
                    "Invalid PEM certificate in CA file '{}': {}",
                    ca_path, e
                ))
            }
        };
        let (added, _ignored) = root_store.add_parsable_certificates(certs);
        if added == 0 {
            return HttpClientOutcome::Err(format!(
                "Failed to load any trusted root certificate from '{}'",
                ca_path
            ));
        }
    } else {
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }

    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls_cfg = match rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
    {
        Ok(b) => b.with_root_certificates(root_store).with_no_client_auth(),
        Err(e) => return HttpClientOutcome::Err(format!("TLS config error: {}", e)),
    };

    let server_name = match rustls::pki_types::ServerName::try_from(host.clone()) {
        Ok(sn) => sn,
        Err(_) => {
            return HttpClientOutcome::Err(format!(
                "Invalid TLS server name (RFC 6125): '{}'",
                host
            ))
        }
    };

    let conn = match rustls::ClientConnection::new(Arc::new(tls_cfg), server_name) {
        Ok(c) => c,
        Err(e) => return HttpClientOutcome::Err(format!("TLS client init error: {}", e)),
    };

    let tcp = match connect_tcp_with_timeout(&host_port, timeout) {
        Ok(s) => s,
        Err(e) => return HttpClientOutcome::Err(e),
    };

    let mut tls_stream = rustls::StreamOwned::new(conn, tcp);
    if let Err(e) = tls_stream.write_all(&raw_req) {
        return HttpClientOutcome::Err(format!("TLS handshake/write failed: {}", e));
    }
    if let Err(e) = tls_stream.flush() {
        return HttpClientOutcome::Err(format!("TLS flush failed: {}", e));
    }

    read_http11_response(tls_stream, max_body_bytes)
}

/// Multi-threaded concurrent HTTP/1.1 acceptor preventing head-of-line blocking
/// while preserving linear `HttpReplyHandle` auto-500-on-Drop guarantees.
pub struct ConcurrentHttpAcceptor {
    rx: std::sync::mpsc::Receiver<InboundHttpMessage>,
}

impl ConcurrentHttpAcceptor {
    /// Spawns a background acceptor thread that parses incoming HTTP/1.1 requests
    /// concurrently and enqueues them onto a bounded channel (`capacity`).
    pub fn spawn(
        srv: HttpListenerHandle,
        capacity: usize,
        max_body_bytes: Option<usize>,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<InboundHttpMessage>(capacity.max(1));
        std::thread::spawn(move || {
            loop {
                match srv.0.accept() {
                    Ok((stream, _)) => {
                        let tx_clone = tx.clone();
                        std::thread::spawn(move || {
                            if let Ok(msg) = parse_inbound_stream(stream, max_body_bytes) {
                                let _ = tx_clone.send(msg);
                            }
                        });
                    }
                    Err(_) => break,
                }
            }
        });
        Self { rx }
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<InboundHttpMessage, String> {
        self.rx
            .recv_timeout(timeout)
            .map_err(|e| format!("Concurrent HTTP accept timeout: {}", e))
    }
}

fn parse_inbound_stream(
    stream: TcpStream,
    max_body_bytes: Option<usize>,
) -> Result<InboundHttpMessage, String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let write_stream = stream
        .try_clone()
        .map_err(|e| format!("Error cloning HTTP socket: {}", e))?;

    let mut reader = BufReader::new(stream);
    let mut req_line = String::new();
    let _ = reader.read_line(&mut req_line);
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut content_len = 0usize;
    let mut token_hdr = String::new();
    let mut accept_lang_hdr = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().unwrap_or(0);
            } else if k.eq_ignore_ascii_case("x-nokyma-token") {
                token_hdr = v.trim().to_string();
            } else if k.eq_ignore_ascii_case("accept-language") {
                accept_lang_hdr = v.trim().to_string();
            }
        }
    }

    if let Some(limit) = max_body_bytes {
        if content_len > limit {
            return Err(format!(
                "HTTP body quota exceeded: {} bytes (max {})",
                content_len, limit
            ));
        }
    }
    let mut body_buf = vec![0u8; content_len];
    if content_len > 0 {
        let _ = reader.read_exact(&mut body_buf);
    }
    Ok(InboundHttpMessage {
        method,
        path,
        token: token_hdr,
        accept_language: accept_lang_hdr,
        body: String::from_utf8_lossy(&body_buf).to_string(),
        reply: HttpReplyHandle(Arc::new(Mutex::new(HttpReplyInner {
            stream: Some(write_stream),
        }))),
    })
}

/// Coordinador de apagado ordenado (*graceful shutdown*) para servicios HTTP en Kubernetes/Cloud.
#[derive(Clone)]
pub struct GracefulShutdown {
    shutting_down: Arc<std::sync::atomic::AtomicBool>,
    in_flight: Arc<std::sync::atomic::AtomicUsize>,
}

/// Guarda RAII que decrementa `in_flight` automáticamente al finalizar una petición.
pub struct InFlightGuard {
    in_flight: Arc<std::sync::atomic::AtomicUsize>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.in_flight
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl GracefulShutdown {
    pub fn new() -> Self {
        Self {
            shutting_down: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            in_flight: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }
    }

    /// Marca el servidor en estado de drenaje (deja de aceptar nuevas peticiones).
    pub fn trigger(&self) {
        self.shutting_down
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn in_flight_count(&self) -> usize {
        self.in_flight.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Registra una petición entrante si el servidor no está apagándose; devuelve `None` durante drenaje.
    pub fn try_enter_request(&self) -> Option<InFlightGuard> {
        if self.is_shutting_down() {
            return None;
        }
        self.in_flight
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Some(InFlightGuard {
            in_flight: Arc::clone(&self.in_flight),
        })
    }

    /// Espera hasta que todas las peticiones en vuelo terminen o venza `timeout`.
    pub fn wait_drained(&self, timeout: Duration) -> bool {
        let start = std::time::Instant::now();
        while self.in_flight_count() > 0 {
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }
}

impl Default for GracefulShutdown {
    fn default() -> Self {
        Self::new()
    }
}

/// Cliente HTTP/1.1 persistente (`Connection: keep-alive` + `TCP_NODELAY`) confinado por `NetCap` (Phase 18.6).
///
/// Reutiliza el mismo socket TCP entre peticiones sucesivas al mismo `host:port`,
/// reconectando automáticamente una vez si el servidor cerró la conexión inactiva.
pub struct HttpKeepAliveClient {
    host_port: String,
    timeout: Duration,
    stream: Option<TcpStream>,
    requests_sent: u64,
    connections_opened: u64,
}

impl HttpKeepAliveClient {
    /// Crea un cliente persistente validando previamente la capacidad `NetCapData`.
    pub fn new(cap: &NetCapData, host_port: &str, timeout: Duration) -> Result<Self, String> {
        if !cap.allows(host_port) {
            return Err(format!(
                "Violación NetCap: cliente HTTP keep-alive no autorizado para '{}'",
                host_port
            ));
        }
        Ok(Self {
            host_port: host_port.to_string(),
            timeout,
            stream: None,
            requests_sent: 0,
            connections_opened: 0,
        })
    }

    /// Devuelve `(requests_sent, connections_opened)` para observabilidad y pruebas de reutilización.
    pub fn stats(&self) -> (u64, u64) {
        (self.requests_sent, self.connections_opened)
    }

    fn ensure_connected(&mut self) -> Result<&mut TcpStream, String> {
        if self.stream.is_none() {
            let s = connect_tcp_with_timeout(&self.host_port, self.timeout)?;
            self.stream = Some(s);
            self.connections_opened += 1;
        }
        Ok(self.stream.as_mut().unwrap())
    }

    /// Envía una petición HTTP/1.1 sobre la conexión persistente y lee la respuesta por `Content-Length`.
    pub fn request(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&str>,
        token: Option<&str>,
        max_body_bytes: Option<usize>,
    ) -> HttpClientOutcome {
        let req_bytes = match build_http11_request_with_connection(
            method,
            path,
            &self.host_port,
            body,
            token,
            true,
        ) {
            Ok(b) => b,
            Err(e) => return HttpClientOutcome::Err(e),
        };

        for attempt in 0..2 {
            let had_existing = self.stream.is_some();
            let stream = match self.ensure_connected() {
                Ok(s) => s,
                Err(e) => return HttpClientOutcome::Err(e),
            };
            if stream.write_all(&req_bytes).is_err() || stream.flush().is_err() {
                self.stream = None;
                if had_existing && attempt == 0 {
                    continue;
                }
                return HttpClientOutcome::Err("Error enviando petición HTTP keep-alive".into());
            }

            let read_clone = match stream.try_clone() {
                Ok(s) => s,
                Err(e) => {
                    self.stream = None;
                    return HttpClientOutcome::Err(format!("Error clonando socket keep-alive: {}", e));
                }
            };
            let (outcome, server_closed) =
                read_http11_response_keepalive(read_clone, max_body_bytes);
            match outcome {
                HttpClientOutcome::Ok { status, body } => {
                    self.requests_sent += 1;
                    if server_closed {
                        self.stream = None;
                    }
                    return HttpClientOutcome::Ok { status, body };
                }
                HttpClientOutcome::Err(e) => {
                    self.stream = None;
                    if had_existing && attempt == 0 {
                        continue;
                    }
                    return HttpClientOutcome::Err(e);
                }
            }
        }
        HttpClientOutcome::Err("Error inesperado en HttpKeepAliveClient".into())
    }
}

fn read_http11_response_keepalive<R: Read>(
    stream: R,
    max_body_bytes: Option<usize>,
) -> (HttpClientOutcome, bool) {
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    match reader.read_line(&mut status_line) {
        Ok(0) => {
            return (
                HttpClientOutcome::Err("Conexión cerrada por el servidor".into()),
                true,
            )
        }
        Ok(_) => {}
        Err(e) => {
            return (
                HttpClientOutcome::Err(format!("Error leyendo respuesta HTTP: {}", e)),
                true,
            )
        }
    }
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    if status == 0 {
        return (
            HttpClientOutcome::Err("Respuesta HTTP malformada".into()),
            true,
        );
    }

    let mut content_len: Option<usize> = None;
    let mut server_closed = false;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => {
                server_closed = true;
                break;
            }
            Ok(_) => {}
            Err(e) => {
                return (
                    HttpClientOutcome::Err(format!("Error leyendo cabeceras HTTP: {}", e)),
                    true,
                )
            }
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().ok();
            } else if k.eq_ignore_ascii_case("connection")
                && v.trim().eq_ignore_ascii_case("close")
            {
                server_closed = true;
            }
        }
    }

    let resp_body = if let Some(len) = content_len {
        if let Some(limit) = max_body_bytes {
            if len > limit {
                return (
                    HttpClientOutcome::Err(format!(
                        "Cuota de memoria excedida en HttpBody: solicitó {} elementos (máximo permitido: {})",
                        len, limit
                    )),
                    true,
                );
            }
        }
        let mut buf = vec![0u8; len];
        if let Err(e) = reader.read_exact(&mut buf) {
            return (
                HttpClientOutcome::Err(format!("Error leyendo cuerpo HTTP: {}", e)),
                true,
            );
        }
        String::from_utf8_lossy(&buf).to_string()
    } else {
        server_closed = true;
        let mut buf = Vec::new();
        let _ = reader.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).to_string()
    };

    (
        HttpClientOutcome::Ok {
            status,
            body: resp_body,
        },
        server_closed,
    )
}


