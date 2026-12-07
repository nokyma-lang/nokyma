//! # `nokyma-http` — Servidor y Cliente HTTP/1.1 Confinados por `NetCap`
//!
//! Incluye el token lineal [`HttpReplyHandle`], cuyo `Drop` envía automáticamente
//! `HTTP/1.1 500 Internal Server Error` si un handler aborta temprano sin responder.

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

pub fn send_http_request(
    cap: &NetCapData,
    method: &str,
    url: &str,
    body: Option<&str>,
    token: Option<&str>,
    max_body_bytes: Option<usize>,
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

    let mut stream = match TcpStream::connect(&host_port) {
        Ok(s) => s,
        Err(e) => {
            return HttpClientOutcome::Err(format!("Error conectando a '{}': {}", host_port, e))
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let payload = body.unwrap_or("");
    let auth_header = match token {
        Some(t) if !t.is_empty() => format!("X-Nokyma-Token: {}\r\n", t.replace(['\r', '\n'], "")),
        _ => String::new(),
    };
    let content_headers = if body.is_some() {
        format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        )
    } else {
        "Content-Length: 0\r\n".to_string()
    };

    let req = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\n{}{}Connection: close\r\n\r\n{}",
        method, path, host_port, auth_header, content_headers, payload
    );

    if let Err(e) = stream.write_all(req.as_bytes()) {
        return HttpClientOutcome::Err(format!("Error enviando petición HTTP: {}", e));
    }
    let _ = stream.flush();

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
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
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
        let _ = reader.read_to_end(&mut buf);
        if let Some(limit) = max_body_bytes {
            if buf.len() > limit {
                return HttpClientOutcome::Err(format!(
                    "Cuota de memoria excedida en HttpBody: solicitó {} elementos (máximo permitido: {})",
                    buf.len(),
                    limit
                ));
            }
        }
        String::from_utf8_lossy(&buf).to_string()
    };

    HttpClientOutcome::Ok {
        status,
        body: resp_body,
    }
}
