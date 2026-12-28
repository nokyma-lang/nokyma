//! Streamable MCP HTTP + Google A2A v0.2+ server (`nokymac mcp-serve --http :PORT`).
//!
//! Exposes a verified `.nk` module over standard HTTP/1.1 (zero external dependencies):
//! - `GET /.well-known/agent.json` — A2A Agent Card with Ed25519 signature (`nokyma_pubkey`,
//!   `nokyma_contract_sha256`, `nokyma_signature`) for verified `a2a_discover()` handshakes.
//! - `POST /mcp` — Streamable MCP JSON-RPC 2.0 endpoint (`initialize`, `tools/list`, `tools/call`).
//! - `POST /a2a/tasks/send` — A2A task execution endpoint (supports both JSON-RPC `tasks/send`
//!   and direct REST `{ id, skill, arguments }` payloads).
//! - `GET /health` — Lightweight JSON readiness probe.

use super::codegen::{dispatch_module_mcp_jsonrpc, generate_agent_card_from_program};
use crate::frontend::ast::Program;
use crate::frontend::loader;
use crate::runtime::vm::VmLimits;
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::{JsonVal, parse_json_str};
use nokyma_sec::{bytes_to_hex, ed25519_public_from_seed, ed25519_sign_bytes, sha256_bytes};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;

/// Configuration for [`run_module_mcp_http`].
#[derive(Debug, Clone)]
pub struct HttpMcpConfig {
    pub bind_addr: String,
    pub server_name: Option<String>,
    pub server_version: String,
    pub limits: VmLimits,
    /// Optional 32-byte Ed25519 signing seed for signing `/.well-known/agent.json`.
    /// When `None`, a deterministic per-module seed derived from the module contract hash is used
    /// unless overridden by the caller.
    pub sign_seed: Option<[u8; 32]>,
}

struct SharedHttpState {
    prog: Program,
    server_name: String,
    server_version: String,
    agent_card_json: String,
    limits: VmLimits,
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
        obj.insert(
            "nokyma_contract_sha256".into(),
            JsonVal::Str(contract_sha),
        );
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
        let hash = sha256_bytes(format!("nokyma-ephemeral-card|{}|{}", srv_name, cfg.server_version).as_bytes());
        hash
    });
    let agent_card_json =
        build_signed_agent_card(&prog, &srv_name, &cfg.server_version, &base_url, &seed);

    let state = Arc::new(SharedHttpState {
        prog,
        server_name: srv_name.clone(),
        server_version: cfg.server_version.clone(),
        agent_card_json,
        limits: cfg.limits,
    });

    eprintln!(
        "🚀 Nokyma MCP + A2A HTTP server '{}' v{} listening on {} (MCP: POST {}/mcp | A2A Card: GET {}/.well-known/agent.json | A2A Tasks: POST {}/a2a/tasks/send)",
        srv_name, cfg.server_version, local_addr, base_url, base_url, base_url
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
    let parts: Vec<&str> = request_line.trim().split_whitespace().collect();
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
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if read == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = v.trim().parse::<usize>().unwrap_or(0).min(4 * 1024 * 1024);
        }
    }

    let mut body_bytes = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body_bytes)
            .map_err(|e| e.to_string())?;
    }
    let body = String::from_utf8_lossy(&body_bytes).into_owned();

    match (method, path) {
        ("OPTIONS", _) => write_http_response(&mut stream, 204, "No Content", "", None),
        ("GET", "/health") => {
            let mut m = BTreeMap::new();
            m.insert("status".into(), JsonVal::Str("ok".into()));
            m.insert("protocol".into(), JsonVal::Str("mcp+a2a".into()));
            m.insert("name".into(), JsonVal::Str(state.server_name.clone()));
            m.insert("version".into(), JsonVal::Str(state.server_version.clone()));
            write_http_response(
                &mut stream,
                200,
                "OK",
                &JsonVal::Obj(m).to_canonical_string(),
                None,
            )
        }
        ("GET", "/.well-known/agent.json") => write_http_response(
            &mut stream,
            200,
            "OK",
            &state.agent_card_json,
            None,
        ),
        ("POST", "/mcp") => {
            match dispatch_module_mcp_jsonrpc(
                &state.prog,
                &state.server_name,
                &state.server_version,
                &body,
                state.limits.clone(),
            ) {
                Some(resp) => write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    &resp,
                    Some("nokyma-mcp-http-v1"),
                ),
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
            let (status, resp_json) = handle_a2a_task_send(&body, state);
            let reason = if status == 200 { "OK" } else { "Bad Request" };
            write_http_response(&mut stream, status, reason, &resp_json, None)
        }
        _ => write_http_response(
            &mut stream,
            404,
            "Not Found",
            r#"{"error":"not_found","endpoints":["GET /health","GET /.well-known/agent.json","POST /mcp","POST /a2a/tasks/send"]}"#,
            None,
        ),
    }
}

fn handle_a2a_task_send(body: &str, state: &SharedHttpState) -> (u16, String) {
    let Ok(JsonVal::Obj(root)) = parse_json_str(body) else {
        return (400, r#"{"error":"invalid_json"}"#.to_string());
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
        );
    };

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
        state.limits.clone(),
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

    let mut status_obj = BTreeMap::new();
    status_obj.insert("state".into(), JsonVal::Str(task_state.into()));

    let mut part_obj = BTreeMap::new();
    part_obj.insert("type".into(), JsonVal::Str("text".into()));
    part_obj.insert("text".into(), JsonVal::Str(text_out));

    let mut artifact_obj = BTreeMap::new();
    artifact_obj.insert("parts".into(), JsonVal::Arr(vec![JsonVal::Obj(part_obj)]));

    let mut task_obj = BTreeMap::new();
    task_obj.insert("id".into(), JsonVal::Str(task_id));
    task_obj.insert("status".into(), JsonVal::Obj(status_obj));
    task_obj.insert(
        "artifacts".into(),
        JsonVal::Arr(vec![JsonVal::Obj(artifact_obj)]),
    );

    if is_jsonrpc {
        let mut envelope = BTreeMap::new();
        envelope.insert("jsonrpc".into(), JsonVal::Str("2.0".into()));
        envelope.insert("id".into(), rpc_id);
        envelope.insert("result".into(), JsonVal::Obj(task_obj));
        (200, JsonVal::Obj(envelope).to_canonical_string())
    } else {
        (200, JsonVal::Obj(task_obj).to_canonical_string())
    }
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    body: &str,
    session_id: Option<&str>,
) -> Result<(), String> {
    let mut headers = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, Mcp-Session-Id\r\nConnection: close\r\n",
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
