pub use nokyma_http::{
    HttpClientOutcome, HttpListenerHandle, HttpReplyHandle, HttpReplyInner, accept_http_once,
    bind_http_listener, parse_http_url, send_http_request, write_http_reply,
};

use super::caps::{NativeHandle, NetCapData};
use crate::runtime::vm::{Value, VmLimits};

fn borrow_net<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a NetCapData, String> {
    match val {
        Some(Value::Handle(NativeHandle::NetCap(c))) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba NetCap", fn_name)),
    }
}

fn outcome_to_val(outcome: HttpClientOutcome) -> Value {
    match outcome {
        HttpClientOutcome::Ok { status, body } => Value::Enum {
            enum_name: "HttpResult".into(),
            variant: "HttpOk".into(),
            args: vec![Value::Int(status), Value::String(body)],
        },
        HttpClientOutcome::Err(reason) => Value::Enum {
            enum_name: "HttpResult".into(),
            variant: "HttpErr".into(),
            args: vec![Value::String(reason)],
        },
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
                    .map(|l| Value::Handle(NativeHandle::HttpListener(l))),
                _ => Err("http_listen espera (NetCap, String)".into()),
            }
        }),
        "http_listener_addr" => Some(match args.first() {
            Some(Value::Handle(NativeHandle::HttpListener(srv))) => srv
                .0
                .local_addr()
                .map(|a| Value::String(a.to_string()))
                .map_err(|e| format!("Error obteniendo dirección de listener: {}", e)),
            _ => Err("http_listener_addr espera (HttpListener)".into()),
        }),
        "http_accept_once" => Some({
            let srv = match args.first() {
                Some(Value::Handle(NativeHandle::HttpListener(s))) => s,
                _ => return Some(Err("http_accept_once espera (HttpListener)".into())),
            };
            accept_http_once(srv, max_bytes).map(|msg| Value::Enum {
                enum_name: "HttpInbound".into(),
                variant: "HttpReq".into(),
                args: vec![
                    Value::String(msg.method),
                    Value::String(msg.path),
                    Value::String(msg.token),
                    Value::String(msg.body),
                    Value::Handle(NativeHandle::HttpReply(msg.reply)),
                ],
            })
        }),
        "http_accept_req" => Some({
            let srv = match args.first() {
                Some(Value::Handle(NativeHandle::HttpListener(s))) => s,
                _ => return Some(Err("http_accept_req expects (HttpListener)".into())),
            };
            accept_http_once(srv, max_bytes).map(|msg| Value::Enum {
                enum_name: "HttpInboundReq".into(),
                variant: "HttpReqFull".into(),
                args: vec![
                    Value::String(msg.method),
                    Value::String(msg.path),
                    Value::String(msg.token),
                    Value::String(msg.accept_language),
                    Value::String(msg.body),
                    Value::Handle(NativeHandle::HttpReply(msg.reply)),
                ],
            })
        }),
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
            let reply = match args.pop() {
                Some(Value::Handle(NativeHandle::HttpReply(r))) => r,
                _ => return Some(Err("http_respond: se esperaba unique HttpReply".into())),
            };
            write_http_reply(reply, status, &body).map(|_| Value::Bool(true))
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
            let reply = match args.pop() {
                Some(Value::Handle(NativeHandle::HttpReply(r))) => r,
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
                Some(Value::String(url)) => Ok(outcome_to_val(send_http_request(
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
                ) => Ok(outcome_to_val(send_http_request(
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
                    send_http_request(cap, "DELETE", url, None, Some(token), max_bytes),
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
                    if url.starts_with("https://") {
                        Ok(outcome_to_val(nokyma_http::send_https_request(
                            cap,
                            method,
                            url,
                            body_opt,
                            Some(token),
                            None,
                            max_bytes,
                        )))
                    } else {
                        Ok(outcome_to_val(send_http_request(
                            cap,
                            method,
                            url,
                            body_opt,
                            Some(token),
                            max_bytes,
                        )))
                    }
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
                        match send_http_request(cap, "GET", url, None, None, max_bytes) {
                            HttpClientOutcome::Ok { body, .. } => Ok(Value::String(body)),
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
        "http_post_json_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let cap = borrow_net(args.first(), "http_post_json_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "http_post_json_try", e)
                })?;
                match (args.get(1), args.get(2)) {
                    (Some(Value::String(url)), Some(Value::String(json_body))) => {
                        let token = match args.get(3) {
                            Some(Value::String(t)) => Some(t.as_str()),
                            _ => None,
                        };
                        match send_http_request(
                            cap,
                            "POST",
                            url,
                            Some(json_body),
                            token,
                            max_bytes,
                        ) {
                            HttpClientOutcome::Ok { body, .. } => Ok(Value::String(body)),
                            HttpClientOutcome::Err(reason) => {
                                Err(DriverFailure::from_message("http_post_json_try", &reason))
                            }
                        }
                    }
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "http_post_json_try",
                        "expects (NetCap, String, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "http_listen_try" | "http_accept_req_try" | "http_respond_try" => {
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
