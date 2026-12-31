//! Unified Model Context Protocol (MCP) JSON-RPC 2.0 core engine (`2026-07-28`).
//!
//! Shared by both:
//! - `nokymac mcp` (compiler-tools stdio MCP server in [`super::server`])
//! - `nokymac mcp-serve` (module tool server over stdio & HTTP in [`super::codegen`] / [`super::http_server`])
//!
//! Supports MCP `2026-07-28` (`server/discover` + stateless operation) with backward-compatible
//! protocol version negotiation for `2025-03-26` and `2024-11-05` clients.

use crate::stdlib::json::{JsonVal, escape_json_str, parse_json_str};
use std::collections::BTreeMap;

/// Latest supported Model Context Protocol revision.
pub const MCP_LATEST_PROTOCOL_VERSION: &str = "2026-07-28";

/// Supported MCP protocol revisions in preference order (newest first).
pub const MCP_SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2026-07-28", "2025-03-26", "2024-11-05"];

/// Negotiates the MCP `protocolVersion` per specification:
/// - If the client requests a supported revision, echo that exact revision.
/// - Otherwise respond with [`MCP_LATEST_PROTOCOL_VERSION`].
pub fn negotiate_protocol_version(requested: Option<&str>) -> &'static str {
    if let Some(req) = requested {
        for &supported in MCP_SUPPORTED_PROTOCOL_VERSIONS {
            if req == supported {
                return supported;
            }
        }
    }
    MCP_LATEST_PROTOCOL_VERSION
}

/// Static server metadata advertised in `initialize` and `server/discover`.
#[derive(Debug, Clone, Copy)]
pub struct McpServerInfo<'a> {
    pub name: &'a str,
    pub version: &'a str,
}

/// Backend hooks supplied by either the compiler MCP server or a `.nk` module server.
pub trait McpToolBackend {
    /// Returns the canonical JSON array `[...]` of tool descriptors.
    fn tools_array_json(&self) -> String;

    /// Executes `tools/call` and returns a complete JSON-RPC 2.0 response string.
    fn call_tool(&self, id_json: &str, params: &BTreeMap<String, JsonVal>) -> String;
}

pub fn jsonrpc_ok(id_json: &str, result_json: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{}}}",
        id_json, result_json
    )
}

pub fn jsonrpc_error(id_json: &str, code: i32, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":{},\"message\":{}}}}}",
        id_json,
        code,
        escape_json_str(message)
    )
}

/// Dispatches a single MCP JSON-RPC 2.0 frame through the unified MCP `2026-07-28` engine.
///
/// Returns `None` for notifications (frames without `id` or `notifications/*` methods).
pub fn dispatch_mcp_jsonrpc_line(
    info: &McpServerInfo<'_>,
    backend: &dyn McpToolBackend,
    raw_line: &str,
) -> Option<String> {
    let parsed = match parse_json_str(raw_line) {
        Ok(JsonVal::Obj(map)) => map,
        _ => {
            return Some(jsonrpc_error(
                "null",
                -32700,
                "Parse error: expected JSON-RPC 2.0 object",
            ));
        }
    };

    let has_id = parsed.contains_key("id");
    let id_json = parsed
        .get("id")
        .map(|v| v.to_canonical_string())
        .unwrap_or_else(|| "null".into());

    let method = match parsed.get("method") {
        Some(JsonVal::Str(m)) => m.as_str(),
        _ => {
            return if has_id {
                Some(jsonrpc_error(
                    &id_json,
                    -32600,
                    "Invalid Request: missing 'method'",
                ))
            } else {
                None
            };
        }
    };

    // Notifications never emit a JSON-RPC response.
    if !has_id || method.starts_with("notifications/") {
        return None;
    }

    let params = match parsed.get("params") {
        Some(JsonVal::Obj(m)) => m.clone(),
        _ => BTreeMap::new(),
    };

    match method {
        "ping" => Some(jsonrpc_ok(&id_json, "{}")),
        "initialize" => {
            let requested = match params.get("protocolVersion") {
                Some(JsonVal::Str(v)) => Some(v.as_str()),
                _ => None,
            };
            let negotiated = negotiate_protocol_version(requested);
            let result = format!(
                "{{\"capabilities\":{{\"tools\":{{\"listChanged\":false}}}},\"protocolVersion\":{},\"serverInfo\":{{\"name\":{},\"version\":{}}},\"stateless\":true}}",
                escape_json_str(negotiated),
                escape_json_str(info.name),
                escape_json_str(info.version)
            );
            Some(jsonrpc_ok(&id_json, &result))
        }
        "server/discover" => {
            let supported_json: Vec<String> = MCP_SUPPORTED_PROTOCOL_VERSIONS
                .iter()
                .map(|v| escape_json_str(v))
                .collect();
            let tools_arr = backend.tools_array_json();
            let result = format!(
                "{{\"capabilities\":{{\"tools\":{{\"listChanged\":false}}}},\"protocolVersion\":{},\"serverInfo\":{{\"name\":{},\"version\":{}}},\"stateless\":true,\"supportedProtocolVersions\":[{}],\"tools\":{}}}",
                escape_json_str(MCP_LATEST_PROTOCOL_VERSION),
                escape_json_str(info.name),
                escape_json_str(info.version),
                supported_json.join(","),
                tools_arr
            );
            Some(jsonrpc_ok(&id_json, &result))
        }
        "tools/list" => {
            let result = format!("{{\"tools\":{}}}", backend.tools_array_json());
            Some(jsonrpc_ok(&id_json, &result))
        }
        "tools/call" => Some(backend.call_tool(&id_json, &params)),
        other => Some(jsonrpc_error(
            &id_json,
            -32601,
            &format!("Method not found: {}", other),
        )),
    }
}
