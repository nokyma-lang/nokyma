//! Streamable MCP HTTP + Google A2A v0.2+ server (`nokymac mcp-serve --http :PORT`, Phases 40 & 48).
//!
//! Exposes a verified `.nk` module over standard HTTP/1.1 (zero external dependencies):
//! - `GET /.well-known/agent.json` — A2A Agent Card with Ed25519 signature (`nokyma_pubkey`,
//!   `nokyma_contract_sha256`, `nokyma_signature`) for verified `a2a_discover()` handshakes.
//! - `POST /mcp` — Streamable MCP JSON-RPC 2.0 endpoint (`initialize`, `tools/list`, `tools/call`);
//!   responds with `text/event-stream` SSE when `Accept: text/event-stream` is requested.
//! - `POST /a2a/tasks/send` — Synchronous A2A task execution with persistent task state.
//! - `POST /a2a/tasks/sendSubscribe` — Streaming A2A SSE (`text/event-stream`) task execution.
//! - `GET /a2a/tasks/<id>` — Inspect stored A2A task status (`submitted`, `working`, `completed`, `failed`, `canceled`).
//! - `POST /a2a/tasks/<id>/cancel` — Transition a stored A2A task to `canceled`.
//! - `GET /health` — Lightweight JSON readiness probe.
//!
//! Optional Zero-Trust Auth (`#226`):
//! - `--auth-key <secret>`: enforces `Authorization: Bearer <secret>` or a valid length-prefixed
//!   HMAC-SHA256 `MacaroonToken` (matching `std/a2a.nk`) on all `/mcp` and `/a2a/tasks/*` routes.
//! - `--require-macaroon`: strictly requires a valid attenuated `MacaroonToken` (rejecting raw
//!   static Bearer secrets) with fail-closed caveat enforcement (`method`, `path_prefix`, `exp_ms`).

use super::codegen::{dispatch_module_mcp_jsonrpc, generate_agent_card_from_program};
use crate::frontend::ast::Program;
use crate::frontend::loader;
use crate::runtime::vm::VmLimits;
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::{JsonVal, parse_json_str};
use nokyma_sec::{
    bytes_to_hex, constant_time_eq_bytes, ed25519_public_from_seed, ed25519_sign_bytes,
    hmac_sha256_bytes, sha256_bytes,
};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Configuration for [`run_module_mcp_http`].
#[derive(Debug, Clone)]
pub struct HttpMcpConfig {
    pub bind_addr: String,
    pub server_name: Option<String>,
    pub server_version: String,
    pub limits: VmLimits,
    /// Optional 32-byte Ed25519 signing seed for signing `/.well-known/agent.json`.
    pub sign_seed: Option<[u8; 32]>,
    /// Optional shared secret for Bearer / Macaroon authentication on `/mcp` and `/a2a/tasks/*`.
    pub auth_key: Option<String>,
    /// When true, requires an attenuated `MacaroonToken` (rejecting raw static Bearer tokens).
    pub require_macaroon: bool,
}

#[derive(Debug, Clone)]
struct A2aTaskRecord {
    id: String,
    state: String,
    output: Option<String>,
}

impl A2aTaskRecord {
    fn to_json_val(&self) -> JsonVal {
        let mut status_obj = BTreeMap::new();
        status_obj.insert("state".into(), JsonVal::Str(self.state.clone()));

        let mut task_obj = BTreeMap::new();
        task_obj.insert("id".into(), JsonVal::Str(self.id.clone()));
        task_obj.insert("status".into(), JsonVal::Obj(status_obj));

        if let Some(ref out) = self.output {
            let mut part_obj = BTreeMap::new();
            part_obj.insert("type".into(), JsonVal::Str("text".into()));
            part_obj.insert("text".into(), JsonVal::Str(out.clone()));
            let mut artifact_obj = BTreeMap::new();
            artifact_obj.insert("parts".into(), JsonVal::Arr(vec![JsonVal::Obj(part_obj)]));
            task_obj.insert(
                "artifacts".into(),
                JsonVal::Arr(vec![JsonVal::Obj(artifact_obj)]),
            );
        }
        JsonVal::Obj(task_obj)
    }
}

struct SharedHttpState {
    prog: Program,
    server_name: String,
    server_version: String,
    agent_card_json: String,
    limits: VmLimits,
    auth_key: Option<String>,
    require_macaroon: bool,
    tasks: Mutex<BTreeMap<String, A2aTaskRecord>>,
}

/// Normalizes shorthand bind addresses (`:8085` -> `0.0.0.0:8085`).
pub fn normalize_bind_addr(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with(':') {
        format!("0.0.0.0{}", trimmed)
    } else {
        trimmed.to_string()
    }
}

/// Builds an Ed25519-signed A2A Agent Card JSON document for `/.well-known/agent.json`.
pub fn build_signed_agent_card(
    prog: &Program,
    server_name: &str,
    server_version: &str,
    base_url: &str,
    seed: &[u8; 32],
) -> String {
    let base_card = generate_agent_card_from_program(prog, server_name, server_version, base_url);
    let contract_sha = bytes_to_hex(&sha256_bytes(base_card.as_bytes()));
    let pubkey_hex = bytes_to_hex(&ed25519_public_from_seed(seed));
    let signing_input = format!(
        "nokyma-agent-card-v1|{}|{}|{}|{}",
        server_name, server_version, base_url, contract_sha
    );
    let sig_hex = bytes_to_hex(&ed25519_sign_bytes(seed, signing_input.as_bytes()));

    if let Ok(JsonVal::Obj(mut obj)) = parse_json_str(&base_card) {
        obj.insert("nokyma_contract_sha256".into(), JsonVal::Str(contract_sha));
        obj.insert("nokyma_pubkey".into(), JsonVal::Str(pubkey_hex));
        obj.insert("nokyma_signature".into(), JsonVal::Str(sig_hex));
        return JsonVal::Obj(obj).to_canonical_string();
    }
    base_card
}

/// Starts a blocking HTTP/1.1 Streamable MCP + A2A server for `<file.nk>`.
pub fn run_module_mcp_http(path: &Path, cfg: HttpMcpConfig) -> Result<(), String> {
    let (prog, _) = loader::load_program_from_file(path).map_err(|e| e.message)?;
    TypeChecker::new()
        .check_program(&prog)
        .map_err(|e| format!("Typecheck error: {}", e.message))?;

    let srv_name = cfg.server_name.clone().unwrap_or_else(|| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("nokyma-agent")
            .to_string()
    });

    let bind = normalize_bind_addr(&cfg.bind_addr);
    let listener = TcpListener::bind(&bind)
        .map_err(|e| format!("Failed to bind MCP/A2A HTTP listener on '{}': {}", bind, e))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| format!("Failed to read local listener address: {}", e))?;

    let display_host = if local_addr.ip().is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        local_addr.ip().to_string()
    };
    let base_url = format!("http://{}:{}", display_host, local_addr.port());

    let seed = cfg.sign_seed.unwrap_or_else(|| {
        sha256_bytes(
            format!("nokyma-ephemeral-card|{}|{}", srv_name, cfg.server_version).as_bytes(),
        )
    });
    let agent_card_json =
        build_signed_agent_card(&prog, &srv_name, &cfg.server_version, &base_url, &seed);

    let state = Arc::new(SharedHttpState {
        prog,
        server_name: srv_name.clone(),
        server_version: cfg.server_version.clone(),
        agent_card_json,
        limits: cfg.limits,
        auth_key: cfg.auth_key,
        require_macaroon: cfg.require_macaroon,
        tasks: Mutex::new(BTreeMap::new()),
    });

    eprintln!(
        "🚀 Nokyma MCP + A2A HTTP server '{}' v{} listening on {} (MCP: POST {}/mcp | A2A Card: GET {}/.well-known/agent.json | A2A Tasks: POST {}/a2a/tasks/send | SSE: POST {}/a2a/tasks/sendSubscribe)",
        srv_name, cfg.server_version, local_addr, base_url, base_url, base_url, base_url
    );

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let st = Arc::clone(&state);
        std::thread::spawn(move || {
            let _ = handle_connection(stream, &st);
        });
    }
    Ok(())
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn lp(s: &str) -> String {
    format!("{}:{}", s.len(), s)
}

/// Verifies a `std/a2a.nk`-compatible JSON `MacaroonToken` using length-prefixed HMAC-SHA256
/// chaining and fail-closed caveat checks (`method`, `path_prefix`, `exp_ms`, `host`).
fn verify_macaroon_json(
    root_key: &str,
    raw_json: &str,
    req_host: &str,
    req_method: &str,
    req_path: &str,
) -> Result<(), (u16, String)> {
    let Ok(JsonVal::Obj(obj)) = parse_json_str(raw_json) else {
        return Err((401, r#"{"error":"invalid_macaroon_json"}"#.into()));
    };
    let get_s = |k: &str| match obj.get(k) {
        Some(JsonVal::Str(s)) => Some(s.as_str()),
        _ => None,
    };
    let Some(id) = get_s("id") else {
        return Err((401, r#"{"error":"invalid_macaroon_missing_id"}"#.into()));
    };
    let Some(location) = get_s("location") else {
        return Err((
            401,
            r#"{"error":"invalid_macaroon_missing_location"}"#.into(),
        ));
    };
    let Some(signature) = get_s("signature") else {
        return Err((
            401,
            r#"{"error":"invalid_macaroon_missing_signature"}"#.into(),
        ));
    };
    let caveats = match obj.get("caveats") {
        Some(JsonVal::Arr(arr)) => arr,
        _ => {
            return Err((
                401,
                r#"{"error":"invalid_macaroon_missing_caveats"}"#.into(),
            ));
        }
    };

    let root_msg = format!("nokyma-macaroon-v2|{}|{}", lp(location), lp(id));
    let mut sig = bytes_to_hex(&hmac_sha256_bytes(root_key.as_bytes(), root_msg.as_bytes()));

    let mut parsed_caveats: Vec<(String, String)> = Vec::with_capacity(caveats.len());
    for item in caveats {
        let JsonVal::Obj(cobj) = item else {
            return Err((401, r#"{"error":"malformed_caveat"}"#.into()));
        };
        let (Some(JsonVal::Str(kind)), Some(JsonVal::Str(val))) =
            (cobj.get("kind"), cobj.get("value"))
        else {
            return Err((401, r#"{"error":"malformed_caveat_fields"}"#.into()));
        };
        let step_msg = format!("{}|{}", lp(kind), lp(val));
        sig = bytes_to_hex(&hmac_sha256_bytes(sig.as_bytes(), step_msg.as_bytes()));
        parsed_caveats.push((kind.clone(), val.clone()));
    }

    if !constant_time_eq_bytes(sig.as_bytes(), signature.as_bytes()) {
        return Err((401, r#"{"error":"invalid_macaroon_signature"}"#.into()));
    }

    let now_ms = now_epoch_ms();
    for (kind, val) in parsed_caveats {
        match kind.as_str() {
            "host" => {
                if !req_host.is_empty() && val != req_host {
                    return Err((403, r#"{"error":"caveat_host_denied"}"#.into()));
                }
            }
            "method" => {
                if val != req_method {
                    return Err((403, r#"{"error":"caveat_method_denied"}"#.into()));
                }
            }
            "path_prefix" => {
                if !req_path.starts_with(&val) {
                    return Err((403, r#"{"error":"caveat_path_denied"}"#.into()));
                }
            }
            "exp_ms" => {
                let exp = val.parse::<i64>().unwrap_or(0);
                if now_ms > exp {
                    return Err((403, r#"{"error":"caveat_expired"}"#.into()));
                }
            }
            "capability" => {}
            _ => {
                return Err((403, r#"{"error":"unknown_caveat_kind"}"#.into()));
            }
        }
    }
    Ok(())
}

fn check_http_auth(
    state: &SharedHttpState,
    headers: &BTreeMap<String, String>,
    method: &str,
    path: &str,
) -> Result<(), (u16, String)> {
    if state.auth_key.is_none() && !state.require_macaroon {
        return Ok(());
    }
    let Some(ref secret) = state.auth_key else {
        return Err((
            401,
            r#"{"error":"unauthorized","hint":"Server requires --auth-key when --require-macaroon is enabled"}"#
                .into(),
        ));
    };

    let req_host = headers
        .get("host")
        .map(|h| h.split(':').next().unwrap_or(h).trim())
        .unwrap_or("");

    let macaroon_hdr = headers.get("x-nokyma-macaroon").map(|s| s.trim());
    let bearer_hdr = headers
        .get("authorization")
        .and_then(|v| v.trim().strip_prefix("Bearer ").map(|t| t.trim()))
        .or_else(|| headers.get("x-nokyma-token").map(|s| s.trim()));

    if let Some(mac) = macaroon_hdr {
        return verify_macaroon_json(secret, mac, req_host, method, path);
    }

    if let Some(tok) = bearer_hdr {
        if tok.starts_with('{') {
            return verify_macaroon_json(secret, tok, req_host, method, path);
        }
        if !state.require_macaroon && constant_time_eq_bytes(tok.as_bytes(), secret.as_bytes()) {
            return Ok(());
        }
        if state.require_macaroon {
            return Err((
                403,
                r#"{"error":"macaroon_required","hint":"Provide a signed MacaroonToken JSON in X-Nokyma-Macaroon or Authorization: Bearer"}"#
                    .into(),
            ));
        }
        return Err((401, r#"{"error":"invalid_bearer_token"}"#.into()));
    }

    Err((
        401,
        r#"{"error":"unauthorized","hint":"Missing Authorization: Bearer or X-Nokyma-Macaroon header"}"#
            .into(),
    ))
}

fn handle_connection(mut stream: TcpStream, state: &SharedHttpState) -> Result<(), String> {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(15)));

    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut request_line = String::new();
    let n = reader
        .read_line(&mut request_line)
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return write_http_response(
            &mut stream,
            400,
            "Bad Request",
            r#"{"error":"malformed_request_line"}"#,
            None,
        );
    }
    let method = parts[0];
    let raw_target = parts[1];
    let path = raw_target.split('?').next().unwrap_or(raw_target);

    let mut content_length: usize = 0;
    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if read == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_length = val.parse::<usize>().unwrap_or(0).min(4 * 1024 * 1024);
            }
            headers.insert(key, val);
        }
    }

    let mut body_bytes = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body_bytes)
            .map_err(|e| e.to_string())?;
    }
    let body = String::from_utf8_lossy(&body_bytes).into_owned();

    // Public routes
    match (method, path) {
        ("OPTIONS", _) => return write_http_response(&mut stream, 204, "No Content", "", None),
        ("GET", "/health") => {
            let mut m = BTreeMap::new();
            m.insert("status".into(), JsonVal::Str("ok".into()));
            m.insert("protocol".into(), JsonVal::Str("mcp+a2a+sse".into()));
            m.insert("name".into(), JsonVal::Str(state.server_name.clone()));
            m.insert("version".into(), JsonVal::Str(state.server_version.clone()));
            m.insert(
                "auth_required".into(),
                JsonVal::Bool(state.auth_key.is_some() || state.require_macaroon),
            );
            return write_http_response(
                &mut stream,
                200,
                "OK",
                &JsonVal::Obj(m).to_canonical_string(),
                None,
            );
        }
        ("GET", "/.well-known/agent.json") => {
            return write_http_response(&mut stream, 200, "OK", &state.agent_card_json, None);
        }
        _ => {}
    }

    // Protected routes: enforce Bearer/Macaroon auth if configured
    if let Err((status, err_body)) = check_http_auth(state, &headers, method, path) {
        let reason = if status == 401 {
            "Unauthorized"
        } else {
            "Forbidden"
        };
        return write_http_response(&mut stream, status, reason, &err_body, None);
    }

    let wants_sse = headers
        .get("accept")
        .map(|a| a.to_ascii_lowercase().contains("text/event-stream"))
        .unwrap_or(false);

    match (method, path) {
        ("POST", "/mcp") => {
            let resp = dispatch_module_mcp_jsonrpc(
                &state.prog,
                &state.server_name,
                &state.server_version,
                &body,
                state.limits,
            );
            if wants_sse {
                let mut events = vec![(
                    "progress",
                    r#"{"jsonrpc":"2.0","method":"notifications/progress","params":{"progress":0,"total":1}}"#.to_string(),
                )];
                let msg_data = resp.unwrap_or_else(|| r#"{"accepted":true}"#.to_string());
                events.push(("message", msg_data));
                return write_sse_response(&mut stream, &events, Some("nokyma-mcp-http-v1"));
            }
            match resp {
                Some(r) => {
                    write_http_response(&mut stream, 200, "OK", &r, Some("nokyma-mcp-http-v1"))
                }
                None => write_http_response(
                    &mut stream,
                    202,
                    "Accepted",
                    r#"{"accepted":true}"#,
                    Some("nokyma-mcp-http-v1"),
                ),
            }
        }
        ("POST", "/a2a/tasks/send") => {
            let (status, resp_json, _) = execute_a2a_task(&body, state);
            let reason = if status == 200 { "OK" } else { "Bad Request" };
            write_http_response(&mut stream, status, reason, &resp_json, None)
        }
        ("POST", "/a2a/tasks/sendSubscribe") => {
            let (status, resp_json, task_opt) = execute_a2a_task(&body, state);
            if status != 200 {
                return write_http_response(&mut stream, status, "Bad Request", &resp_json, None);
            }
            let Some(task) = task_opt else {
                return write_http_response(
                    &mut stream,
                    500,
                    "Internal Server Error",
                    &resp_json,
                    None,
                );
            };
            let submitted_evt = format!(
                "{{\"id\":{},\"status\":{{\"state\":\"submitted\"}}}}",
                nokyma_json::escape_json_str(&task.id)
            );
            let working_evt = format!(
                "{{\"id\":{},\"status\":{{\"state\":\"working\"}}}}",
                nokyma_json::escape_json_str(&task.id)
            );
            let final_evt = format!(
                "{{\"final\":true,\"id\":{},\"status\":{{\"state\":{}}}}}",
                nokyma_json::escape_json_str(&task.id),
                nokyma_json::escape_json_str(&task.state)
            );
            let events = vec![
                ("status", submitted_evt),
                ("status", working_evt),
                ("artifact", task.to_json_val().to_canonical_string()),
                ("status", final_evt),
            ];
            write_sse_response(&mut stream, &events, None)
        }
        ("GET", p) if p.starts_with("/a2a/tasks/") => {
            let tid = p.trim_start_matches("/a2a/tasks/");
            let guard = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(rec) = guard.get(tid) {
                write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    &rec.to_json_val().to_canonical_string(),
                    None,
                )
            } else {
                write_http_response(
                    &mut stream,
                    404,
                    "Not Found",
                    r#"{"error":"task_not_found"}"#,
                    None,
                )
            }
        }
        ("POST", p) if p.starts_with("/a2a/tasks/") && p.ends_with("/cancel") => {
            let tid = p
                .trim_start_matches("/a2a/tasks/")
                .trim_end_matches("/cancel");
            let mut guard = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(rec) = guard.get_mut(tid) {
                rec.state = "canceled".to_string();
                let payload = rec.to_json_val().to_canonical_string();
                write_http_response(&mut stream, 200, "OK", &payload, None)
            } else {
                write_http_response(
                    &mut stream,
                    404,
                    "Not Found",
                    r#"{"error":"task_not_found"}"#,
                    None,
                )
            }
        }
        _ => write_http_response(
            &mut stream,
            404,
            "Not Found",
            r#"{"error":"not_found","endpoints":["GET /health","GET /.well-known/agent.json","POST /mcp","POST /a2a/tasks/send","POST /a2a/tasks/sendSubscribe","GET /a2a/tasks/<id>","POST /a2a/tasks/<id>/cancel"]}"#,
            None,
        ),
    }
}

fn execute_a2a_task(body: &str, state: &SharedHttpState) -> (u16, String, Option<A2aTaskRecord>) {
    let Ok(JsonVal::Obj(root)) = parse_json_str(body) else {
        return (400, r#"{"error":"invalid_json"}"#.to_string(), None);
    };

    let is_jsonrpc = root.contains_key("jsonrpc");
    let rpc_id = root.get("id").cloned().unwrap_or(JsonVal::Null);
    let params_obj = match root.get("params") {
        Some(JsonVal::Obj(p)) => p,
        _ => &root,
    };

    let task_id = match params_obj.get("id") {
        Some(JsonVal::Str(s)) => s.clone(),
        _ => "task-1".to_string(),
    };

    // Extract skill name & arguments from either direct `{skill, arguments}` or A2A `message.parts[0].data`
    let mut skill_name = match params_obj.get("skill").or_else(|| params_obj.get("tool")) {
        Some(JsonVal::Str(s)) => Some(s.clone()),
        _ => None,
    };
    let mut arguments = params_obj
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| JsonVal::Obj(BTreeMap::new()));

    if skill_name.is_none()
        && let Some(JsonVal::Obj(msg)) = params_obj.get("message")
        && let Some(JsonVal::Arr(parts)) = msg.get("parts")
    {
        for part in parts {
            if let JsonVal::Obj(pobj) = part
                && let Some(JsonVal::Obj(data)) = pobj.get("data")
            {
                if let Some(JsonVal::Str(s)) = data.get("skill").or_else(|| data.get("tool")) {
                    skill_name = Some(s.clone());
                }
                if let Some(args) = data.get("arguments") {
                    arguments = args.clone();
                }
                break;
            }
        }
    }

    let Some(skill) = skill_name else {
        return (
            400,
            r#"{"error":"missing_skill","hint":"Provide 'skill' (or 'message.parts[0].data.skill') and 'arguments'"}"#
                .to_string(),
            None,
        );
    };

    // Record submitted -> working in task store
    {
        let mut guard = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            task_id.clone(),
            A2aTaskRecord {
                id: task_id.clone(),
                state: "working".into(),
                output: None,
            },
        );
    }

    // Reuse MCP tools/call dispatcher for exact deterministic sandboxed execution
    let mut mcp_params = BTreeMap::new();
    mcp_params.insert("name".into(), JsonVal::Str(skill));
    mcp_params.insert("arguments".into(), arguments);
    let mut mcp_req = BTreeMap::new();
    mcp_req.insert("jsonrpc".into(), JsonVal::Str("2.0".into()));
    mcp_req.insert("id".into(), JsonVal::Str("1".into()));
    mcp_req.insert("method".into(), JsonVal::Str("tools/call".into()));
    mcp_req.insert("params".into(), JsonVal::Obj(mcp_params));

    let mcp_resp_raw = dispatch_module_mcp_jsonrpc(
        &state.prog,
        &state.server_name,
        &state.server_version,
        &JsonVal::Obj(mcp_req).to_canonical_string(),
        state.limits,
    )
    .unwrap_or_else(|| r#"{"error":{"message":"no_response"}}"#.into());

    let (task_state, text_out) = match parse_json_str(&mcp_resp_raw) {
        Ok(JsonVal::Obj(resp)) => {
            if let Some(JsonVal::Obj(err)) = resp.get("error") {
                let msg = match err.get("message") {
                    Some(JsonVal::Str(s)) => s.clone(),
                    _ => "execution_error".into(),
                };
                ("failed", msg)
            } else if let Some(JsonVal::Obj(res)) = resp.get("result") {
                let is_err = matches!(res.get("isError"), Some(JsonVal::Bool(true)));
                let txt = res
                    .get("content")
                    .and_then(|c| match c {
                        JsonVal::Arr(arr) => arr.first(),
                        _ => None,
                    })
                    .and_then(|item| match item {
                        JsonVal::Obj(o) => match o.get("text") {
                            Some(JsonVal::Str(s)) => Some(s.clone()),
                            _ => None,
                        },
                        _ => None,
                    })
                    .unwrap_or_else(|| JsonVal::Obj(res.clone()).to_canonical_string());
                (if is_err { "failed" } else { "completed" }, txt)
            } else {
                ("failed", mcp_resp_raw)
            }
        }
        _ => ("failed", mcp_resp_raw),
    };

    let record = A2aTaskRecord {
        id: task_id.clone(),
        state: task_state.to_string(),
        output: Some(text_out),
    };
    {
        let mut guard = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(task_id, record.clone());
    }

    let task_val = record.to_json_val();
    if is_jsonrpc {
        let mut envelope = BTreeMap::new();
        envelope.insert("jsonrpc".into(), JsonVal::Str("2.0".into()));
        envelope.insert("id".into(), rpc_id);
        envelope.insert("result".into(), task_val);
        (
            200,
            JsonVal::Obj(envelope).to_canonical_string(),
            Some(record),
        )
    } else {
        (200, task_val.to_canonical_string(), Some(record))
    }
}

fn write_sse_response(
    stream: &mut TcpStream,
    events: &[(&str, String)],
    session_id: Option<&str>,
) -> Result<(), String> {
    let mut payload = String::new();
    for (ev, data) in events {
        payload.push_str(&format!("event: {}\ndata: {}\n\n", ev, data));
    }
    let mut headers = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Nokyma-Macaroon, Mcp-Session-Id\r\nConnection: close\r\n",
        payload.len()
    );
    if let Some(sid) = session_id {
        headers.push_str(&format!("Mcp-Session-Id: {}\r\n", sid));
    }
    headers.push_str("\r\n");
    stream
        .write_all(headers.as_bytes())
        .map_err(|e| e.to_string())?;
    stream
        .write_all(payload.as_bytes())
        .map_err(|e| e.to_string())?;
    let _ = stream.flush();
    Ok(())
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    body: &str,
    session_id: Option<&str>,
) -> Result<(), String> {
    let mut headers = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Nokyma-Macaroon, Mcp-Session-Id\r\nConnection: close\r\n",
        status,
        reason,
        body.len()
    );
    if let Some(sid) = session_id {
        headers.push_str(&format!("Mcp-Session-Id: {}\r\n", sid));
    }
    headers.push_str("\r\n");
    stream
        .write_all(headers.as_bytes())
        .map_err(|e| e.to_string())?;
    if !body.is_empty() {
        stream
            .write_all(body.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let _ = stream.flush();
    Ok(())
}
