//! # `nokyma-http` — Servidor y Cliente HTTP/1.1 Confinados por `NetCap`
//!
//! Incluye el token lineal [`HttpReplyHandle`], cuyo `Drop` envía automáticamente
//! `HTTP/1.1 500 Internal Server Error` si un handler aborta temprano sin responder.

pub mod tls13_zerodep;

use nokyma_sec::NetCapData;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Cloneable listener capability. While a concurrent acceptor owns the accept loop,
/// callers must not invoke `accept_http_once` or start another accept consumer on a clone.
#[derive(Clone)]
pub struct HttpListenerHandle(pub Arc<TcpListener>);

/// Owns the pending response stream. If dropped before a response is sent, writes a
/// best-effort HTTP 500 fallback; socket write/flush errors are ignored.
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

#[derive(Debug)]
enum HttpParseError {
    Io(String),
    Protocol(&'static str),
    BodyTooLarge { size: usize, limit: usize },
    TimedOut,
}

impl std::fmt::Display for HttpParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(message) => write!(f, "HTTP parser I/O error: {}", message),
            Self::Protocol(message) => write!(f, "Invalid HTTP request: {}", message),
            Self::TimedOut => write!(f, "HTTP request parse timed out (idle or total deadline)"),
            Self::BodyTooLarge { size, limit } => {
                write!(
                    f,
                    "HTTP body quota exceeded: {} bytes (max {})",
                    size, limit
                )
            }
        }
    }
}

struct ParsedHttpRequest {
    method: String,
    path: String,
    token: String,
    accept_language: String,
    body: String,
}

/// Default absolute deadline for receiving and parsing one complete HTTP request.
pub const DEFAULT_HTTP_REQUEST_PARSE_TIMEOUT: Duration = Duration::from_secs(30);
const HTTP_READ_IDLE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_HTTP_LINE_BYTES: usize = 8 * 1024;
const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;
const MAX_HTTP_HEADER_COUNT: usize = 100;

fn read_crlf_line<R: BufRead>(
    reader: &mut R,
    error: &'static str,
) -> Result<Option<String>, HttpParseError> {
    let mut bytes = Vec::new();
    let read = (&mut *reader)
        .take((MAX_HTTP_LINE_BYTES + 1) as u64)
        .read_until(b'\n', &mut bytes)
        .map_err(|error| {
            if matches!(
                error.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ) {
                HttpParseError::TimedOut
            } else {
                HttpParseError::Io(error.to_string())
            }
        })?;
    if read == 0 {
        return Ok(None);
    }
    if bytes.len() > MAX_HTTP_LINE_BYTES {
        return Err(HttpParseError::Protocol("HTTP line exceeds 8 KiB"));
    }
    if !bytes.ends_with(b"\r\n") || bytes[..bytes.len() - 2].contains(&b'\r') {
        return Err(HttpParseError::Protocol(error));
    }
    let line = String::from_utf8(bytes[..bytes.len() - 2].to_vec())
        .map_err(|_| HttpParseError::Protocol("HTTP line is not valid UTF-8"))?;
    Ok(Some(line))
}

fn is_http_token(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_|~".contains(&byte) || byte == 0x60
        })
}

fn parse_http_request<R: BufRead>(
    reader: &mut R,
    max_body_bytes: Option<usize>,
) -> Result<ParsedHttpRequest, HttpParseError> {
    let request_line = read_crlf_line(reader, "request line must end with CRLF")?
        .ok_or(HttpParseError::Protocol("missing request line"))?;
    if request_line
        .bytes()
        .any(|byte| byte.is_ascii_control() && byte != b' ')
    {
        return Err(HttpParseError::Protocol(
            "control character in request line",
        ));
    }
    let parts: Vec<&str> = request_line.split(' ').collect();
    if parts.len() != 3 || parts.iter().any(|part| part.is_empty()) {
        return Err(HttpParseError::Protocol(
            "request line must contain method, target and HTTP version",
        ));
    }
    let (method, path, version) = (parts[0], parts[1], parts[2]);
    if !is_http_token(method) {
        return Err(HttpParseError::Protocol("invalid request method"));
    }
    if path.is_empty()
        || path
            .bytes()
            .any(|byte| byte.is_ascii_control() || byte == b' ')
    {
        return Err(HttpParseError::Protocol("invalid request target"));
    }
    if version != "HTTP/1.0" && version != "HTTP/1.1" {
        return Err(HttpParseError::Protocol("unsupported HTTP version"));
    }

    let mut content_len = None;
    let mut token_hdr = String::new();
    let mut bearer_hdr = String::new();
    let mut accept_lang_hdr = String::new();
    let mut host_seen = false;
    let mut transfer_encoding_seen = false;
    let mut header_bytes = 0usize;
    let mut header_count = 0usize;

    loop {
        let line = read_crlf_line(reader, "header line must end with CRLF")?
            .ok_or(HttpParseError::Protocol("incomplete HTTP headers"))?;
        header_bytes = header_bytes.saturating_add(line.len() + 2);
        if header_bytes > MAX_HTTP_HEADER_BYTES {
            return Err(HttpParseError::Protocol("HTTP headers exceed 64 KiB"));
        }
        if line.is_empty() {
            break;
        }
        header_count += 1;
        if header_count > MAX_HTTP_HEADER_COUNT {
            return Err(HttpParseError::Protocol("HTTP request exceeds 100 headers"));
        }

        let (name, raw_value) = line
            .split_once(':')
            .ok_or(HttpParseError::Protocol("header is missing ':'"))?;
        if !is_http_token(name) {
            return Err(HttpParseError::Protocol("invalid header name"));
        }
        if raw_value
            .bytes()
            .any(|byte| (byte < 0x20 && byte != b'\t') || byte == 0x7f)
        {
            return Err(HttpParseError::Protocol(
                "control character in header value",
            ));
        }
        let value = raw_value.trim_matches([' ', '\t']);

        if name.eq_ignore_ascii_case("content-length") {
            if content_len.is_some() {
                return Err(HttpParseError::Protocol("duplicate Content-Length header"));
            }
            if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(HttpParseError::Protocol("invalid Content-Length header"));
            }
            content_len = Some(
                value
                    .parse::<usize>()
                    .map_err(|_| HttpParseError::Protocol("Content-Length is out of range"))?,
            );
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            transfer_encoding_seen = true;
        } else if name.eq_ignore_ascii_case("host") {
            if host_seen || value.is_empty() {
                return Err(HttpParseError::Protocol("duplicate or empty Host header"));
            }
            host_seen = true;
        } else if name.eq_ignore_ascii_case("x-nokyma-token") {
            token_hdr = value.to_string();
        } else if name.eq_ignore_ascii_case("authorization") {
            if let Some(rest) = value
                .strip_prefix("Bearer ")
                .or_else(|| value.strip_prefix("bearer "))
            {
                bearer_hdr = rest.trim().to_string();
            }
        } else if name.eq_ignore_ascii_case("accept-language") {
            accept_lang_hdr = value.to_string();
        }
    }

    if version == "HTTP/1.1" && !host_seen {
        return Err(HttpParseError::Protocol("HTTP/1.1 request requires Host"));
    }
    if transfer_encoding_seen {
        return Err(HttpParseError::Protocol(
            "Transfer-Encoding is not supported by this HTTP endpoint",
        ));
    }

    let content_len = content_len.unwrap_or(0);
    if let Some(limit) = max_body_bytes
        && content_len > limit
    {
        return Err(HttpParseError::BodyTooLarge {
            size: content_len,
            limit,
        });
    }

    let mut body_buf = vec![0u8; content_len];
    reader.read_exact(&mut body_buf).map_err(|error| {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            HttpParseError::Protocol("incomplete request body")
        } else if matches!(
            error.kind(),
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
        ) {
            HttpParseError::TimedOut
        } else {
            HttpParseError::Io(error.to_string())
        }
    })?;

    Ok(ParsedHttpRequest {
        method: method.to_string(),
        path: path.to_string(),
        token: if token_hdr.is_empty() {
            bearer_hdr
        } else {
            token_hdr
        },
        accept_language: accept_lang_hdr,
        body: String::from_utf8_lossy(&body_buf).to_string(),
    })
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

static ACCEPT_MODE: Mutex<()> = Mutex::new(());
const CANCEL_INTERVAL: Duration = Duration::from_millis(20);

// Wait for readiness without sleeping through a new connection. Readiness is
// advisory: another worker may consume it before we acquire the listener.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn wait_readable(listener: &TcpListener) -> std::io::Result<bool> {
    use std::os::fd::AsRawFd;
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, count: std::ffi::c_ulong, timeout: i32) -> i32;
    }
    let mut fd = PollFd {
        fd: listener.as_raw_fd(),
        events: 1,
        revents: 0,
    };
    // SAFETY: Linux glibc pollfd layout, one live descriptor and one writable record.
    match unsafe { poll(&mut fd, 1, CANCEL_INTERVAL.as_millis() as i32) } {
        -1 => Err(std::io::Error::last_os_error()),
        0 => Ok(false),
        _ => Ok(true),
    }
}

/// A cancelled task returns None. Never synthesize a request to wake a listener.
pub fn accept_http_cancelable(
    srv: &HttpListenerHandle,
    max_body_bytes: Option<usize>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<InboundHttpMessage>, String> {
    use std::io::ErrorKind;
    let listener = &srv.0;
    let error = |e: std::io::Error| format!("Error http_accept_once: {e}");
    loop {
        if cancelled() {
            return Ok(None);
        }
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        match wait_readable(listener) {
            Ok(false) => continue,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(error(e)),
            Ok(true) => {}
        }
        if cancelled() {
            return Ok(None);
        }
        // Clones share socket flags. Only serialize the nonblocking syscall and
        // restoration, never the readiness wait, parsing or cancellation callback.
        let result = {
            let _guard = ACCEPT_MODE.lock().unwrap();
            listener.set_nonblocking(true).map_err(error)?;
            let result = listener.accept();
            listener.set_nonblocking(false).map_err(error)?;
            result
        };
        let stream = match result {
            Ok((s, _)) => s,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            Err(e) => return Err(error(e)),
        };
        if cancelled() {
            return Ok(None);
        }
        stream.set_nonblocking(false).map_err(error)?;
        let parsed = parse_stream(
            stream,
            max_body_bytes,
            Instant::now() + DEFAULT_HTTP_REQUEST_PARSE_TIMEOUT,
            Some(cancelled),
        );
        if cancelled() {
            return Ok(None);
        }
        return parsed
            .map(Some)
            .map_err(|e| format!("Error parsing HTTP request: {e}"));
    }
}

pub fn accept_http_once(
    srv: &HttpListenerHandle,
    max_body_bytes: Option<usize>,
) -> Result<InboundHttpMessage, String> {
    accept_http_once_with_timeout(srv, max_body_bytes, DEFAULT_HTTP_REQUEST_PARSE_TIMEOUT)
}

/// Accepts and parses one request with a single absolute deadline covering the full request.
pub fn accept_http_once_with_timeout(
    srv: &HttpListenerHandle,
    max_body_bytes: Option<usize>,
    parse_timeout: Duration,
) -> Result<InboundHttpMessage, String> {
    let (stream, _) = srv
        .0
        .accept()
        .or_else(|e| {
            if e.kind() != std::io::ErrorKind::WouldBlock {
                return Err(e);
            }
            // A cancellable accept on a clone may briefly set nonblocking mode.
            // Wait for restoration, then release the lock before retrying once.
            drop(ACCEPT_MODE.lock().unwrap());
            srv.0.accept()
        })
        .map_err(|e| format!("Error http_accept_once: {e}"))?;
    stream
        .set_nonblocking(false)
        .map_err(|e| format!("Error http_accept_once: {e}"))?;
    parse_inbound_stream(stream, max_body_bytes, Instant::now() + parse_timeout)
        .map_err(|error| format!("Error parsing HTTP request: {}", error))
}

/// Sends the single JSON response associated with this reply handle.
///
/// The stream is taken before I/O begins. A second call therefore returns an error, and
/// a failed write does not restore the stream or trigger a second fallback response.
pub fn write_http_reply(reply: HttpReplyHandle, status: i64, body: &str) -> Result<(), String> {
    write_http_reply_bytes(reply, status, "application/json", &[], body.as_bytes())
}

/// Sends a single HTTP/1.1 response with an explicit CRLF-validated `Content-Type`,
/// optional extra security/cache headers, `X-Content-Type-Options: nosniff`, and raw bytes.
pub fn write_http_reply_bytes(
    reply: HttpReplyHandle,
    status: i64,
    content_type: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> Result<(), String> {
    let ct_trimmed = content_type.trim();
    if ct_trimmed.is_empty() {
        return Err("Invalid HTTP Content-Type (must not be empty)".into());
    }
    reject_control_or_crlf("Content-Type", ct_trimmed, true)?;
    for &(hk, hv) in extra_headers {
        if !is_http_token(hk) {
            return Err(format!("Invalid HTTP response header name: '{}'", hk));
        }
        reject_control_or_crlf(hk, hv, true)?;
    }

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
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Response",
    };

    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nX-Content-Type-Options: nosniff\r\n",
        status, reason, ct_trimmed
    );
    for &(hk, hv) in extra_headers {
        head.push_str(hk);
        head.push_str(": ");
        head.push_str(hv);
        head.push_str("\r\n");
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));

    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(body))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Error enviando respuesta HTTP: {}", e))
}

/// Validates that an HTTP token/header value contains no CRLF, NUL, or control characters.
fn reject_control_or_crlf(label: &str, value: &str, allow_spaces: bool) -> Result<(), String> {
    for b in value.bytes() {
        if b == b'\r'
            || b == b'\n'
            || b == 0
            || b < 0x20
            || b == 0x7f
            || (!allow_spaces && b == b' ')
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
        return Err(format!(
            "Invalid HTTP path (must start with '/'): '{}'",
            path
        ));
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
    let mut req = format!("{} {} HTTP/1.1\r\nHost: {}\r\n", method, path, host_header);
    if let Some(t) = token
        && !t.is_empty()
    {
        req.push_str(&format!("X-Nokyma-Token: {}\r\n", t));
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

fn read_http11_response<R: Read>(stream: R, max_body_bytes: Option<usize>) -> HttpClientOutcome {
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
            Err(e) => {
                return HttpClientOutcome::Err(format!("Error leyendo cabeceras HTTP: {}", e));
            }
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            content_len = v.trim().parse::<usize>().ok();
        }
    }

    let resp_body = if let Some(len) = content_len {
        if let Some(limit) = max_body_bytes
            && len > limit
        {
            return HttpClientOutcome::Err(format!(
                "Cuota de memoria excedida en HttpBody: solicitó {} elementos (máximo permitido: {})",
                len, limit
            ));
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
            if let Err(e) = limited.read_to_end(&mut buf)
                && buf.is_empty()
            {
                return HttpClientOutcome::Err(format!("Error leyendo cuerpo HTTP: {}", e));
            }
            if buf.len() > limit {
                return HttpClientOutcome::Err(format!(
                    "Cuota de memoria excedida en HttpBody: solicitó {} elementos (máximo permitido: {})",
                    buf.len(),
                    limit
                ));
            }
        } else if let Err(e) = reader.read_to_end(&mut buf)
            && buf.is_empty()
        {
            return HttpClientOutcome::Err(format!("Error leyendo cuerpo HTTP: {}", e));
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
                ));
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
                ));
            }
            Err(e) => {
                return HttpClientOutcome::Err(format!(
                    "Invalid PEM certificate in CA file '{}': {}",
                    ca_path, e
                ));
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
            ));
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

/// Outcome of receiving work from a concurrent HTTP acceptor.
pub enum ConcurrentHttpOutcome {
    /// A syntactically valid request ready for handling.
    Request(InboundHttpMessage),
    /// A connection was rejected because its HTTP request could not be parsed.
    Rejected(String),
    /// No request or rejected connection arrived before the deadline.
    TimedOut,
}

/// Explicit resource limits for the concurrent HTTP acceptor.
///
/// Zero values are normalized to one worker/slot. Parser workers are capped at 64
/// to prevent accidental unbounded thread creation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpAcceptorConfig {
    pub parser_workers: usize,
    pub pending_connections: usize,
    pub ready_messages: usize,
}

impl HttpAcceptorConfig {
    pub fn new(parser_workers: usize, pending_connections: usize, ready_messages: usize) -> Self {
        Self {
            parser_workers,
            pending_connections,
            ready_messages,
        }
    }

    fn normalized(self) -> Self {
        Self {
            parser_workers: self.parser_workers.clamp(1, 64),
            pending_connections: self.pending_connections.max(1),
            ready_messages: self.ready_messages.max(1),
        }
    }

    fn for_legacy_capacity(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        let defaults = Self::default();
        Self {
            parser_workers: defaults.parser_workers.min(capacity),
            pending_connections: capacity,
            ready_messages: capacity,
        }
    }
}

impl Default for HttpAcceptorConfig {
    fn default() -> Self {
        let parser_workers = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(2)
            .clamp(1, 8);
        Self {
            parser_workers,
            pending_connections: 64,
            ready_messages: 64,
        }
    }
}

enum AcceptorOutput {
    Legacy(ConcurrentHttpOutcome),
    Admitted(AdmittedConcurrentHttpOutcome),
}

#[derive(Clone)]
enum AcceptorMode {
    Legacy,
    Admitted(GracefulShutdown),
}

/// Infrastructure phase associated with a failed shutdown operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownStage {
    /// Request the blocking accept loop to stop.
    StopAcceptor,
    /// Join the accept-loop thread after it has terminated.
    JoinAcceptor,
    /// Stop parser workers after closing their input queue.
    StopParsers,
    /// Join parser workers after they have terminated.
    JoinParsers,
    /// Drain requests that were admitted before shutdown began.
    DrainRequests,
}

/// Observable result of stopping an HTTP acceptor and its owned workers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShutdownOutcome {
    /// The acceptor and parser workers have stopped.
    ///
    /// On the shutdown-aware path, this also guarantees that every admitted request guard
    /// has been released. On the legacy path, there is no request-admission tracking:
    /// `Completed` does not mean that messages already published to the receive queue
    /// have been received or handled. The consumer remains responsible for draining that queue.
    Completed,
    /// The caller's deadline expired before the reported lifecycle work completed.
    TimedOut {
        acceptor_stopped: bool,
        pending_parsers: usize,
        pending_requests: usize,
    },
    /// An infrastructure failure occurred; cleanup was attempted where safe.
    Failed {
        stage: ShutdownStage,
        error: String,
        acceptor_stopped: bool,
        pending_parsers: usize,
        pending_requests: usize,
    },
}

struct AcceptorLifecycleState {
    stop_requested: bool,
    acceptor_stopped: bool,
    pending_parsers: usize,
    failure: Option<(ShutdownStage, String)>,
    wake_started: bool,
    wake_confirmed: bool,
    wake_error: Option<String>,
}

struct AcceptorLifecycle {
    state: Mutex<AcceptorLifecycleState>,
    changed: Condvar,
    listener_addr: SocketAddr,
    shutdown: Option<GracefulShutdown>,
}

impl AcceptorLifecycle {
    fn new(
        listener_addr: SocketAddr,
        parser_workers: usize,
        shutdown: Option<GracefulShutdown>,
    ) -> Self {
        Self {
            state: Mutex::new(AcceptorLifecycleState {
                stop_requested: false,
                acceptor_stopped: false,
                pending_parsers: parser_workers,
                failure: None,
                wake_started: false,
                wake_confirmed: false,
                wake_error: None,
            }),
            changed: Condvar::new(),
            listener_addr,
            shutdown,
        }
    }

    fn stop_requested(&self) -> bool {
        recover_shutdown_lock(self.state.lock()).stop_requested
    }

    fn wake_blocking_accept(&self) -> Result<bool, String> {
        const MAX_ATTEMPTS: usize = 20;
        const IO_TIMEOUT: Duration = Duration::from_millis(100);
        let address = wake_address(self.listener_addr);

        retry_wake_attempts(MAX_ATTEMPTS, Duration::from_millis(20), || {
            if recover_shutdown_lock(self.state.lock()).acceptor_stopped {
                return WakeAttempt::AcceptorStopped;
            }

            match TcpStream::connect_timeout(&address, IO_TIMEOUT) {
                Ok(mut stream) => {
                    let attempt = stream
                        .set_read_timeout(Some(IO_TIMEOUT))
                        .and_then(|_| stream.set_write_timeout(Some(IO_TIMEOUT)))
                        .and_then(|_| stream.write_all(HTTP_ACCEPTOR_WAKE_MARKER))
                        .and_then(|_| {
                            let mut ack = [0u8; HTTP_ACCEPTOR_WAKE_ACK.len()];
                            stream.read_exact(&mut ack)?;
                            if ack.as_slice() == HTTP_ACCEPTOR_WAKE_ACK {
                                Ok(())
                            } else {
                                Err(std::io::Error::new(
                                    std::io::ErrorKind::InvalidData,
                                    "invalid HTTP accept wake acknowledgement",
                                ))
                            }
                        });
                    match attempt {
                        Ok(()) => WakeAttempt::Confirmed,
                        Err(error) => WakeAttempt::Retry(format!(
                            "HTTP accept wake attempt was not acknowledged: {}",
                            error
                        )),
                    }
                }
                Err(error) => {
                    if recover_shutdown_lock(self.state.lock()).acceptor_stopped {
                        WakeAttempt::AcceptorStopped
                    } else {
                        WakeAttempt::Retry(format!(
                            "could not connect HTTP accept wake socket: {}",
                            error
                        ))
                    }
                }
            }
        })
    }

    fn request_stop(self: &Arc<Self>) -> Result<(), String> {
        if let Some(shutdown) = &self.shutdown {
            shutdown.trigger();
        }
        let should_wake = {
            let mut state = recover_shutdown_lock(self.state.lock());
            state.stop_requested = true;
            if state.acceptor_stopped || state.wake_started || state.wake_confirmed {
                false
            } else {
                state.wake_started = true;
                self.changed.notify_all();
                true
            }
        };
        if !should_wake {
            return Ok(());
        }

        let lifecycle = Arc::clone(self);
        let spawn = std::thread::Builder::new()
            .name("nokyma-http-stop-waker".into())
            .spawn(move || {
                let result = lifecycle.wake_blocking_accept();
                let mut state = recover_shutdown_lock(lifecycle.state.lock());
                state.wake_started = false;
                match result {
                    Ok(confirmed) => {
                        state.wake_confirmed = confirmed;
                        state.wake_error = None;
                    }
                    Err(error) if !state.acceptor_stopped => state.wake_error = Some(error),
                    Err(_) => {}
                }
                lifecycle.changed.notify_all();
            });
        match spawn {
            Ok(_) => Ok(()),
            Err(error) => {
                let message = format!("could not spawn HTTP accept wake helper: {}", error);
                let mut state = recover_shutdown_lock(self.state.lock());
                state.wake_started = false;
                state.wake_error = Some(message.clone());
                self.changed.notify_all();
                Err(message)
            }
        }
    }

    fn request_stop_detached(self: &Arc<Self>) {
        let _ = self.request_stop();
    }

    fn acceptor_stopped(&self, failure: Option<String>) {
        let mut state = recover_shutdown_lock(self.state.lock());
        if state.failure.is_none() {
            state.failure = failure.map(|error| (ShutdownStage::StopAcceptor, error));
        }
        state.acceptor_stopped = true;
        state.wake_error = None;
        self.changed.notify_all();
    }

    fn parser_stopped(&self) {
        let mut state = recover_shutdown_lock(self.state.lock());
        state.pending_parsers = state.pending_parsers.saturating_sub(1);
        self.changed.notify_all();
    }
}

struct AcceptorExit {
    lifecycle: Arc<AcceptorLifecycle>,
    failure: Option<String>,
}

impl Drop for AcceptorExit {
    fn drop(&mut self) {
        self.lifecycle.acceptor_stopped(self.failure.take());
    }
}

fn accept_error_failure(error: std::io::Error) -> Option<String> {
    if error.kind() == std::io::ErrorKind::Interrupted {
        None
    } else {
        Some(format!("HTTP accept failed: {}", error))
    }
}

enum WakeAttempt {
    Confirmed,
    AcceptorStopped,
    Retry(String),
}

fn retry_wake_attempts<F>(
    max_attempts: usize,
    retry_delay: Duration,
    mut attempt: F,
) -> Result<bool, String>
where
    F: FnMut() -> WakeAttempt,
{
    let mut last_error = String::from("HTTP accept wake was not acknowledged");
    for attempt_index in 0..max_attempts {
        match attempt() {
            WakeAttempt::Confirmed => return Ok(true),
            WakeAttempt::AcceptorStopped => return Ok(false),
            WakeAttempt::Retry(error) => last_error = error,
        }
        if attempt_index + 1 < max_attempts {
            std::thread::sleep(retry_delay);
        }
    }
    Err(format!(
        "HTTP accept wake was not confirmed after {} attempts: {}",
        max_attempts, last_error
    ))
}

const HTTP_ACCEPTOR_WAKE_MARKER: &[u8] = b"NOKYMA-STOP-ACCEPT";
const HTTP_ACCEPTOR_WAKE_ACK: &[u8] = b"NOKYMA-STOP-ACK";

fn read_wake_marker(stream: &mut impl Read) -> bool {
    let deadline = Instant::now() + Duration::from_millis(3);
    let mut marker = [0; HTTP_ACCEPTOR_WAKE_MARKER.len()];
    let mut filled = 0;
    while filled < marker.len() {
        match stream.read(&mut marker[filled..]) {
            Ok(0) => return false,
            Ok(n) => {
                filled += n;
                if !HTTP_ACCEPTOR_WAKE_MARKER.starts_with(&marker[..filled]) {
                    return false;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_micros(100));
            }
            Err(_) => return false,
        }
    }
    true
}

/// The wake sender can be descheduled between connect and write. Allow
/// fragmented delivery within one short absolute deadline per shutdown socket.
fn acknowledge_acceptor_wake(mut stream: TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return false;
    }
    if !read_wake_marker(&mut stream) {
        return false;
    }
    if stream.set_nonblocking(false).is_err() {
        return false;
    }
    stream
        .set_write_timeout(Some(Duration::from_millis(100)))
        .is_ok()
        && stream.write_all(HTTP_ACCEPTOR_WAKE_ACK).is_ok()
}

fn wake_address(address: SocketAddr) -> SocketAddr {
    match address {
        SocketAddr::V4(address) if address.ip().is_unspecified() => {
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), address.port())
        }
        SocketAddr::V6(address) if address.ip().is_unspecified() => {
            SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), address.port())
        }
        SocketAddr::V4(address) => SocketAddr::new(IpAddr::V4(*address.ip()), address.port()),
        SocketAddr::V6(address) => SocketAddr::V6(std::net::SocketAddrV6::new(
            *address.ip(),
            address.port(),
            address.flowinfo(),
            address.scope_id(),
        )),
    }
}

struct AcceptorRuntime {
    accept_thread: Option<std::thread::JoinHandle<()>>,
    parser_threads: Vec<std::thread::JoinHandle<()>>,
    lifecycle: Arc<AcceptorLifecycle>,
}

impl AcceptorRuntime {
    fn request_shutdown(&self) -> Result<(), String> {
        self.lifecycle.request_stop()
    }

    fn shutdown(&mut self, timeout: Duration) -> ShutdownOutcome {
        let _ = self.lifecycle.request_stop();
        self.wait_shutdown(timeout)
    }

    fn wait_shutdown(&mut self, timeout: Duration) -> ShutdownOutcome {
        let deadline = Instant::now() + timeout;
        let mut state = recover_shutdown_lock(self.lifecycle.state.lock());
        while !state.acceptor_stopped || state.pending_parsers > 0 {
            if let Some((stage, error)) = &state.failure {
                return ShutdownOutcome::Failed {
                    stage: *stage,
                    error: error.clone(),
                    acceptor_stopped: state.acceptor_stopped,
                    pending_parsers: state.pending_parsers,
                    pending_requests: self
                        .lifecycle
                        .shutdown
                        .as_ref()
                        .map_or(0, GracefulShutdown::in_flight_count),
                };
            }
            if !state.acceptor_stopped
                && !state.wake_started
                && let Some(error) = &state.wake_error
            {
                return ShutdownOutcome::Failed {
                    stage: ShutdownStage::StopAcceptor,
                    error: error.clone(),
                    acceptor_stopped: false,
                    pending_parsers: state.pending_parsers,
                    pending_requests: self
                        .lifecycle
                        .shutdown
                        .as_ref()
                        .map_or(0, GracefulShutdown::in_flight_count),
                };
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let pending_requests = self
                    .lifecycle
                    .shutdown
                    .as_ref()
                    .map_or(0, GracefulShutdown::in_flight_count);
                if !state.acceptor_stopped
                    && !state.wake_started
                    && let Some(error) = &state.wake_error
                {
                    return ShutdownOutcome::Failed {
                        stage: ShutdownStage::StopAcceptor,
                        error: error.clone(),
                        acceptor_stopped: false,
                        pending_parsers: state.pending_parsers,
                        pending_requests,
                    };
                }
                return ShutdownOutcome::TimedOut {
                    acceptor_stopped: state.acceptor_stopped,
                    pending_parsers: state.pending_parsers,
                    pending_requests,
                };
            }
            let waited = self.lifecycle.changed.wait_timeout(state, remaining);
            let (next, timed_out) = recover_shutdown_lock(waited);
            state = next;
            if let Some((stage, error)) = &state.failure {
                return ShutdownOutcome::Failed {
                    stage: *stage,
                    error: error.clone(),
                    acceptor_stopped: state.acceptor_stopped,
                    pending_parsers: state.pending_parsers,
                    pending_requests: self
                        .lifecycle
                        .shutdown
                        .as_ref()
                        .map_or(0, GracefulShutdown::in_flight_count),
                };
            }
            if timed_out.timed_out() && (!state.acceptor_stopped || state.pending_parsers > 0) {
                let pending_requests = self
                    .lifecycle
                    .shutdown
                    .as_ref()
                    .map_or(0, GracefulShutdown::in_flight_count);
                if !state.acceptor_stopped
                    && !state.wake_started
                    && let Some(error) = &state.wake_error
                {
                    return ShutdownOutcome::Failed {
                        stage: ShutdownStage::StopAcceptor,
                        error: error.clone(),
                        acceptor_stopped: false,
                        pending_parsers: state.pending_parsers,
                        pending_requests,
                    };
                }
                return ShutdownOutcome::TimedOut {
                    acceptor_stopped: state.acceptor_stopped,
                    pending_parsers: state.pending_parsers,
                    pending_requests,
                };
            }
        }
        let acceptor_stopped = state.acceptor_stopped;
        let pending_parsers = state.pending_parsers;
        let mut failure = state.failure.clone();
        drop(state);

        if let Some(handle) = self.accept_thread.take()
            && handle.join().is_err()
            && failure.is_none()
        {
            failure = Some((
                ShutdownStage::JoinAcceptor,
                "HTTP acceptor thread panicked".into(),
            ));
            recover_shutdown_lock(self.lifecycle.state.lock()).failure = failure.clone();
        }
        for handle in self.parser_threads.drain(..) {
            if handle.join().is_err() && failure.is_none() {
                failure = Some((
                    ShutdownStage::JoinParsers,
                    "HTTP parser worker panicked".into(),
                ));
                recover_shutdown_lock(self.lifecycle.state.lock()).failure = failure.clone();
            }
        }

        if let Some((stage, error)) = failure {
            return ShutdownOutcome::Failed {
                stage,
                error,
                acceptor_stopped,
                pending_parsers,
                pending_requests: self
                    .lifecycle
                    .shutdown
                    .as_ref()
                    .map_or(0, GracefulShutdown::in_flight_count),
            };
        }

        if let Some(shutdown) = &self.lifecycle.shutdown
            && !shutdown.wait_drained_until(deadline)
        {
            return ShutdownOutcome::TimedOut {
                acceptor_stopped,
                pending_parsers,
                pending_requests: shutdown.in_flight_count(),
            };
        }
        ShutdownOutcome::Completed
    }
}

impl Drop for AcceptorRuntime {
    fn drop(&mut self) {
        // Drop never performs socket I/O or joins. The best-effort wake runs on a detached helper.
        self.lifecycle.request_stop_detached();
    }
}

fn overloaded_response_body() -> &'static str {
    r#"{"error":"server_overloaded"}"#
}

fn reject_overloaded_stream(mut stream: TcpStream) {
    let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
    let body = overloaded_response_body();
    let response = format!(
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream
        .write_all(response.as_bytes())
        .and_then(|_| stream.flush());
}

fn reject_overloaded_reply(reply: HttpReplyHandle) {
    if let Ok(inner) = reply.0.lock()
        && let Some(stream) = inner.stream.as_ref()
    {
        let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
    }
    let _ = write_http_reply(reply, 503, overloaded_response_body());
}

fn reject_overloaded_output(output: AcceptorOutput) {
    match output {
        AcceptorOutput::Legacy(ConcurrentHttpOutcome::Request(message)) => {
            reject_overloaded_reply(message.reply);
        }
        AcceptorOutput::Admitted(AdmittedConcurrentHttpOutcome::Request(request)) => {
            let AdmittedInboundHttpMessage { message, _guard } = request;
            reject_overloaded_reply(message.reply);
            drop(_guard);
        }
        // A rejected connection has already been closed by the parser. Under
        // result-queue saturation its diagnostic event is best-effort.
        AcceptorOutput::Legacy(ConcurrentHttpOutcome::Rejected(_))
        | AcceptorOutput::Admitted(AdmittedConcurrentHttpOutcome::Rejected(_))
        | AcceptorOutput::Admitted(AdmittedConcurrentHttpOutcome::ShuttingDown)
        | AcceptorOutput::Legacy(ConcurrentHttpOutcome::TimedOut)
        | AcceptorOutput::Admitted(AdmittedConcurrentHttpOutcome::TimedOut) => {}
    }
}

struct PendingHttpConnection {
    stream: TcpStream,
    deadline: Instant,
}

fn parse_connection(
    pending: PendingHttpConnection,
    max_body_bytes: Option<usize>,
    mode: &AcceptorMode,
) -> AcceptorOutput {
    match parse_inbound_stream(pending.stream, max_body_bytes, pending.deadline) {
        Err(error) => match mode {
            AcceptorMode::Legacy => {
                AcceptorOutput::Legacy(ConcurrentHttpOutcome::Rejected(error.to_string()))
            }
            AcceptorMode::Admitted(_) => {
                AcceptorOutput::Admitted(AdmittedConcurrentHttpOutcome::Rejected(error.to_string()))
            }
        },
        Ok(message) => match mode {
            AcceptorMode::Legacy => AcceptorOutput::Legacy(ConcurrentHttpOutcome::Request(message)),
            AcceptorMode::Admitted(shutdown) => match shutdown.try_enter_request() {
                Some(guard) => AcceptorOutput::Admitted(AdmittedConcurrentHttpOutcome::Request(
                    AdmittedInboundHttpMessage {
                        message,
                        _guard: guard,
                    },
                )),
                None => {
                    // Admission is closed. Respond best-effort; the outcome records the
                    // admission decision, not proof that the peer received the 503.
                    let _ =
                        write_http_reply(message.reply, 503, r#"{"error":"server_shutting_down"}"#);
                    AcceptorOutput::Admitted(AdmittedConcurrentHttpOutcome::ShuttingDown)
                }
            },
        },
    }
}

fn spawn_parser_workers(
    parser_rx: std::sync::mpsc::Receiver<PendingHttpConnection>,
    output_tx: std::sync::mpsc::SyncSender<AcceptorOutput>,
    worker_count: usize,
    max_body_bytes: Option<usize>,
    mode: AcceptorMode,
    lifecycle: Arc<AcceptorLifecycle>,
) -> Vec<std::thread::JoinHandle<()>> {
    let parser_rx = Arc::new(Mutex::new(parser_rx));
    (0..worker_count)
        .map(|_| {
            let parser_rx = Arc::clone(&parser_rx);
            let output_tx = output_tx.clone();
            let mode = mode.clone();
            let lifecycle = Arc::clone(&lifecycle);
            std::thread::spawn(move || {
                struct WorkerExit(Arc<AcceptorLifecycle>);
                impl Drop for WorkerExit {
                    fn drop(&mut self) {
                        self.0.parser_stopped();
                    }
                }
                let _exit = WorkerExit(lifecycle);
                loop {
                    let pending = {
                        let receiver = parser_rx
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        receiver.recv()
                    };
                    let Ok(pending) = pending else {
                        break;
                    };
                    let output = parse_connection(pending, max_body_bytes, &mode);
                    match output_tx.try_send(output) {
                        Ok(()) => {}
                        Err(std::sync::mpsc::TrySendError::Full(output))
                        | Err(std::sync::mpsc::TrySendError::Disconnected(output)) => {
                            reject_overloaded_output(output);
                        }
                    }
                }
            })
        })
        .collect()
}

fn spawn_bounded_acceptor(
    srv: HttpListenerHandle,
    config: HttpAcceptorConfig,
    max_body_bytes: Option<usize>,
    parse_timeout: Duration,
    mode: AcceptorMode,
) -> (std::sync::mpsc::Receiver<AcceptorOutput>, AcceptorRuntime) {
    let config = config.normalized();
    let (output_tx, output_rx) =
        std::sync::mpsc::sync_channel::<AcceptorOutput>(config.ready_messages);
    let (parser_tx, parser_rx) =
        std::sync::mpsc::sync_channel::<PendingHttpConnection>(config.pending_connections);
    let shutdown = match &mode {
        AcceptorMode::Legacy => None,
        AcceptorMode::Admitted(shutdown) => Some(shutdown.clone()),
    };
    let listener_addr = srv
        .0
        .local_addr()
        .expect("bound HTTP listener must have a local address");
    let lifecycle = Arc::new(AcceptorLifecycle::new(
        listener_addr,
        config.parser_workers,
        shutdown,
    ));
    let parser_threads = spawn_parser_workers(
        parser_rx,
        output_tx.clone(),
        config.parser_workers,
        max_body_bytes,
        mode,
        Arc::clone(&lifecycle),
    );
    drop(output_tx);

    let accept_lifecycle = Arc::clone(&lifecycle);
    let accept_thread = std::thread::spawn(move || {
        let mut exit = AcceptorExit {
            lifecycle: Arc::clone(&accept_lifecycle),
            failure: None,
        };
        let mut failure = None;
        loop {
            match srv.0.accept() {
                Ok((stream, _)) => {
                    // A complete private marker is acknowledged before the accept loop exits.
                    // Unconfirmed sockets have a bounded read deadline. The
                    // wake helper retries unless it receives the ACK.
                    if accept_lifecycle.stop_requested() {
                        if acknowledge_acceptor_wake(stream) {
                            break;
                        }
                        continue;
                    }
                    let pending = PendingHttpConnection {
                        stream,
                        deadline: Instant::now() + parse_timeout,
                    };
                    match parser_tx.try_send(pending) {
                        Ok(()) => {}
                        Err(std::sync::mpsc::TrySendError::Full(pending)) => {
                            reject_overloaded_stream(pending.stream);
                        }
                        Err(std::sync::mpsc::TrySendError::Disconnected(pending)) => {
                            reject_overloaded_stream(pending.stream);
                            break;
                        }
                    }
                }
                Err(error) => {
                    if let Some(message) = accept_error_failure(error) {
                        failure = Some(message);
                        break;
                    }
                    // Interrupted is recoverable: retry accept without changing lifecycle.
                }
            }
        }
        // Dropping parser_tx disconnects the bounded work queue; workers finish their
        // active parse and then report their termination through the lifecycle condition.
        drop(parser_tx);
        exit.failure = failure;
    });

    (
        output_rx,
        AcceptorRuntime {
            accept_thread: Some(accept_thread),
            parser_threads,
            lifecycle,
        },
    )
}

/// Multi-threaded HTTP/1.1 acceptor with bounded parsing and result queues.
///
/// The acceptor requires exclusive ownership of calls to `TcpListener::accept` for
/// the lifetime of its accept loop. Cloning the listener remains supported for
/// compatibility and to retain the bound socket, but clones must not be used by
/// another accept loop or `accept_http_once` concurrently.
pub struct ConcurrentHttpAcceptor {
    rx: std::sync::mpsc::Receiver<AcceptorOutput>,
    _runtime: AcceptorRuntime,
}

impl ConcurrentHttpAcceptor {
    /// Starts an additive acceptor path that attaches an admission guard before queue publication.
    /// The legacy receive APIs remain unchanged.
    pub fn spawn_with_shutdown(
        srv: HttpListenerHandle,
        capacity: usize,
        max_body_bytes: Option<usize>,
        shutdown: GracefulShutdown,
    ) -> AdmittedConcurrentHttpAcceptor {
        Self::spawn_with_shutdown_config(
            srv,
            HttpAcceptorConfig::for_legacy_capacity(capacity),
            max_body_bytes,
            shutdown,
        )
    }

    pub fn spawn_with_shutdown_config(
        srv: HttpListenerHandle,
        config: HttpAcceptorConfig,
        max_body_bytes: Option<usize>,
        shutdown: GracefulShutdown,
    ) -> AdmittedConcurrentHttpAcceptor {
        Self::spawn_with_shutdown_config_and_parse_timeout(
            srv,
            config,
            max_body_bytes,
            shutdown,
            DEFAULT_HTTP_REQUEST_PARSE_TIMEOUT,
        )
    }

    /// Starts the admitted acceptor with an explicit total request parsing deadline.
    pub fn spawn_with_shutdown_config_and_parse_timeout(
        srv: HttpListenerHandle,
        config: HttpAcceptorConfig,
        max_body_bytes: Option<usize>,
        shutdown: GracefulShutdown,
        parse_timeout: Duration,
    ) -> AdmittedConcurrentHttpAcceptor {
        AdmittedConcurrentHttpAcceptor::spawn_with_config_and_parse_timeout(
            srv,
            config,
            max_body_bytes,
            shutdown,
            parse_timeout,
        )
    }

    /// Starts the bounded acceptor with explicit parser, backlog and result-queue limits.
    pub fn spawn_with_config(
        srv: HttpListenerHandle,
        config: HttpAcceptorConfig,
        max_body_bytes: Option<usize>,
    ) -> Self {
        Self::spawn_with_config_and_parse_timeout(
            srv,
            config,
            max_body_bytes,
            DEFAULT_HTTP_REQUEST_PARSE_TIMEOUT,
        )
    }

    /// Starts the bounded acceptor with an explicit total request parsing deadline.
    pub fn spawn_with_config_and_parse_timeout(
        srv: HttpListenerHandle,
        config: HttpAcceptorConfig,
        max_body_bytes: Option<usize>,
        parse_timeout: Duration,
    ) -> Self {
        let (rx, runtime) = spawn_bounded_acceptor(
            srv,
            config,
            max_body_bytes,
            parse_timeout,
            AcceptorMode::Legacy,
        );
        Self {
            rx,
            _runtime: runtime,
        }
    }

    /// Compatibility constructor. Capacity bounds both pending connections and ready messages;
    /// the parser worker count is derived from available parallelism and capped by that capacity.
    pub fn spawn(srv: HttpListenerHandle, capacity: usize, max_body_bytes: Option<usize>) -> Self {
        Self::spawn_with_config(
            srv,
            HttpAcceptorConfig::for_legacy_capacity(capacity),
            max_body_bytes,
        )
    }

    /// Signals shutdown without blocking. Continue receiving queued messages and finish handling
    /// them before calling wait_shutdown; this keeps the consumer free to drain the queue.
    pub fn request_shutdown(&self) -> Result<(), String> {
        self._runtime.request_shutdown()
    }

    /// Waits for acceptor/parser termination.
    ///
    /// For this legacy acceptor, `Completed` does not drain or account for messages already
    /// published to the receive queue. Keep receiving and handling queued messages until the
    /// receiver disconnects before treating application-level shutdown as complete.
    pub fn wait_shutdown(&mut self, timeout: Duration) -> ShutdownOutcome {
        self._runtime.wait_shutdown(timeout)
    }

    /// Convenience operation for an already-drained queue.
    ///
    /// In legacy mode, this stops the acceptor and parser workers but does not drain messages
    /// already published to the receive queue. If messages may still be queued, prefer
    /// `request_shutdown`, keep receiving/handling until the receiver disconnects, then call
    /// `wait_shutdown`. Application-level completion still depends on handling those messages.
    pub fn shutdown(&mut self, timeout: Duration) -> ShutdownOutcome {
        self._runtime.shutdown(timeout)
    }

    /// Receives a request, rejected connection, or timeout as distinct outcomes.
    /// A disconnected acceptor is returned as an infrastructure error.
    pub fn recv_outcome_timeout(&self, timeout: Duration) -> Result<ConcurrentHttpOutcome, String> {
        match self.rx.recv_timeout(timeout) {
            Ok(AcceptorOutput::Legacy(outcome)) => Ok(outcome),
            Ok(AcceptorOutput::Admitted(_)) => {
                Err("Unexpected shutdown-aware outcome on legacy HTTP acceptor".to_string())
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(ConcurrentHttpOutcome::TimedOut),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                Err("Concurrent HTTP acceptor disconnected".to_string())
            }
        }
    }

    /// Compatibility wrapper. Prefer recv_outcome_timeout so rejected client
    /// connections do not need to be treated as acceptor failures.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<InboundHttpMessage, String> {
        match self.recv_outcome_timeout(timeout)? {
            ConcurrentHttpOutcome::Request(message) => Ok(message),
            ConcurrentHttpOutcome::Rejected(error) => Err(error),
            ConcurrentHttpOutcome::TimedOut => Err("Concurrent HTTP accept timeout".to_string()),
        }
    }
}

/// A parsed HTTP request together with the admission lease that must live through handling.
///
/// Consumers must keep this wrapper alive until all request handling and response work is
/// complete. Cloning message().reply does not extend the admission lease; dropping this
/// wrapper releases the in-flight count even if a cloned reply handle is retained elsewhere.
pub struct AdmittedInboundHttpMessage {
    message: InboundHttpMessage,
    _guard: InFlightGuard,
}

impl AdmittedInboundHttpMessage {
    /// Borrows the request while keeping its admission guard alive.
    pub fn message(&self) -> &InboundHttpMessage {
        &self.message
    }
}

/// Outcomes from the shutdown-aware acceptor path.
pub enum AdmittedConcurrentHttpOutcome {
    Request(AdmittedInboundHttpMessage),
    Rejected(String),
    ShuttingDown,
    TimedOut,
}

/// Separate additive receive surface: legacy consumers never accidentally drop an admission guard.
pub struct AdmittedConcurrentHttpAcceptor {
    rx: std::sync::mpsc::Receiver<AcceptorOutput>,
    _runtime: AcceptorRuntime,
}

impl AdmittedConcurrentHttpAcceptor {
    fn spawn_with_config_and_parse_timeout(
        srv: HttpListenerHandle,
        config: HttpAcceptorConfig,
        max_body_bytes: Option<usize>,
        shutdown: GracefulShutdown,
        parse_timeout: Duration,
    ) -> Self {
        let (rx, runtime) = spawn_bounded_acceptor(
            srv,
            config,
            max_body_bytes,
            parse_timeout,
            AcceptorMode::Admitted(shutdown),
        );
        Self {
            rx,
            _runtime: runtime,
        }
    }

    /// Signals shutdown without blocking. Keep receiving queued requests and release their guards.
    pub fn request_shutdown(&self) -> Result<(), String> {
        self._runtime.request_shutdown()
    }

    /// Waits for acceptor/parser termination and for every admitted request guard to be released.
    pub fn wait_shutdown(&mut self, timeout: Duration) -> ShutdownOutcome {
        self._runtime.wait_shutdown(timeout)
    }

    /// Convenience operation for an already-drained queue. If requests may still be queued,
    /// call request_shutdown, keep receiving/handling until the receiver disconnects, then call
    /// wait_shutdown so this thread remains able to release request guards.
    pub fn shutdown(&mut self, timeout: Duration) -> ShutdownOutcome {
        self._runtime.shutdown(timeout)
    }

    pub fn recv_outcome_timeout(
        &self,
        timeout: Duration,
    ) -> Result<AdmittedConcurrentHttpOutcome, String> {
        match self.rx.recv_timeout(timeout) {
            Ok(AcceptorOutput::Admitted(outcome)) => Ok(outcome),
            Ok(AcceptorOutput::Legacy(_)) => {
                Err("Unexpected legacy outcome on shutdown-aware HTTP acceptor".to_string())
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                Ok(AdmittedConcurrentHttpOutcome::TimedOut)
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                Err("Shutdown-aware HTTP acceptor disconnected".to_string())
            }
        }
    }
}

struct DeadlineReader<'a> {
    stream: TcpStream,
    deadline: Instant,
    cancelled: Option<&'a dyn Fn() -> bool>,
}

impl Read for DeadlineReader<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        use std::io::ErrorKind;
        let end = self.deadline.min(Instant::now() + HTTP_READ_IDLE_TIMEOUT);
        loop {
            if self.cancelled.is_some_and(|check| check()) {
                return Err(std::io::Error::other("HTTP task cancelled"));
            }
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(std::io::Error::new(
                    ErrorKind::TimedOut,
                    "HTTP request parse deadline exceeded",
                ));
            }
            let timeout = if self.cancelled.is_some() {
                remaining.min(CANCEL_INTERVAL)
            } else {
                remaining
            };
            self.stream.set_read_timeout(Some(timeout))?;
            match self.stream.read(buffer) {
                Err(e)
                    if self.cancelled.is_some()
                        && matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    continue;
                }
                result => return result,
            }
        }
    }
}

fn parse_inbound_stream(
    stream: TcpStream,
    max_body_bytes: Option<usize>,
    deadline: Instant,
) -> Result<InboundHttpMessage, HttpParseError> {
    parse_stream(stream, max_body_bytes, deadline, None)
}

fn parse_stream(
    stream: TcpStream,
    max_body_bytes: Option<usize>,
    deadline: Instant,
    cancelled: Option<&dyn Fn() -> bool>,
) -> Result<InboundHttpMessage, HttpParseError> {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let write_stream = stream
        .try_clone()
        .map_err(|e| HttpParseError::Io(format!("Error cloning HTTP socket: {}", e)))?;
    let mut reader = BufReader::new(DeadlineReader {
        stream,
        deadline,
        cancelled,
    });
    let parsed = parse_http_request(&mut reader, max_body_bytes)?;
    if deadline <= Instant::now() {
        return Err(HttpParseError::TimedOut);
    }
    Ok(InboundHttpMessage {
        method: parsed.method,
        path: parsed.path,
        token: parsed.token,
        accept_language: parsed.accept_language,
        body: parsed.body,
        reply: HttpReplyHandle(Arc::new(Mutex::new(HttpReplyInner {
            stream: Some(write_stream),
        }))),
    })
}

struct ShutdownState {
    shutting_down: bool,
    in_flight: usize,
}

struct ShutdownInner {
    state: Mutex<ShutdownState>,
    drained: Condvar,
}

/// Coordinador de apagado ordenado con admisión y contador protegidos por el mismo lock.
#[derive(Clone)]
pub struct GracefulShutdown {
    inner: Arc<ShutdownInner>,
}

/// Guarda RAII no clonable. Puede moverse entre hilos sin perder la contabilización.
pub struct InFlightGuard {
    inner: Arc<ShutdownInner>,
}

fn recover_shutdown_lock<T>(result: std::sync::LockResult<T>) -> T {
    // Solo se ejecutan mutaciones pequeñas de estado interno bajo este lock; nunca callbacks
    // ni código de usuario. Recuperar permite completar el cleanup tras un panic en otro hilo.
    result.unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        let mut state = recover_shutdown_lock(self.inner.state.lock());
        debug_assert!(state.in_flight > 0, "InFlightGuard counter underflow");
        if state.in_flight > 0 {
            state.in_flight -= 1;
        }
        if state.in_flight == 0 {
            self.inner.drained.notify_all();
        }
    }
}

impl GracefulShutdown {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(ShutdownInner {
                state: Mutex::new(ShutdownState {
                    shutting_down: false,
                    in_flight: 0,
                }),
                drained: Condvar::new(),
            }),
        }
    }

    /// Lineariza el inicio del drenaje frente a cualquier admisión concurrente.
    pub fn trigger(&self) {
        let mut state = recover_shutdown_lock(self.inner.state.lock());
        state.shutting_down = true;
    }

    pub fn is_shutting_down(&self) -> bool {
        recover_shutdown_lock(self.inner.state.lock()).shutting_down
    }

    pub fn in_flight_count(&self) -> usize {
        recover_shutdown_lock(self.inner.state.lock()).in_flight
    }

    /// Registra una petición solo si la admisión no se ha cerrado.
    pub fn try_enter_request(&self) -> Option<InFlightGuard> {
        let mut state = recover_shutdown_lock(self.inner.state.lock());
        if state.shutting_down {
            return None;
        }
        state.in_flight = state.in_flight.checked_add(1)?;
        Some(InFlightGuard {
            inner: Arc::clone(&self.inner),
        })
    }

    /// Espera mediante Condvar; el timeout se mide desde la entrada y tolera wakeups espurios.
    pub fn wait_drained(&self, timeout: Duration) -> bool {
        let started = std::time::Instant::now();
        let mut state = recover_shutdown_lock(self.inner.state.lock());
        while state.in_flight > 0 {
            let elapsed = started.elapsed();
            if elapsed >= timeout {
                return false;
            }
            let remaining = timeout.saturating_sub(elapsed);
            let waited = self.inner.drained.wait_timeout(state, remaining);
            let (next_state, timed_out) = recover_shutdown_lock(waited);
            state = next_state;
            if timed_out.timed_out() && state.in_flight > 0 {
                return false;
            }
        }
        true
    }

    /// Variante para coordinar varias fases de shutdown con un único deadline absoluto.
    pub fn wait_drained_until(&self, deadline: std::time::Instant) -> bool {
        let mut state = recover_shutdown_lock(self.inner.state.lock());
        while state.in_flight > 0 {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return false;
            }
            let waited = self.inner.drained.wait_timeout(state, remaining);
            let (next_state, timed_out) = recover_shutdown_lock(waited);
            state = next_state;
            if timed_out.timed_out() && state.in_flight > 0 {
                return false;
            }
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
                    return HttpClientOutcome::Err(format!(
                        "Error clonando socket keep-alive: {}",
                        e
                    ));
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
            );
        }
        Ok(_) => {}
        Err(e) => {
            return (
                HttpClientOutcome::Err(format!("Error leyendo respuesta HTTP: {}", e)),
                true,
            );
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
                );
            }
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().ok();
            } else if k.eq_ignore_ascii_case("connection") && v.trim().eq_ignore_ascii_case("close")
            {
                server_closed = true;
            }
        }
    }

    let resp_body = if let Some(len) = content_len {
        if let Some(limit) = max_body_bytes
            && len > limit
        {
            return (
                HttpClientOutcome::Err(format!(
                    "Cuota de memoria excedida en HttpBody: solicitó {} elementos (máximo permitido: {})",
                    len, limit
                )),
                true,
            );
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

#[cfg(test)]
mod http_request_parser_tests {
    use super::*;
    use std::io::Cursor;

    fn parse(
        raw: &[u8],
        max_body_bytes: Option<usize>,
    ) -> Result<ParsedHttpRequest, HttpParseError> {
        parse_http_request(&mut Cursor::new(raw), max_body_bytes)
    }

    #[test]
    fn cancelled_accept_preserves_listener_and_does_not_consume_queued_request() {
        let listener = HttpListenerHandle(Arc::new(TcpListener::bind("127.0.0.1:0").unwrap()));
        let mut client = TcpStream::connect(listener.0.local_addr().unwrap()).unwrap();
        client
            .write_all(b"GET /kept HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        assert!(
            accept_http_cancelable(&listener, None, &|| true)
                .unwrap()
                .is_none()
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        let request = accept_http_cancelable(&listener, None, &|| Instant::now() > deadline)
            .unwrap()
            .unwrap();
        assert_eq!(request.path, "/kept");
    }

    #[test]
    fn incomplete_body_can_be_cancelled_before_idle_timeout() {
        let listener = HttpListenerHandle(Arc::new(TcpListener::bind("127.0.0.1:0").unwrap()));
        let mut client = TcpStream::connect(listener.0.local_addr().unwrap()).unwrap();
        client
            .write_all(b"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 3\r\n\r\na")
            .unwrap();
        let start = Instant::now();
        let result = accept_http_cancelable(&listener, None, &|| {
            start.elapsed() >= Duration::from_millis(100)
        });
        assert!(result.unwrap().is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        assert_eq!(client.read(&mut [0]).unwrap(), 0);
    }

    #[test]
    fn parses_valid_http11_request_and_supported_headers() {
        let request = parse(
            b"POST /pets HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\nX-Nokyma-Token: secret\r\nAccept-Language: es\r\n\r\ndata",
            Some(16),
        )
        .unwrap();

        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/pets");
        assert_eq!(request.body, "data");
        assert_eq!(request.token, "secret");
        assert_eq!(request.accept_language, "es");
    }

    #[test]
    fn rejects_missing_or_malformed_request_line() {
        assert!(parse(b"", None).is_err());
        assert!(parse(b"GET /\r\nHost: localhost\r\n\r\n", None).is_err());
        assert!(parse(b"GET /\tHTTP/1.1\r\nHost: localhost\r\n\r\n", None).is_err());
        assert!(parse(b"GET / HTTP/2.0\r\nHost: localhost\r\n\r\n", None).is_err());
        assert!(parse(b" GET / HTTP/1.1\r\nHost: localhost\r\n\r\n", None).is_err());
        assert!(parse(b"GET  / HTTP/1.1\r\nHost: localhost\r\n\r\n", None).is_err());
    }

    #[test]
    fn rejects_incomplete_or_malformed_headers() {
        assert!(parse(b"GET / HTTP/1.1\r\n", None).is_err());
        assert!(parse(b"GET / HTTP/1.1\r\nHost localhost\r\n\r\n", None).is_err());
        assert!(parse(b"GET / HTTP/1.1\nHost: localhost\n\n", None).is_err());
        assert!(parse(b"GET / HTTP/1.1\r\n\r\n", None).is_err());
    }

    #[test]
    fn rejects_ambiguous_or_unsupported_body_framing() {
        assert!(parse(
            b"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\nx",
            None,
        )
        .is_err());
        assert!(
            parse(
                b"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: nope\r\n\r\n",
                None,
            )
            .is_err()
        );
        assert!(parse(
            b"POST / HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
            None,
        )
        .is_err());
    }

    #[test]
    fn rejects_truncated_and_over_quota_bodies() {
        assert!(matches!(
            parse(
                b"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\n\r\nabc",
                None,
            ),
            Err(HttpParseError::Protocol("incomplete request body"))
        ));
        assert!(
            parse(
                b"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\n\r\ndata",
                Some(3),
            )
            .is_err()
        );
    }

    #[test]
    fn accepts_http10_without_host_and_empty_body() {
        let request = parse(b"GET /health HTTP/1.0\r\n\r\n", None).unwrap();
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/health");
        assert!(request.body.is_empty());
    }

    fn connected_tcp_pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        (client, server)
    }

    #[test]
    fn explicit_http_reply_is_single_use_even_with_cloned_handle() {
        let (mut client, server) = connected_tcp_pair();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let reply = HttpReplyHandle(Arc::new(Mutex::new(HttpReplyInner {
            stream: Some(server),
        })));
        let alias = reply.clone();

        write_http_reply(reply, 201, "first").expect("first response should be sent");
        let second = write_http_reply(alias.clone(), 500, "second")
            .expect_err("a second response must be rejected");

        assert!(second.contains("ya fue enviada"));
        drop(alias);

        let mut wire = String::new();
        client.read_to_string(&mut wire).unwrap();
        assert!(wire.starts_with("HTTP/1.1 201 Created"));
        assert!(wire.ends_with("first"));
        assert_eq!(
            wire.matches("HTTP/1.1").count(),
            1,
            "a cloned reply handle must not produce a second response or fallback"
        );
    }

    #[test]
    fn wake_retries_after_an_ordinary_connection_wins_the_accept_race() {
        let mut attempts = 0;
        let confirmed = retry_wake_attempts(3, Duration::ZERO, || {
            attempts += 1;
            if attempts == 1 {
                WakeAttempt::Retry("ordinary connection was accepted first".into())
            } else {
                WakeAttempt::Confirmed
            }
        });
        assert_eq!(confirmed, Ok(true));
        assert_eq!(attempts, 2);
    }

    #[test]
    fn wake_retry_stops_without_false_confirmation_when_acceptor_exits() {
        let mut attempts = 0;
        let confirmed = retry_wake_attempts(3, Duration::ZERO, || {
            attempts += 1;
            if attempts == 1 {
                WakeAttempt::Retry("acknowledgement was lost".into())
            } else {
                WakeAttempt::AcceptorStopped
            }
        });
        assert_eq!(confirmed, Ok(false));
        assert_eq!(attempts, 2);
    }

    #[test]
    fn wake_marker_may_arrive_in_fragments_but_must_be_complete() {
        for split in 1..HTTP_ACCEPTOR_WAKE_MARKER.len() {
            let (first, second) = HTTP_ACCEPTOR_WAKE_MARKER.split_at(split);
            assert!(read_wake_marker(&mut first.chain(second)));
            assert!(!read_wake_marker(&mut Cursor::new(first)));
        }
    }

    #[test]
    fn partial_ordinary_connection_is_not_blocked_during_wake_detection() {
        let (client, server) = connected_tcp_pair();
        client.set_nonblocking(true).unwrap();
        let started = Instant::now();
        assert!(!acknowledge_acceptor_wake(server));
        assert!(
            started.elapsed() < Duration::from_millis(250),
            "partial client must not hold the accept loop for a marker read timeout"
        );
    }

    #[test]
    fn socket_wake_retries_after_peer_drops_first_acknowledgement() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind wake test listener");
        let address = listener.local_addr().expect("wake listener address");
        let lifecycle = AcceptorLifecycle::new(address, 0, None);

        let peer = std::thread::spawn(move || {
            let mut first_attempt = true;
            let mut acknowledged = false;
            for _ in 0..20 {
                let (mut stream, _) = listener.accept().expect("accept wake attempt");
                if first_attempt {
                    let mut marker = [0u8; HTTP_ACCEPTOR_WAKE_MARKER.len()];
                    stream
                        .read_exact(&mut marker)
                        .expect("read first wake marker");
                    assert_eq!(marker.as_slice(), HTTP_ACCEPTOR_WAKE_MARKER);
                    first_attempt = false;
                    // Simulate a lost ACK: close the first connection without acknowledging.
                    continue;
                }

                // TCP may expose a marker in several reads. If the deadline expires,
                // the sender must retry, and this peer must accept that subsequent socket.
                if acknowledge_acceptor_wake(stream) {
                    acknowledged = true;
                    break;
                }
            }
            assert!(
                acknowledged,
                "a later socket-level retry must receive a real ACK"
            );
        });

        assert!(
            lifecycle
                .wake_blocking_accept()
                .expect("wake retry should succeed"),
            "the retry must receive a real socket-level ACK"
        );
        peer.join().expect("wake peer should finish");
    }

    #[test]
    fn socket_wake_handshake_skips_burst_of_ordinary_connections() {
        const ORDINARY_CONNECTIONS: usize = 8;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind wake test listener");
        let address = listener.local_addr().expect("wake listener address");
        let lifecycle = AcceptorLifecycle::new(address, 0, None);
        let ordinary_clients: Vec<_> = (0..ORDINARY_CONNECTIONS)
            .map(|_| TcpStream::connect(address).expect("queue ordinary connection"))
            .collect();

        let peer = std::thread::spawn(move || {
            for _ in 0..ORDINARY_CONNECTIONS {
                let (stream, _) = listener.accept().expect("accept ordinary connection");
                assert!(
                    !acknowledge_acceptor_wake(stream),
                    "ordinary connection must not be mistaken for the stop marker"
                );
            }
            let (wake_stream, _) = listener.accept().expect("accept stop marker");
            assert!(
                acknowledge_acceptor_wake(wake_stream),
                "stop marker behind the ordinary burst must be acknowledged"
            );
        });

        assert!(
            lifecycle
                .wake_blocking_accept()
                .expect("wake handshake should succeed"),
            "wake helper must receive the ACK after the ordinary burst"
        );
        drop(ordinary_clients);
        peer.join().expect("wake peer should finish");
    }

    #[test]
    fn total_parse_deadline_expires_across_multiple_header_reads() {
        let (mut client, server) = connected_tcp_pair();
        client
            .write_all(b"GET / HTTP/1.1\r\n")
            .expect("write request line");
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            client
                .write_all(b"Host: localhost\r\n")
                .expect("write host header");
            std::thread::sleep(Duration::from_millis(60));
            let _ = client.write_all(b"\r\n");
        });

        let result =
            parse_inbound_stream(server, None, Instant::now() + Duration::from_millis(100));
        writer.join().expect("fragment writer should finish");
        assert!(matches!(result, Err(HttpParseError::TimedOut)));
    }

    #[test]
    fn request_expiring_while_waiting_for_parser_worker_is_rejected() {
        let (mut client, server) = connected_tcp_pair();
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .expect("write complete request");
        let pending = PendingHttpConnection {
            stream: server,
            deadline: Instant::now() + Duration::from_millis(20),
        };
        std::thread::sleep(Duration::from_millis(35));

        let output = parse_connection(pending, None, &AcceptorMode::Legacy);
        assert!(matches!(
            output,
            AcceptorOutput::Legacy(ConcurrentHttpOutcome::Rejected(error))
                if error.contains("timed out")
        ));
    }

    #[test]
    fn request_completed_before_total_parse_deadline_is_accepted() {
        let (mut client, server) = connected_tcp_pair();
        client
            .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .expect("write valid request");
        let message = parse_inbound_stream(server, None, Instant::now() + Duration::from_secs(1))
            .expect("request within deadline should parse");
        assert_eq!(message.path, "/health");
    }

    #[test]
    fn acceptor_config_enforces_nonzero_bounded_limits() {
        let normalized = HttpAcceptorConfig::new(0, 0, 0).normalized();
        assert_eq!(normalized.parser_workers, 1);
        assert_eq!(normalized.pending_connections, 1);
        assert_eq!(normalized.ready_messages, 1);

        let capped = HttpAcceptorConfig::new(usize::MAX, 2, 3).normalized();
        assert_eq!(capped.parser_workers, 64);
        assert_eq!(capped.pending_connections, 2);
        assert_eq!(capped.ready_messages, 3);
    }

    #[test]
    fn parser_pool_uses_only_the_configured_number_of_workers() {
        let (parser_tx, parser_rx) = std::sync::mpsc::sync_channel(1);
        let (output_tx, output_rx) = std::sync::mpsc::sync_channel(1);
        let lifecycle = Arc::new(AcceptorLifecycle::new(
            "127.0.0.1:0".parse().unwrap(),
            3,
            None,
        ));
        let workers = spawn_parser_workers(
            parser_rx,
            output_tx,
            3,
            None,
            AcceptorMode::Legacy,
            lifecycle,
        );
        assert_eq!(workers.len(), 3);
        drop(parser_tx);
        for worker in workers {
            worker
                .join()
                .expect("parser worker should stop on queue disconnect");
        }
        assert!(output_rx.try_recv().is_err());
    }

    #[test]
    fn full_pending_connection_queue_rejects_socket_with_503() {
        let (pending_tx, pending_rx) = std::sync::mpsc::sync_channel(1);
        let (_first_client, first_server) = connected_tcp_pair();
        pending_tx.send(first_server).unwrap();

        let (mut overloaded_client, overloaded_server) = connected_tcp_pair();
        overloaded_client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        match pending_tx.try_send(overloaded_server) {
            Err(std::sync::mpsc::TrySendError::Full(stream)) => {
                reject_overloaded_stream(stream);
            }
            other => panic!(
                "expected full pending queue, got {}",
                match other {
                    Ok(()) => "success",
                    Err(std::sync::mpsc::TrySendError::Disconnected(_)) => "disconnected",
                    Err(std::sync::mpsc::TrySendError::Full(_)) => "full",
                }
            ),
        }

        let mut response = String::new();
        overloaded_client.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 503 Service Unavailable"));
        drop(pending_rx);
    }

    #[test]
    fn full_ready_queue_rejects_request_and_releases_admission_guard() {
        let (mut client, server) = connected_tcp_pair();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let reply = HttpReplyHandle(Arc::new(Mutex::new(HttpReplyInner {
            stream: Some(server),
        })));
        let shutdown = GracefulShutdown::new();
        let guard = shutdown.try_enter_request().expect("request admitted");
        let request = AdmittedInboundHttpMessage {
            message: InboundHttpMessage {
                method: "GET".to_string(),
                path: "/overloaded".to_string(),
                token: String::new(),
                accept_language: String::new(),
                body: String::new(),
                reply,
            },
            _guard: guard,
        };
        let (output_tx, _output_rx) = std::sync::mpsc::sync_channel(1);
        output_tx
            .try_send(AcceptorOutput::Legacy(ConcurrentHttpOutcome::Rejected(
                "queue filler".to_string(),
            )))
            .unwrap();
        match output_tx.try_send(AcceptorOutput::Admitted(
            AdmittedConcurrentHttpOutcome::Request(request),
        )) {
            Err(std::sync::mpsc::TrySendError::Full(output)) => {
                reject_overloaded_output(output);
            }
            _ => panic!("expected the ready-message queue to be full"),
        }

        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 503 Service Unavailable"));
        assert_eq!(shutdown.in_flight_count(), 0);
    }

    #[test]
    fn wake_address_preserves_ipv4_and_ipv6_bind_semantics() {
        let v4_any: SocketAddr = "0.0.0.0:43210".parse().unwrap();
        assert_eq!(wake_address(v4_any), "127.0.0.1:43210".parse().unwrap());

        let v4_specific: SocketAddr = "192.0.2.10:43210".parse().unwrap();
        assert_eq!(wake_address(v4_specific), v4_specific);

        let v6_any: SocketAddr = "[::]:43210".parse().unwrap();
        assert_eq!(wake_address(v6_any), "[::1]:43210".parse().unwrap());

        let v6_specific: SocketAddr = "[2001:db8::1]:43210".parse().unwrap();
        assert_eq!(wake_address(v6_specific), v6_specific);
    }

    #[test]
    fn shutdown_wakes_acceptor_and_joins_workers_with_listener_clone_retained() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = HttpListenerHandle(Arc::new(listener));
        let retained_clone = server.clone();
        let mut acceptor = ConcurrentHttpAcceptor::spawn_with_config(
            server,
            HttpAcceptorConfig::new(2, 2, 2),
            None,
        );

        assert_eq!(
            acceptor.shutdown(Duration::from_secs(2)),
            ShutdownOutcome::Completed
        );
        // Stopping the accept loop is not equivalent to releasing the socket:
        // the public listener clone deliberately keeps the port bound.
        assert!(TcpListener::bind(address).is_err());
        drop(retained_clone);
        assert!(TcpListener::bind(address).is_ok());
    }

    #[test]
    fn legacy_completed_does_not_imply_ready_queue_was_drained() {
        let (_client, server) = connected_tcp_pair();
        let message = InboundHttpMessage {
            method: "GET".to_string(),
            path: "/queued".to_string(),
            token: String::new(),
            accept_language: String::new(),
            body: String::new(),
            reply: HttpReplyHandle(Arc::new(Mutex::new(HttpReplyInner {
                stream: Some(server),
            }))),
        };

        let (tx, rx) = std::sync::mpsc::channel();
        assert!(
            tx.send(AcceptorOutput::Legacy(ConcurrentHttpOutcome::Request(
                message
            )))
            .is_ok()
        );
        drop(tx);

        // Model the completed acceptor/parser lifecycle while one published message
        // remains in the legacy receive queue. Legacy mode has no admission guard
        // with which the shutdown coordinator could account for this message.
        let lifecycle = Arc::new(AcceptorLifecycle::new(
            "127.0.0.1:0".parse().unwrap(),
            0,
            None,
        ));
        recover_shutdown_lock(lifecycle.state.lock()).acceptor_stopped = true;
        let runtime = AcceptorRuntime {
            accept_thread: None,
            parser_threads: Vec::new(),
            lifecycle,
        };
        let mut acceptor = ConcurrentHttpAcceptor {
            rx,
            _runtime: runtime,
        };

        assert_eq!(
            acceptor.wait_shutdown(Duration::from_secs(1)),
            ShutdownOutcome::Completed
        );
        match acceptor.recv_outcome_timeout(Duration::ZERO).unwrap() {
            ConcurrentHttpOutcome::Request(message) => assert_eq!(message.path, "/queued"),
            ConcurrentHttpOutcome::Rejected(error) => {
                panic!("expected queued request, got rejection: {error}")
            }
            ConcurrentHttpOutcome::TimedOut => panic!("queued request was lost after Completed"),
        }
    }

    #[test]
    fn request_shutdown_is_nonblocking_and_consumer_can_observe_disconnect() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = HttpListenerHandle(Arc::new(listener));
        let mut acceptor = ConcurrentHttpAcceptor::spawn_with_config(
            server,
            HttpAcceptorConfig::new(1, 1, 1),
            None,
        );

        // Repeated requests coalesce while the single wake helper is active.
        for _ in 0..16 {
            acceptor.request_shutdown().unwrap();
        }
        assert!(
            acceptor
                .recv_outcome_timeout(Duration::from_secs(2))
                .is_err()
        );
        assert_eq!(
            acceptor.wait_shutdown(Duration::from_secs(1)),
            ShutdownOutcome::Completed
        );
    }

    #[test]
    fn shutdown_wakes_ipv6_acceptor_when_loopback_is_available() {
        let listener = match TcpListener::bind("[::1]:0") {
            Ok(listener) => listener,
            Err(_) => return, // IPv6 loopback is not enabled on every CI runner.
        };
        let server = HttpListenerHandle(Arc::new(listener));
        let mut acceptor = ConcurrentHttpAcceptor::spawn_with_config(
            server,
            HttpAcceptorConfig::new(1, 1, 1),
            None,
        );
        assert_eq!(
            acceptor.shutdown(Duration::from_secs(2)),
            ShutdownOutcome::Completed
        );
    }

    #[test]
    fn admitted_shutdown_waits_for_request_guards_after_stopping_acceptor() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = HttpListenerHandle(Arc::new(listener));
        let shutdown = GracefulShutdown::new();
        let guard = shutdown.try_enter_request().unwrap();
        let mut acceptor = ConcurrentHttpAcceptor::spawn_with_shutdown_config(
            server,
            HttpAcceptorConfig::new(1, 1, 1),
            None,
            shutdown,
        );

        acceptor.request_shutdown().unwrap();
        {
            let deadline = Instant::now() + Duration::from_secs(2);
            let mut state = recover_shutdown_lock(acceptor._runtime.lifecycle.state.lock());
            while !state.acceptor_stopped {
                let remaining = deadline.saturating_duration_since(Instant::now());
                assert!(
                    !remaining.is_zero(),
                    "acceptor did not complete the wake handshake before the test deadline"
                );
                let (next, timed_out) = recover_shutdown_lock(
                    acceptor
                        ._runtime
                        .lifecycle
                        .changed
                        .wait_timeout(state, remaining),
                );
                state = next;
                assert!(
                    !timed_out.timed_out() || state.acceptor_stopped,
                    "acceptor did not stop before the test deadline"
                );
            }
        }
        assert!(matches!(
            acceptor.wait_shutdown(Duration::from_millis(30)),
            ShutdownOutcome::TimedOut {
                acceptor_stopped: true,
                pending_parsers: 0,
                pending_requests: 1,
            }
        ));
        drop(guard);
        assert_eq!(
            acceptor.wait_shutdown(Duration::from_secs(1)),
            ShutdownOutcome::Completed
        );
    }

    #[test]
    fn admitted_shutdown_waits_for_request_guard_still_in_ready_queue() {
        let (mut client, server) = connected_tcp_pair();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();

        let shutdown = GracefulShutdown::new();
        let guard = shutdown.try_enter_request().expect("request admitted");
        shutdown.trigger();

        let message = InboundHttpMessage {
            method: "GET".to_string(),
            path: "/queued".to_string(),
            token: String::new(),
            accept_language: String::new(),
            body: String::new(),
            reply: HttpReplyHandle(Arc::new(Mutex::new(HttpReplyInner {
                stream: Some(server),
            }))),
        };
        let request = AdmittedInboundHttpMessage {
            message,
            _guard: guard,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(
            tx.send(AcceptorOutput::Admitted(
                AdmittedConcurrentHttpOutcome::Request(request)
            ))
            .is_ok()
        );
        drop(tx);

        // Model the acceptor and parser workers already stopped while the consumer
        // has not yet dequeued the admitted request from the ready queue.
        let lifecycle = Arc::new(AcceptorLifecycle::new(
            "127.0.0.1:0".parse().unwrap(),
            0,
            Some(shutdown.clone()),
        ));
        {
            let mut state = recover_shutdown_lock(lifecycle.state.lock());
            state.stop_requested = true;
            state.acceptor_stopped = true;
        }
        let runtime = AcceptorRuntime {
            accept_thread: None,
            parser_threads: Vec::new(),
            lifecycle,
        };
        let mut acceptor = AdmittedConcurrentHttpAcceptor {
            rx,
            _runtime: runtime,
        };

        assert_eq!(shutdown.in_flight_count(), 1);
        assert!(matches!(
            acceptor.wait_shutdown(Duration::from_millis(10)),
            ShutdownOutcome::TimedOut {
                acceptor_stopped: true,
                pending_parsers: 0,
                pending_requests: 1,
            }
        ));

        let request = match acceptor.recv_outcome_timeout(Duration::ZERO).unwrap() {
            AdmittedConcurrentHttpOutcome::Request(request) => request,
            AdmittedConcurrentHttpOutcome::Rejected(error) => {
                panic!("expected queued request, got rejection: {error}")
            }
            AdmittedConcurrentHttpOutcome::ShuttingDown => {
                panic!("queued admitted request was replaced by shutdown notification")
            }
            AdmittedConcurrentHttpOutcome::TimedOut => {
                panic!("queued admitted request was not available to the consumer")
            }
        };
        assert_eq!(request.message().path, "/queued");
        write_http_reply(request.message().reply.clone(), 200, "drained")
            .expect("consumer response should be sent");
        drop(request);

        assert_eq!(shutdown.in_flight_count(), 0);
        assert_eq!(
            acceptor.wait_shutdown(Duration::from_secs(1)),
            ShutdownOutcome::Completed
        );

        let mut wire = String::new();
        client.read_to_string(&mut wire).unwrap();
        assert!(wire.starts_with("HTTP/1.1 200 OK"));
        assert!(wire.ends_with("drained"));
    }

    #[test]
    fn terminal_accept_error_is_failure_while_interrupted_is_recoverable() {
        let interrupted = std::io::Error::from(std::io::ErrorKind::Interrupted);
        assert!(accept_error_failure(interrupted).is_none());

        let terminal = std::io::Error::from(std::io::ErrorKind::Other);
        let failure = accept_error_failure(terminal).expect("terminal accept error must fail");
        assert!(failure.starts_with("HTTP accept failed:"));
    }

    #[test]
    fn known_accept_failure_is_reported_before_waiting_for_pending_parsers() {
        let lifecycle = Arc::new(AcceptorLifecycle::new(
            "127.0.0.1:0".parse().unwrap(),
            1,
            None,
        ));
        {
            let mut state = recover_shutdown_lock(lifecycle.state.lock());
            state.stop_requested = true;
            state.failure = Some((
                ShutdownStage::StopAcceptor,
                "injected terminal accept failure".to_string(),
            ));
        }

        let mut runtime = AcceptorRuntime {
            accept_thread: None,
            parser_threads: Vec::new(),
            lifecycle,
        };
        assert_eq!(
            runtime.wait_shutdown(Duration::from_secs(1)),
            ShutdownOutcome::Failed {
                stage: ShutdownStage::StopAcceptor,
                error: "injected terminal accept failure".to_string(),
                acceptor_stopped: false,
                pending_parsers: 1,
                pending_requests: 0,
            }
        );
    }

    #[test]
    fn rejects_oversized_request_lines_and_header_blocks() {
        let long_target = "a".repeat(MAX_HTTP_LINE_BYTES);
        let request = format!("GET /{} HTTP/1.1\r\nHost: localhost\r\n\r\n", long_target);
        assert!(parse(request.as_bytes(), None).is_err());

        let mut request = String::from("GET / HTTP/1.1\r\nHost: localhost\r\n");
        for index in 0..MAX_HTTP_HEADER_COUNT {
            request.push_str(&format!("X-Test-{}: value\r\n", index));
        }
        request.push_str("\r\n");
        assert!(parse(request.as_bytes(), None).is_err());

        let large_value = "v".repeat(8_000);
        let mut request = String::from("GET / HTTP/1.1\r\nHost: localhost\r\n");
        for index in 0..9 {
            request.push_str(&format!("X-Large-{}: {}\r\n", index, large_value));
        }
        request.push_str("\r\n");
        assert!(parse(request.as_bytes(), None).is_err());
    }
}
