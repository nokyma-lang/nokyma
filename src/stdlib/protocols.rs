pub use nokyma_email::{EmailCapData, EmailCapHandle};
pub use nokyma_sftp::SftpCapData;

use super::caps::{FsCapData, NativeHandle, NetCapData};
use crate::runtime::vm::{Value, VmLimits};
use std::collections::HashSet;
use std::sync::Arc;

fn borrow_net<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a NetCapData, String> {
    match val {
        Some(Value::Handle(NativeHandle::NetCap(c))) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba NetCap", fn_name)),
    }
}

fn borrow_fs_arc<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a Arc<FsCapData>, String> {
    match val {
        Some(Value::Handle(NativeHandle::FsCap(c))) => Ok(c),
        _ => Err(format!("{}: se esperaba FsCap", fn_name)),
    }
}

pub fn try_call_protocols(
    func_name: &str,
    args: &[Value],
    limits: &VmLimits,
) -> Option<Result<Value, String>> {
    match func_name {
        "sftp_connect" => Some({
            let net = match borrow_net(args.first(), "sftp_connect") {
                Ok(n) => n,
                Err(e) => return Some(Err(e)),
            };
            let endpoint = match args.get(1) {
                Some(Value::String(ep)) => ep.clone(),
                _ => return Some(Err("sftp_connect espera (NetCap, String, FsCap)".into())),
            };
            let fs_cap = match borrow_fs_arc(args.get(2), "sftp_connect") {
                Ok(f) => Arc::clone(f),
                Err(e) => return Some(Err(e)),
            };
            SftpCapData::connect(net, endpoint, fs_cap)
                .map(|c| Value::Handle(NativeHandle::SftpCap(Arc::new(c))))
        }),
        "sftp_put" => Some(match (args.first(), args.get(1), args.get(2)) {
            (
                Some(Value::Handle(NativeHandle::SftpCap(sftp))),
                Some(Value::String(remote_path)),
                Some(Value::String(content)),
            ) => {
                if let Err(e) = limits.check_alloc(content.len(), "SftpUpload") {
                    return Some(Err(e));
                }
                sftp.put_verified(remote_path, content).map(Value::Bool)
            }
            _ => Err("sftp_put espera (SftpCap, String, String)".into()),
        }),
        "sftp_get" => Some(match (args.first(), args.get(1)) {
            (
                Some(Value::Handle(NativeHandle::SftpCap(sftp))),
                Some(Value::String(remote_path)),
            ) => sftp
                .get_verified(remote_path, limits.max_collection_items)
                .map(Value::String),
            _ => Err("sftp_get espera (SftpCap, String)".into()),
        }),
        "sftp_list" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Handle(NativeHandle::SftpCap(sftp))), Some(Value::String(rel_dir))) => {
                sftp.list_files(rel_dir)
                    .map(|files| Value::List(files.into_iter().map(Value::String).collect()))
            }
            _ => Err("sftp_list espera (SftpCap, String)".into()),
        }),
        "email_sandbox" => Some({
            let net = match borrow_net(args.first(), "email_sandbox") {
                Ok(n) => n,
                Err(e) => return Some(Err(e)),
            };
            let smtp_ep = match args.get(1) {
                Some(Value::String(s)) => s.clone(),
                _ => {
                    return Some(Err(
                        "email_sandbox espera (NetCap, String, List[String], FsCap)".into(),
                    ));
                }
            };
            let domains =
                match args.get(2) {
                    Some(Value::List(items)) => {
                        let mut set = HashSet::new();
                        for item in items {
                            match item {
                                Value::String(d) if !d.trim().is_empty() => {
                                    set.insert(d.trim().to_ascii_lowercase());
                                }
                                _ => return Some(Err(
                                    "email_sandbox: dominios permitidos deben ser String no vacíos"
                                        .into(),
                                )),
                            }
                        }
                        set
                    }
                    _ => return Some(Err("email_sandbox espera List[String] en arg 3".into())),
                };
            let spool = match borrow_fs_arc(args.get(3), "email_sandbox") {
                Ok(f) => Arc::clone(f),
                Err(e) => return Some(Err(e)),
            };
            EmailCapHandle::sandbox(net, smtp_ep, domains, spool)
                .map(|c| Value::Handle(NativeHandle::EmailCap(c)))
        }),
        "email_send" => Some(
            match (args.first(), args.get(1), args.get(2), args.get(3)) {
                (
                    Some(Value::Handle(NativeHandle::EmailCap(cap))),
                    Some(Value::String(to_addr)),
                    Some(Value::String(subject)),
                    Some(Value::String(body)),
                ) => cap.send(to_addr, subject, body).map(Value::Bool),
                _ => Err("email_send espera (EmailCap, String, String, String)".into()),
            },
        ),
        "email_sent_count" => Some(match args.first() {
            Some(Value::Handle(NativeHandle::EmailCap(cap))) => {
                Ok(Value::Int(cap.sent_count() as i64))
            }
            _ => Err("email_sent_count espera (EmailCap)".into()),
        }),
        "sftp_connect_try" | "sftp_put_try" | "sftp_get_try" | "sftp_list_try"
        | "email_sandbox_try" | "email_send_try" => {
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let base = func_name.strip_suffix("_try").unwrap();
            let outcome = match try_call_protocols(base, args, limits) {
                Some(Ok(v)) => Ok(v),
                Some(Err(e)) => Err(DriverFailure::from_message(func_name, &e)),
                None => Err(DriverFailure::new(
                    ErrorKind::Internal,
                    func_name,
                    "missing base protocol handler",
                )),
            };
            Some(Ok(into_result_value(outcome)))
        }
        _ => None,
    }
}
