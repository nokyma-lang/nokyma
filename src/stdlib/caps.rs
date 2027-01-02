pub use nokyma_sec::caps::{EnvCapData, FsCapData, NetCapData};

use crate::runtime::vm::Value;
use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

/// Opaque cloneable language-level handle to a task cancellation context.
#[derive(Clone)]
pub struct CancellationTokenHandle {
    pub(crate) token: crate::runtime::vm::concurrency::CancellationToken,
}

/// Contenedor extensible de capacidades y recursos nativos compartidos entre hilos y crates oficiales.
#[derive(Clone)]
pub enum NativeHandle {
    FsCap(Arc<FsCapData>),
    NetCap(Arc<NetCapData>),
    EnvCap(Arc<EnvCapData>),
    ConfigCap(Arc<nokyma_sec::ConfigCapData>),
    JsonDoc(Arc<crate::runtime::vm::TrackedJsonDoc>),
    Matrix(nokyma_tensor::MatrixData),
    KvStore(nokyma_kv::KvStoreHandle),
    KvTx(nokyma_kv::KvTxHandle),
    HttpListener(nokyma_http::HttpListenerHandle),
    HttpReply(nokyma_http::HttpReplyHandle),
    QueueCap(nokyma_queue::QueueCapHandle),
    QueueMsg(nokyma_queue::QueueMsgHandle),
    SftpCap(Arc<nokyma_sftp::SftpCapData>),
    EmailCap(nokyma_email::EmailCapHandle),
    PgCap(Arc<nokyma_postgres::PgCapData>),
    PgTx(nokyma_postgres::PgTxHandle),
    MongoCap(Arc<nokyma_mongodb::MongoCapData>),
    ClockCap(Option<i64>),
    Money(nokyma_i18n::money::Money),
    TcpConn(Arc<std::sync::Mutex<Option<std::net::TcpStream>>>),
    CancellationToken(CancellationTokenHandle),
    RandCap(Arc<std::sync::Mutex<RandCapSource>>),
    StdioCap,
    SignCap(Arc<[u8; 32]>),
}

pub enum RandCapSource {
    System,
    Seeded(u64),
}

impl RandCapSource {
    fn fill_bytes(&mut self, buf: &mut [u8]) -> Result<(), String> {
        match self {
            RandCapSource::System => {
                use std::io::Read;
                let mut f = std::fs::File::open("/dev/urandom")
                    .map_err(|e| format!("RandCap OS entropy unavailable: {}", e))?;
                f.read_exact(buf)
                    .map_err(|e| format!("RandCap OS entropy read failed: {}", e))
            }
            RandCapSource::Seeded(state) => {
                for chunk in buf.chunks_mut(8) {
                    let word = splitmix64_next(state);
                    let bytes = word.to_le_bytes();
                    chunk.copy_from_slice(&bytes[..chunk.len()]);
                }
                Ok(())
            }
        }
    }

    fn next_u64(&mut self) -> Result<u64, String> {
        let mut b = [0u8; 8];
        self.fill_bytes(&mut b)?;
        Ok(u64::from_le_bytes(b))
    }
}

fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl fmt::Debug for NativeHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NativeHandle::FsCap(c) => {
                write!(f, "FsCap(root={:?}, ro={})", c.root.display(), c.read_only)
            }
            NativeHandle::NetCap(c) => write!(f, "NetCap({} endpoints)", c.allowed_endpoints.len()),
            NativeHandle::EnvCap(c) => write!(f, "EnvCap({} keys)", c.allowed_keys.len()),
            NativeHandle::ConfigCap(c) => write!(f, "ConfigCap(stage={})", c.stage),
            NativeHandle::JsonDoc(_) => write!(f, "JsonDoc(<parsed>)"),
            NativeHandle::Matrix(m) => write!(f, "Matrix({}x{})", m.rows, m.cols),
            NativeHandle::KvStore(_) => write!(f, "KvStore(<open>)"),
            NativeHandle::KvTx(_) => write!(f, "KvTx(<active>)"),
            NativeHandle::HttpListener(_) => write!(f, "HttpListener(<bound>)"),
            NativeHandle::HttpReply(_) => write!(f, "HttpReply(<pending>)"),
            NativeHandle::QueueCap(_) => write!(f, "QueueCap(<open>)"),
            NativeHandle::QueueMsg(_) => write!(f, "QueueMsg(<leased>)"),
            NativeHandle::SftpCap(s) => write!(f, "SftpCap({})", s.endpoint),
            NativeHandle::EmailCap(e) => write!(f, "EmailCap({})", e.0.smtp_endpoint),
            NativeHandle::PgCap(p) => write!(f, "PgCap({}/{})", p.endpoint, p.database),
            NativeHandle::PgTx(_) => write!(f, "PgTx(<active>)"),
            NativeHandle::MongoCap(m) => write!(f, "MongoCap({}/{})", m.endpoint, m.database),
            NativeHandle::ClockCap(None) => write!(f, "ClockCap(system)"),
            NativeHandle::ClockCap(Some(ms)) => write!(f, "ClockCap(fixed={})", ms),
            NativeHandle::Money(m) => write!(
                f,
                "Money({} {})",
                nokyma_i18n::money::money_to_decimal_string(m),
                m.currency_code()
            ),
            NativeHandle::TcpConn(_) => write!(f, "TcpConn(<socket>)"),
            NativeHandle::CancellationToken(_) => write!(f, "CancellationToken(<opaque>)"),
            NativeHandle::RandCap(_) => write!(f, "RandCap(<entropy>)"),
            NativeHandle::StdioCap => write!(f, "StdioCap(<stdio>)"),
            NativeHandle::SignCap(_) => write!(f, "SignCap(<redacted>)"),
        }
    }
}

pub fn try_call_caps(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "rand_system" => Some(if args.is_empty() {
            Ok(Value::handle(NativeHandle::RandCap(Arc::new(
                std::sync::Mutex::new(RandCapSource::System),
            ))))
        } else {
            Err("rand_system expects 0 arguments".into())
        }),
        "rand_seeded" => Some(match args.first() {
            Some(Value::Int(seed)) => Ok(Value::handle(NativeHandle::RandCap(Arc::new(
                std::sync::Mutex::new(RandCapSource::Seeded(*seed as u64)),
            )))),
            _ => Err("rand_seeded expects (Int)".into()),
        }),
        "random_int" => Some(
            match (
                args.first().and_then(Value::as_handle),
                args.get(1),
                args.get(2),
            ) {
                (Some(NativeHandle::RandCap(rng)), Some(Value::Int(lo)), Some(Value::Int(hi))) => {
                    if *lo >= *hi {
                        return Some(Err(format!(
                            "random_int: invalid range [{}..{}) (min must be < max)",
                            lo, hi
                        )));
                    }
                    let span = (*hi as i128 - *lo as i128) as u64;
                    let mut guard = rng.lock().unwrap();
                    // Rejection sampling for unbiased uniform range
                    let threshold = u64::MAX - (u64::MAX % span);
                    loop {
                        match guard.next_u64() {
                            Ok(r) => {
                                if span == 1 {
                                    return Some(Ok(Value::Int(*lo)));
                                }
                                if r < threshold {
                                    let offset = (r % span) as i128;
                                    return Some(Ok(Value::Int((*lo as i128 + offset) as i64)));
                                }
                            }
                            Err(e) => return Some(Err(e)),
                        }
                    }
                }
                _ => Err("random_int expects (borrow RandCap, Int, Int)".into()),
            },
        ),
        "random_hex" => Some(
            match (args.first().and_then(Value::as_handle), args.get(1)) {
                (Some(NativeHandle::RandCap(rng)), Some(Value::Int(n_bytes))) => {
                    if *n_bytes < 0 || *n_bytes > 4096 {
                        return Some(Err(format!(
                            "random_hex: byte count {} out of allowed range 0..=4096",
                            n_bytes
                        )));
                    }
                    let mut buf = vec![0u8; *n_bytes as usize];
                    let mut guard = rng.lock().unwrap();
                    guard
                        .fill_bytes(&mut buf)
                        .map(|_| Value::from_string(nokyma_sec::bytes_to_hex(&buf)))
                }
                _ => Err("random_hex expects (borrow RandCap, Int)".into()),
            },
        ),
        "uuid_v4" => Some(match args.first().and_then(Value::as_handle) {
            Some(NativeHandle::RandCap(rng)) => {
                let mut b = [0u8; 16];
                let mut guard = rng.lock().unwrap();
                if let Err(e) = guard.fill_bytes(&mut b) {
                    return Some(Err(e));
                }
                b[6] = (b[6] & 0x0F) | 0x40; // version 4
                b[8] = (b[8] & 0x3F) | 0x80; // RFC 4122 variant
                let h = nokyma_sec::bytes_to_hex(&b);
                Ok(Value::from_string(format!(
                    "{}-{}-{}-{}-{}",
                    &h[0..8],
                    &h[8..12],
                    &h[12..16],
                    &h[16..20],
                    &h[20..32]
                )))
            }
            _ => Err("uuid_v4 expects (borrow RandCap)".into()),
        }),
        "stdio_cap" => Some(if args.is_empty() {
            Ok(Value::handle(NativeHandle::StdioCap))
        } else {
            Err("stdio_cap expects 0 arguments".into())
        }),
        "stdio_read_line_opt" => Some(match args.first().and_then(Value::as_handle) {
            Some(NativeHandle::StdioCap) => {
                let mut line = String::new();
                match std::io::stdin().read_line(&mut line) {
                    Ok(0) => Ok(Value::enum_val("Option", "None", vec![])),
                    Ok(_) => {
                        let trimmed = line.trim_end_matches(['\r', '\n']).to_string();
                        Ok(Value::enum_val(
                            "Option",
                            "Some",
                            vec![Value::from_string(trimmed)],
                        ))
                    }
                    Err(e) => Err(format!("stdio_read_line_opt failed: {}", e)),
                }
            }
            _ => Err("stdio_read_line_opt expects (borrow StdioCap)".into()),
        }),
        "fs_sandbox" => Some(match args.first() {
            Some(Value::String(root)) => FsCapData::new_sandbox(root)
                .map(|cap| Value::handle(NativeHandle::FsCap(Arc::new(cap)))),
            _ => Err("fs_sandbox espera (String)".into()),
        }),
        "fs_narrow" => Some(
            match (args.first().and_then(Value::as_handle), args.get(1)) {
                (Some(NativeHandle::FsCap(cap)), Some(Value::String(subdir))) => cap
                    .narrow(subdir)
                    .map(|sub| Value::handle(NativeHandle::FsCap(Arc::new(sub)))),
                _ => Err("fs_narrow espera (FsCap, String)".into()),
            },
        ),
        "fs_readonly" => Some(match args.first().and_then(Value::as_handle) {
            Some(NativeHandle::FsCap(cap)) => {
                Ok(Value::handle(NativeHandle::FsCap(Arc::new(FsCapData {
                    root: cap.root.clone(),
                    read_only: true,
                }))))
            }
            _ => Err("fs_readonly espera (FsCap)".into()),
        }),
        "fs_is_readonly" => Some(match args.first().and_then(Value::as_handle) {
            Some(NativeHandle::FsCap(cap)) => Ok(Value::Bool(cap.read_only)),
            _ => Err("fs_is_readonly espera (FsCap)".into()),
        }),
        "net_sandbox" => {
            Some(match args.first() {
                Some(Value::List(items)) => {
                    let mut set = HashSet::with_capacity(items.len());
                    for item in items.iter() {
                        match item {
                            Value::String(ep) if !ep.trim().is_empty() => {
                                set.insert(ep.trim().to_ascii_lowercase());
                            }
                            _ => return Some(Err(
                                "net_sandbox: cada endpoint permitido debe ser un String no vacío"
                                    .into(),
                            )),
                        }
                    }
                    Ok(Value::handle(NativeHandle::NetCap(Arc::new(NetCapData {
                        allowed_endpoints: set,
                    }))))
                }
                _ => Err("net_sandbox espera (List[String])".into()),
            })
        }
        "net_narrow" => Some(
            match (args.first().and_then(Value::as_handle), args.get(1)) {
                (Some(NativeHandle::NetCap(parent)), Some(Value::List(subset))) => {
                    let mut eps = Vec::with_capacity(subset.len());
                    for item in subset.iter() {
                        match item {
                            Value::String(ep) => eps.push(ep.as_ref().clone()),
                            _ => return Some(Err("net_narrow espera List[String]".into())),
                        }
                    }
                    parent
                        .narrow(&eps)
                        .map(|n| Value::handle(NativeHandle::NetCap(Arc::new(n))))
                }
                _ => Err("net_narrow espera (NetCap, List[String])".into()),
            },
        ),
        "net_allows" => Some(
            match (args.first().and_then(Value::as_handle), args.get(1)) {
                (Some(NativeHandle::NetCap(cap)), Some(Value::String(ep))) => {
                    Ok(Value::Bool(cap.allows(ep)))
                }
                _ => Err("net_allows espera (NetCap, String)".into()),
            },
        ),
        "env_sandbox" => {
            Some(match args.first() {
                Some(Value::List(items)) => {
                    let mut keys = HashSet::with_capacity(items.len());
                    for item in items.iter() {
                        match item {
                            Value::String(k) if !k.trim().is_empty() => {
                                keys.insert(k.trim().to_string());
                            }
                            _ => return Some(Err(
                                "env_sandbox: cada nombre de variable debe ser un String no vacío"
                                    .into(),
                            )),
                        }
                    }
                    Ok(Value::handle(NativeHandle::EnvCap(Arc::new(EnvCapData {
                        allowed_keys: keys,
                    }))))
                }
                _ => Err("env_sandbox espera (List[String])".into()),
            })
        }
        "env_narrow" => Some(
            match (args.first().and_then(Value::as_handle), args.get(1)) {
                (Some(NativeHandle::EnvCap(cap)), Some(Value::List(items))) => {
                    let mut narrowed = HashSet::with_capacity(items.len());
                    for item in items.iter() {
                        match item {
                            Value::String(k) if !k.trim().is_empty() => {
                                let key = k.trim();
                                if !cap.allowed_keys.contains(key) {
                                    return Some(Err(format!(
                                        "Violación de atenuación EnvCap: '{}' no está autorizada por la capacidad padre",
                                        key
                                    )));
                                }
                                narrowed.insert(key.to_string());
                            }
                            _ => {
                                return Some(Err(
                                    "env_narrow: cada nombre de variable debe ser un String no vacío"
                                        .into(),
                                ));
                            }
                        }
                    }
                    Ok(Value::handle(NativeHandle::EnvCap(Arc::new(EnvCapData {
                        allowed_keys: narrowed,
                    }))))
                }
                _ => Err("env_narrow espera (EnvCap, List[String])".into()),
            },
        ),
        "env_get_or" => Some(
            match (
                args.first().and_then(Value::as_handle),
                args.get(1),
                args.get(2),
            ) {
                (
                    Some(NativeHandle::EnvCap(cap)),
                    Some(Value::String(key)),
                    Some(Value::String(fallback)),
                ) => cap.get_or(key, fallback).map(Value::from_string),
                _ => Err("env_get_or espera (EnvCap, String, String)".into()),
            },
        ),
        _ => None,
    }
}
