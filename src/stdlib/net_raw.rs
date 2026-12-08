//! Kernel mínimo de sockets TCP confinados por `NetCap` (Fase 10.2).
//! Permite escribir protocolos de red reales (HTTP/1.1, Redis RESP, SMTP, etc.)
//! 100% en Nokyma nativo (`std/*.nk`) sin tocar Rust.

use super::caps::NativeHandle;
use crate::runtime::vm::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn try_call_tcp(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "tcp_connect" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Handle(NativeHandle::NetCap(cap))), Some(Value::String(addr))) => {
                if !cap.allows(addr) {
                    return Some(Err(format!(
                        "NetCap violation in tcp_connect: endpoint '{}' not in allowlist",
                        addr
                    )));
                }
                let stream = match TcpStream::connect(addr) {
                    Ok(s) => s,
                    Err(e) => return Some(Err(format!("tcp_connect('{}') failed: {}", addr, e))),
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                Ok(Value::Handle(NativeHandle::TcpConn(Arc::new(Mutex::new(
                    Some(stream),
                )))))
            }
            _ => Err("tcp_connect expects (NetCap, String)".into()),
        }),
        "tcp_write" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Handle(NativeHandle::TcpConn(conn))), Some(Value::String(data))) => {
                let mut guard = conn.lock().unwrap();
                let stream = match guard.as_mut() {
                    Some(s) => s,
                    None => return Some(Err("tcp_write: connection already closed".into())),
                };
                match stream
                    .write_all(data.as_bytes())
                    .and_then(|_| stream.flush())
                {
                    Ok(()) => Ok(Value::Int(data.len() as i64)),
                    Err(e) => Err(format!("tcp_write failed: {}", e)),
                }
            }
            _ => Err("tcp_write expects (TcpConn, String)".into()),
        }),
        "tcp_read" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Handle(NativeHandle::TcpConn(conn))), Some(Value::Int(max_bytes))) => {
                let mut guard = conn.lock().unwrap();
                let stream = match guard.as_mut() {
                    Some(s) => s,
                    None => return Some(Err("tcp_read: connection already closed".into())),
                };
                let cap = (*max_bytes).clamp(1, 1_048_576) as usize;
                let mut buf = vec![0u8; cap];
                match stream.read(&mut buf) {
                    Ok(n) => {
                        buf.truncate(n);
                        Ok(Value::String(String::from_utf8_lossy(&buf).to_string()))
                    }
                    Err(e) => Err(format!("tcp_read failed: {}", e)),
                }
            }
            _ => Err("tcp_read expects (TcpConn, Int)".into()),
        }),
        "tcp_close" => Some(match args.first() {
            Some(Value::Handle(NativeHandle::TcpConn(conn))) => {
                if let Ok(mut guard) = conn.lock() {
                    *guard = None;
                }
                Ok(Value::Unit)
            }
            _ => Err("tcp_close expects (TcpConn)".into()),
        }),
        _ => None,
    }
}
