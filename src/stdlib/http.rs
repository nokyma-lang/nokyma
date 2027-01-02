pub use nokyma_http::{
    HttpClientOutcome, HttpListenerHandle, HttpReplyHandle, HttpReplyInner, accept_http_once,
    bind_http_listener, parse_http_url, send_http_request, write_http_reply,
    write_http_reply_bytes,
};

use super::caps::{FsCapData, NativeHandle, NetCapData};
use crate::runtime::vm::{Value, VmLimits};

fn borrow_net<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a NetCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::NetCap(c)) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba NetCap", fn_name)),
    }
}

fn borrow_fs<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a FsCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::FsCap(c)) => Ok(c.as_ref()),
        _ => Err(format!("{}: expected FsCap", fn_name)),
    }
}

fn dispatch_http_or_https(
    cap: &NetCapData,
    method: &str,
    url: &str,
    body: Option<&str>,
    token: Option<&str>,
    max_bytes: Option<usize>,
) -> HttpClientOutcome {
    if url.starts_with("https://") {
        nokyma_http::send_https_request(cap, method, url, body, token, None, max_bytes)
    } else {
        send_http_request(cap, method, url, body, token, max_bytes)
    }
}

fn outcome_to_val(outcome: HttpClientOutcome) -> Value {
    match outcome {
        HttpClientOutcome::Ok { status, body } => Value::enum_val(
            "HttpResult",
            "HttpOk",
            vec![Value::Int(status), Value::from_string(body)],
        ),
        HttpClientOutcome::Err(reason) => {
            Value::enum_val("HttpResult", "HttpErr", vec![Value::from_string(reason)])
        }
    }
}

pub fn try_call_http(
    func_name: &str,
    mut args: Vec<Value>,
    limits: &VmLimits,
) -> Option<Result<Value, String>> {
    let max_bytes = limits.max_collection_items;
    match func_name {
        "http_listen" => Some({
            let cap = match borrow_net(args.first(), "http_listen") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match args.get(1) {
                Some(Value::String(addr)) => bind_http_listener(cap, addr)
                    .map(|l| Value::handle(NativeHandle::HttpListener(l))),
                _ => Err("http_listen espera (NetCap, String)".into()),
            }
        }),
        "http_listener_addr" => Some(match args.first().and_then(Value::as_handle) {
            Some(NativeHandle::HttpListener(srv)) => srv
                .0
                .local_addr()
                .map(|a| Value::from_string(a.to_string()))
                .map_err(|e| format!("Error obteniendo dirección de listener: {}", e)),
            _ => Err("http_listener_addr espera (HttpListener)".into()),
        }),
        "http_accept_once" => Some({
            let srv = match args.first().and_then(Value::as_handle) {
                Some(NativeHandle::HttpListener(s)) => s,
                _ => return Some(Err("http_accept_once espera (HttpListener)".into())),
            };
            accept_http_once(srv, max_bytes).map(|msg| {
                Value::enum_val(
                    "HttpInbound",
                    "HttpReq",
                    vec![
                        Value::from_string(msg.method),
                        Value::from_string(msg.path),
                        Value::from_string(msg.token),
                        Value::from_string(msg.body),
                        Value::handle(NativeHandle::HttpReply(msg.reply)),
                    ],
                )
            })
        }),
        "http_accept_req" => Some(
            accept_request(&args, max_bytes, &|| false).map(|v| v.expect("uncancellable accept")),
        ),
        "http_respond" => Some({
            if args.len() != 3 {
                return Some(Err(
                    "http_respond espera (unique HttpReply, Int, String)".into()
                ));
            }
            let body = match args.pop() {
                Some(Value::String(s)) => s,
                _ => return Some(Err("http_respond: body debe ser String".into())),
            };
            let status = match args.pop() {
                Some(Value::Int(code)) => code,
                _ => return Some(Err("http_respond: status debe ser Int".into())),
            };
            let reply = match args.pop().as_ref().and_then(Value::as_handle) {
                Some(NativeHandle::HttpReply(r)) => r.clone(),
                _ => return Some(Err("http_respond: se esperaba unique HttpReply".into())),
            };
            write_http_reply(reply, status, &body).map(|_| Value::Bool(true))
        }),
        "http_respond_typed" => Some({
            if args.len() != 4 {
                return Some(Err(
                    "http_respond_typed expects (unique HttpReply, Int, String, String)".into(),
                ));
            }
            let body = match args.pop() {
                Some(Value::String(s)) => s,
                _ => return Some(Err("http_respond_typed: body must be String".into())),
            };
            let content_type = match args.pop() {
                Some(Value::String(ct)) => ct,
                _ => return Some(Err("http_respond_typed: content_type must be String".into())),
            };
            let status = match args.pop() {
                Some(Value::Int(code)) => code,
                _ => return Some(Err("http_respond_typed: status must be Int".into())),
            };
            let reply = match args.pop().as_ref().and_then(Value::as_handle) {
                Some(NativeHandle::HttpReply(r)) => r.clone(),
                _ => return Some(Err("http_respond_typed: expected unique HttpReply".into())),
            };
            write_http_reply_bytes(reply, status, &content_type, &[], body.as_bytes())
                .map(|_| Value::Bool(true))
        }),
        "http_respond_file_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let outcome = (|| {
                if args.len() != 5 {
                    return Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "http_respond_file_try",
                        "expects (unique HttpReply, Int, String, borrow FsCap, String)",
                    ));
                }
                let rel_path = match args.pop() {
                    Some(Value::String(p)) => p,
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            "http_respond_file_try",
                            "rel_path must be String",
                        ));
                    }
                };
                let fs_val = args.pop();
                let fs_cap = borrow_fs(fs_val.as_ref(), "http_respond_file_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::PermissionDenied, "http_respond_file_try", e)
                })?;
                let content_type = match args.pop() {
                    Some(Value::String(ct)) => ct,
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            "http_respond_file_try",
                            "content_type must be String",
                        ));
                    }
                };
                let status = match args.pop() {
                    Some(Value::Int(code)) => code,
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            "http_respond_file_try",
                            "status must be Int",
                        ));
                    }
                };
                let reply = match args.pop().as_ref().and_then(Value::as_handle) {
                    Some(NativeHandle::HttpReply(r)) => r.clone(),
                    _ => {
                        return Err(DriverFailure::new(
                            ErrorKind::InvalidInput,
                            "http_respond_file_try",
                            "expected unique HttpReply",
                        ));
                    }
                };
                let target = fs_cap
                    .resolve_confined(&rel_path, false)
                    .map_err(|e| DriverFailure::from_message("http_respond_file_try", &e))?;
                let raw = std::fs::read(&target).map_err(|e| {
                    DriverFailure::from_message(
                        "http_respond_file_try",
                        &format!("Error reading '{}': {}", rel_path, e),
                    )
                })?;
                limits
                    .check_alloc(raw.len(), "HttpFileStream")
                    .map_err(|e| {
                        DriverFailure::new(ErrorKind::ResourceExhausted, "http_respond_file_try", e)
                    })?;
                write_http_reply_bytes(
                    reply,
                    status,
                    &content_type,
                    &[("Cache-Control", "public, max-age=3600")],
                    &raw,
                )
                .map(|_| Value::Bool(true))
                .map_err(|e| DriverFailure::from_message("http_respond_file_try", &e))
            })();
            Ok(into_result_value(outcome))
        }),
        "http_json" => Some({
            if args.len() != 3 {
                return Some(Err(
                    "http_json espera (unique HttpReply, Int, Struct | List[Struct])".into(),
                ));
            }
            let payload = args.pop().unwrap();
            let status = match args.pop() {
                Some(Value::Int(code)) => code,
                _ => return Some(Err("http_json: status debe ser Int".into())),
            };
            let reply = match args.pop().as_ref().and_then(Value::as_handle) {
                Some(NativeHandle::HttpReply(r)) => r.clone(),
                _ => return Some(Err("http_json: se esperaba unique HttpReply".into())),
            };
            let body = super::json::value_to_canonical_json(&payload);
            write_http_reply(reply, status, &body).map(|_| Value::Unit)
        }),
        "http_get" => Some({
            let cap = match borrow_net(args.first(), "http_get") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match args.get(1) {
                Some(Value::String(url)) => Ok(outcome_to_val(dispatch_http_or_https(
                    cap, "GET", url, None, None, max_bytes,
                ))),
                _ => Err("http_get espera (NetCap, String)".into()),
            }
        }),
        "http_post_json" | "http_put_json" => Some({
            let cap = match borrow_net(args.first(), func_name) {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            let method = if func_name == "http_post_json" {
                "POST"
            } else {
                "PUT"
            };
            match (args.get(1), args.get(2), args.get(3)) {
                (
                    Some(Value::String(url)),
                    Some(Value::String(json_body)),
                    Some(Value::String(token)),
                ) => Ok(outcome_to_val(dispatch_http_or_https(
                    cap,
                    method,
                    url,
                    Some(json_body),
                    Some(token),
                    max_bytes,
                ))),
                _ => Err(format!(
                    "{} espera (NetCap, String, String, String)",
                    func_name
                )),
            }
        }),
        "http_delete" => Some({
            let cap = match borrow_net(args.first(), "http_delete") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match (args.get(1), args.get(2)) {
                (Some(Value::String(url)), Some(Value::String(token))) => Ok(outcome_to_val(
                    dispatch_http_or_https(cap, "DELETE", url, None, Some(token), max_bytes),
                )),
                _ => Err("http_delete espera (NetCap, String, String)".into()),
            }
        }),
        "http_request" => Some({
            let cap = match borrow_net(args.first(), "http_request") {
                Ok(c) => c,
                Err(e) => return Some(Err(e)),
            };
            match (args.get(1), args.get(2), args.get(3), args.get(4)) {
                (
                    Some(Value::String(method)),
                    Some(Value::String(url)),
                    Some(Value::String(body)),
                    Some(Value::String(token)),
                ) => {
                    let body_opt = if body.is_empty() {
                        None
                    } else {
                        Some(body.as_str())
                    };
                    Ok(outcome_to_val(dispatch_http_or_https(
                        cap,
                        method,
                        url,
                        body_opt,
                        Some(token),
                        max_bytes,
                    )))
                }
                _ => Err("http_request espera (NetCap, String, String, String, String)".into()),
            }
        }),
        "http_get_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let cap = borrow_net(args.first(), "http_get_try")
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, "http_get_try", e))?;
                match args.get(1) {
                    Some(Value::String(url)) => {
                        match dispatch_http_or_https(cap, "GET", url, None, None, max_bytes) {
                            HttpClientOutcome::Ok { body, .. } => Ok(Value::from_string(body)),
                            HttpClientOutcome::Err(reason) => {
                                Err(DriverFailure::from_message("http_get_try", &reason))
                            }
                        }
                    }
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "http_get_try",
                        "expects (NetCap, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "http_post_json_try" | "http_put_json_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let method = if func_name == "http_post_json_try" {
                "POST"
            } else {
                "PUT"
            };
            let res = (|| {
                let cap = borrow_net(args.first(), func_name)
                    .map_err(|e| DriverFailure::new(ErrorKind::InvalidInput, func_name, e))?;
                match (args.get(1), args.get(2)) {
                    (Some(Value::String(url)), Some(Value::String(json_body))) => {
                        let token = match args.get(3) {
                            Some(Value::String(t)) if !t.is_empty() => Some(t.as_str()),
                            _ => None,
                        };
                        match dispatch_http_or_https(
                            cap,
                            method,
                            url,
                            Some(json_body),
                            token,
                            max_bytes,
                        ) {
                            HttpClientOutcome::Ok { body, .. } => Ok(Value::from_string(body)),
                            HttpClientOutcome::Err(reason) => {
                                Err(DriverFailure::from_message(func_name, &reason))
                            }
                        }
                    }
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        func_name,
                        "expects (borrow NetCap, String, String[, String])",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "http_delete_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let cap = borrow_net(args.first(), "http_delete_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "http_delete_try", e)
                })?;
                match (args.get(1), args.get(2)) {
                    (Some(Value::String(url)), Some(Value::String(token))) => {
                        let tok = if token.is_empty() {
                            None
                        } else {
                            Some(token.as_str())
                        };
                        match dispatch_http_or_https(cap, "DELETE", url, None, tok, max_bytes) {
                            HttpClientOutcome::Ok { body, .. } => Ok(Value::from_string(body)),
                            HttpClientOutcome::Err(reason) => {
                                Err(DriverFailure::from_message("http_delete_try", &reason))
                            }
                        }
                    }
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "http_delete_try",
                        "expects (borrow NetCap, String, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "http_request_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let cap = borrow_net(args.first(), "http_request_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "http_request_try", e)
                })?;
                match (args.get(1), args.get(2), args.get(3), args.get(4)) {
                    (
                        Some(Value::String(method)),
                        Some(Value::String(url)),
                        Some(Value::String(body)),
                        Some(Value::String(token)),
                    ) => {
                        let body_opt = if body.is_empty() {
                            None
                        } else {
                            Some(body.as_str())
                        };
                        let tok = if token.is_empty() {
                            None
                        } else {
                            Some(token.as_str())
                        };
                        match dispatch_http_or_https(cap, method, url, body_opt, tok, max_bytes) {
                            HttpClientOutcome::Ok { body, .. } => Ok(Value::from_string(body)),
                            HttpClientOutcome::Err(reason) => {
                                Err(DriverFailure::from_message("http_request_try", &reason))
                            }
                        }
                    }
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "http_request_try",
                        "expects (borrow NetCap, String, String, String, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "http_listen_try"
        | "http_accept_req_try"
        | "http_respond_try"
        | "http_respond_typed_try" => {
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let base = func_name.strip_suffix("_try").unwrap();
            let outcome = match try_call_http(base, args, limits) {
                Some(Ok(v)) => Ok(v),
                Some(Err(e)) => Err(DriverFailure::from_message(func_name, &e)),
                None => Err(DriverFailure::new(
                    ErrorKind::Internal,
                    func_name,
                    "missing base http handler",
                )),
            };
            Some(Ok(into_result_value(outcome)))
        }
        _ => None,
    }
}

pub(crate) fn accept_request(
    args: &[Value],
    max_bytes: Option<usize>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<Value>, String> {
    let Some(NativeHandle::HttpListener(srv)) = args.first().and_then(Value::as_handle) else {
        return Err("http_accept_req expects (HttpListener)".into());
    };
    Ok(
        nokyma_http::accept_http_cancelable(srv, max_bytes, cancelled)?.map(|msg| {
            Value::enum_val(
                "HttpInboundReq",
                "HttpReqFull",
                vec![
                    Value::from_string(msg.method),
                    Value::from_string(msg.path),
                    Value::from_string(msg.token),
                    Value::from_string(msg.accept_language),
                    Value::from_string(msg.body),
                    Value::handle(NativeHandle::HttpReply(msg.reply)),
                ],
            )
        }),
    )
}
