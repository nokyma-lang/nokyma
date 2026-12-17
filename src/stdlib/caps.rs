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
    JsonDoc(Arc<nokyma_json::JsonVal>),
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
        }
    }
}

pub fn try_call_caps(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "fs_sandbox" => Some(match args.first() {
            Some(Value::String(root)) => FsCapData::new_sandbox(root)
                .map(|cap| Value::Handle(NativeHandle::FsCap(Arc::new(cap)))),
            _ => Err("fs_sandbox espera (String)".into()),
        }),
        "fs_narrow" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Handle(NativeHandle::FsCap(cap))), Some(Value::String(subdir))) => cap
                .narrow(subdir)
                .map(|sub| Value::Handle(NativeHandle::FsCap(Arc::new(sub)))),
            _ => Err("fs_narrow espera (FsCap, String)".into()),
        }),
        "fs_readonly" => Some(match args.first() {
            Some(Value::Handle(NativeHandle::FsCap(cap))) => {
                Ok(Value::Handle(NativeHandle::FsCap(Arc::new(FsCapData {
                    root: cap.root.clone(),
                    read_only: true,
                }))))
            }
            _ => Err("fs_readonly espera (FsCap)".into()),
        }),
        "fs_is_readonly" => Some(match args.first() {
            Some(Value::Handle(NativeHandle::FsCap(cap))) => Ok(Value::Bool(cap.read_only)),
            _ => Err("fs_is_readonly espera (FsCap)".into()),
        }),
        "net_sandbox" => {
            Some(match args.first() {
                Some(Value::List(items)) => {
                    let mut set = HashSet::with_capacity(items.len());
                    for item in items {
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
                    Ok(Value::Handle(NativeHandle::NetCap(Arc::new(NetCapData {
                        allowed_endpoints: set,
                    }))))
                }
                _ => Err("net_sandbox espera (List[String])".into()),
            })
        }
        "net_narrow" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Handle(NativeHandle::NetCap(parent))), Some(Value::List(subset))) => {
                let mut eps = Vec::with_capacity(subset.len());
                for item in subset {
                    match item {
                        Value::String(ep) => eps.push(ep.clone()),
                        _ => return Some(Err("net_narrow espera List[String]".into())),
                    }
                }
                parent
                    .narrow(&eps)
                    .map(|n| Value::Handle(NativeHandle::NetCap(Arc::new(n))))
            }
            _ => Err("net_narrow espera (NetCap, List[String])".into()),
        }),
        "net_allows" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Handle(NativeHandle::NetCap(cap))), Some(Value::String(ep))) => {
                Ok(Value::Bool(cap.allows(ep)))
            }
            _ => Err("net_allows espera (NetCap, String)".into()),
        }),
        "env_sandbox" => {
            Some(match args.first() {
                Some(Value::List(items)) => {
                    let mut keys = HashSet::with_capacity(items.len());
                    for item in items {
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
                    Ok(Value::Handle(NativeHandle::EnvCap(Arc::new(EnvCapData {
                        allowed_keys: keys,
                    }))))
                }
                _ => Err("env_sandbox espera (List[String])".into()),
            })
        }
        "env_get_or" => Some(match (args.first(), args.get(1), args.get(2)) {
            (
                Some(Value::Handle(NativeHandle::EnvCap(cap))),
                Some(Value::String(key)),
                Some(Value::String(fallback)),
            ) => cap.get_or(key, fallback).map(Value::String),
            _ => Err("env_get_or espera (EnvCap, String, String)".into()),
        }),
        _ => None,
    }
}
