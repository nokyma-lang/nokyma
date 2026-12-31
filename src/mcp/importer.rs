//! MCP Schema Importer (`nokymac mcp import <source> [--out <file.nk>]`).
//!
//! Fetches MCP `tools/list` definitions from:
//! - an HTTP MCP server (`http://host:port/path`),
//! - a stdio MCP server command (`stdio:<cmd ...>`), or
//! - a local JSON schema / `tools/list` file (`path/to/tools.json`),
//!
//! and generates a strongly typed Nokyma (`.nk`) wrapper module with:
//! - `struct` declarations for JSON Schema `$defs`,
//! - refinement `type` aliases (`where`) for `minimum` / `maximum` / `minLength` / `maxLength`,
//! - explicit capability parameters (`net: borrow NetCap`, `fs: borrow FsCap`, or pure),
//! - `/// @mcp_imported` doc comments, guaranteed to pass `nokymac check`.

use crate::stdlib::json::{JsonVal, parse_json_str};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ImportedTool {
    pub name: String,
    pub description: String,
    pub input_schema: JsonVal,
}

#[derive(Debug, Clone)]
pub struct McpImportOptions {
    pub source: String,
    pub cap_kind: String, // "NetCap" | "FsCap" | "None"
}

impl Default for McpImportOptions {
    fn default() -> Self {
        Self {
            source: String::new(),
            cap_kind: "NetCap".to_string(),
        }
    }
}

/// Fetch MCP tool definitions from HTTP, stdio, or a local JSON file.
pub fn fetch_tools_from_source(source: &str) -> Result<Vec<ImportedTool>, String> {
    let raw_json = if source.starts_with("http://") {
        fetch_http_tools_list(source)?
    } else if let Some(cmd_line) = source.strip_prefix("stdio:") {
        fetch_stdio_tools_list(cmd_line.trim())?
    } else {
        std::fs::read_to_string(source)
            .map_err(|e| format!("Failed to read MCP schema file '{}': {}", source, e))?
    };

    parse_tools_from_json(&raw_json)
}

fn fetch_http_tools_list(url: &str) -> Result<String, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("Unsupported HTTP URL: {}", url))?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/mcp"),
    };
    let mut stream = TcpStream::connect(host_port)
        .map_err(|e| format!("Failed to connect to MCP server '{}': {}", host_port, e))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_port}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{body}",
        len = body.len()
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Failed to send MCP tools/list request: {}", e))?;

    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|e| format!("Failed to read MCP tools/list response: {}", e))?;

    let (_, resp_body) = response
        .split_once("\r\n\r\n")
        .ok_or_else(|| "Malformed HTTP response from MCP server".to_string())?;
    Ok(resp_body.trim().to_string())
}

fn fetch_stdio_tools_list(cmd_line: &str) -> Result<String, String> {
    let parts: Vec<&str> = cmd_line.split_whitespace().collect();
    if parts.is_empty() {
        return Err("Empty stdio MCP server command".to_string());
    }
    let mut child = Command::new(parts[0])
        .args(&parts[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to spawn stdio MCP server '{}': {}", parts[0], e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2026-07-28","capabilities":{},"clientInfo":{"name":"nokymac-mcp-import","version":"0.10.0"}}}"#;
        let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#;
        let _ = writeln!(stdin, "{}", init);
        let _ = writeln!(stdin, "{}", list);
        let _ = stdin.flush();
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture stdout from stdio MCP server".to_string())?;
    let reader = BufReader::new(stdout);
    let mut tools_line: Option<String> = None;
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.contains("\"id\":2") || trimmed.contains("\"id\": 2") {
            tools_line = Some(trimmed.to_string());
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    tools_line.ok_or_else(|| "Stdio MCP server did not return a tools/list response".to_string())
}

/// Parse MCP tools from JSON-RPC `tools/list`, `{"tools":[...]}`, or `[...]`.
pub fn parse_tools_from_json(raw: &str) -> Result<Vec<ImportedTool>, String> {
    let val = parse_json_str(raw).map_err(|e| format!("Invalid MCP tools JSON: {}", e))?;
    let tools_arr = match &val {
        JsonVal::Arr(arr) => arr.as_slice(),
        JsonVal::Obj(obj) => {
            if let Some(JsonVal::Arr(arr)) = obj.get("tools") {
                arr.as_slice()
            } else if let Some(JsonVal::Obj(res)) = obj.get("result") {
                match res.get("tools") {
                    Some(JsonVal::Arr(arr)) => arr.as_slice(),
                    _ => return Err("MCP JSON-RPC result missing 'tools' array".to_string()),
                }
            } else {
                return Err(
                    "Expected JSON array, {\"tools\":[...]}, or JSON-RPC {\"result\":{\"tools\":[...]}}"
                        .to_string(),
                );
            }
        }
        _ => return Err("Unexpected top-level JSON value for MCP tools".to_string()),
    };

    let mut out = Vec::new();
    for item in tools_arr {
        let JsonVal::Obj(obj) = item else {
            continue;
        };
        let Some(JsonVal::Str(name)) = obj.get("name") else {
            continue;
        };
        let description = match obj.get("description") {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => format!("Imported MCP tool '{}'", name),
        };
        let input_schema = obj
            .get("inputSchema")
            .cloned()
            .unwrap_or_else(|| JsonVal::Obj(BTreeMap::new()));
        out.push(ImportedTool {
            name: name.clone(),
            description,
            input_schema,
        });
    }
    if out.is_empty() {
        return Err("No MCP tools found in schema source".to_string());
    }
    Ok(out)
}

fn sanitize_ident(raw: &str) -> String {
    let mut s = String::new();
    for (i, ch) in raw.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if i == 0 && ch.is_ascii_digit() {
                s.push('_');
            }
            s.push(ch);
        } else {
            s.push('_');
        }
    }
    if s.is_empty() { "_tool".to_string() } else { s }
}

fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if upper {
                out.push(ch.to_ascii_uppercase());
                upper = false;
            } else {
                out.push(ch);
            }
        } else {
            upper = true;
        }
    }
    if out.is_empty() {
        "Arg".to_string()
    } else {
        out
    }
}

fn schema_to_nk_type(schema: &JsonVal, known_structs: &BTreeSet<String>) -> String {
    let JsonVal::Obj(obj) = schema else {
        return "String".to_string();
    };
    if let Some(JsonVal::Str(r)) = obj.get("$ref")
        && let Some(name) = r.strip_prefix("#/$defs/")
    {
        let clean = sanitize_ident(name);
        if known_structs.contains(&clean) {
            return clean;
        }
    }
    match obj.get("type") {
        Some(JsonVal::Str(t)) => match t.as_str() {
            "integer" => "Int".to_string(),
            "number" => "Float".to_string(),
            "boolean" => "Bool".to_string(),
            "string" => "String".to_string(),
            "array" => {
                let inner = obj
                    .get("items")
                    .map(|it| schema_to_nk_type(it, known_structs))
                    .unwrap_or_else(|| "String".to_string());
                format!("List[{}]", inner)
            }
            _ => "String".to_string(),
        },
        _ => "String".to_string(),
    }
}

fn build_refinement_clause(base_ty: &str, prop_schema: &JsonVal) -> Option<String> {
    let JsonVal::Obj(obj) = prop_schema else {
        return None;
    };
    let mut clauses: Vec<String> = Vec::new();
    if base_ty == "Int" {
        if let Some(JsonVal::Num(min)) = obj.get("minimum") {
            clauses.push(format!("value >= {}", *min as i64));
        }
        if let Some(JsonVal::Num(max)) = obj.get("maximum") {
            clauses.push(format!("value <= {}", *max as i64));
        }
    } else if base_ty == "String" {
        if let Some(JsonVal::Num(min_len)) = obj.get("minLength") {
            clauses.push(format!("value.length >= {}", *min_len as i64));
        }
        if let Some(JsonVal::Num(max_len)) = obj.get("maxLength") {
            clauses.push(format!("value.length <= {}", *max_len as i64));
        }
    }
    if clauses.is_empty() {
        None
    } else {
        Some(clauses.join(" and "))
    }
}

/// Generate a typed, capability-explicit Nokyma `.nk` module from imported MCP tools.
pub fn generate_nokyma_module(
    source: &str,
    tools: &[ImportedTool],
    cap_kind: &str,
) -> Result<String, String> {
    let cap_clean = match cap_kind {
        "NetCap" | "FsCap" | "None" => cap_kind,
        other => {
            return Err(format!(
                "Unsupported --cap '{}': expected NetCap, FsCap, or None",
                other
            ));
        }
    };

    let mut out = String::new();
    out.push_str(&format!(
        "// Auto-generated by `nokymac mcp import {}` (MCP 2026-07-28)\n",
        source
    ));
    out.push_str(&format!(
        "// Capability requirement: {}\n\n",
        if cap_clean == "None" {
            "Pure (no host capability required)"
        } else {
            cap_clean
        }
    ));

    // 1. Collect all $defs structs across all tools (deduplicated)
    let mut defs_map: BTreeMap<String, &BTreeMap<String, JsonVal>> = BTreeMap::new();
    for tool in tools {
        if let JsonVal::Obj(schema_obj) = &tool.input_schema
            && let Some(JsonVal::Obj(defs)) = schema_obj.get("$defs")
        {
            for (def_name, def_val) in defs {
                if let JsonVal::Obj(def_obj) = def_val {
                    defs_map.insert(sanitize_ident(def_name), def_obj);
                }
            }
        }
    }
    let known_structs: BTreeSet<String> = defs_map.keys().cloned().collect();

    for (struct_name, def_obj) in &defs_map {
        out.push_str(&format!("struct {} {{\n", struct_name));
        if let Some(JsonVal::Obj(props)) = def_obj.get("properties") {
            let prop_list: Vec<(&String, &JsonVal)> = props.iter().collect();
            for (idx, (fname, fschema)) in prop_list.iter().enumerate() {
                let fty = schema_to_nk_type(fschema, &known_structs);
                let comma = if idx + 1 < prop_list.len() { "," } else { "" };
                out.push_str(&format!(
                    "    {}: {}{}\n",
                    sanitize_ident(fname),
                    fty,
                    comma
                ));
            }
        }
        out.push_str("}\n\n");
    }

    // 2. Emit refinement type aliases & typed wrapper functions
    let mut emitted_types: BTreeSet<String> = BTreeSet::new();
    let is_http_source = source.starts_with("http://") || source.starts_with("https://");

    for tool in tools {
        let fn_name = sanitize_ident(&tool.name);
        let mut params_nk: Vec<(String, String, String)> = Vec::new(); // (pname, nk_ty, base_ty)

        if let JsonVal::Obj(schema_obj) = &tool.input_schema
            && let Some(JsonVal::Obj(props)) = schema_obj.get("properties")
        {
            for (pname, pschema) in props {
                let clean_p = sanitize_ident(pname);
                let base_ty = schema_to_nk_type(pschema, &known_structs);
                let param_ty = if let Some(clause) = build_refinement_clause(&base_ty, pschema) {
                    let alias = format!(
                        "{}{}Arg",
                        to_pascal_case(&fn_name),
                        to_pascal_case(&clean_p)
                    );
                    if emitted_types.insert(alias.clone()) {
                        out.push_str(&format!("type {} = {} where {}\n", alias, base_ty, clause));
                    }
                    alias
                } else {
                    base_ty.clone()
                };
                params_nk.push((clean_p, param_ty, base_ty));
            }
        }

        if !emitted_types.is_empty() {
            out.push('\n');
        }

        let desc_clean = tool.description.replace('\n', " ");
        out.push_str(&format!("/// @mcp_imported {}\n", tool.name));
        out.push_str(&format!("/// {}\n", desc_clean));

        let mut sig_parts: Vec<String> = Vec::new();
        if cap_clean == "NetCap" {
            sig_parts.push("net: borrow NetCap".to_string());
        } else if cap_clean == "FsCap" {
            sig_parts.push("fs: borrow FsCap".to_string());
        }
        for (pname, pty, _) in &params_nk {
            sig_parts.push(format!("{}: {}", pname, pty));
        }

        let use_http_call = is_http_source && cap_clean == "NetCap";
        let ret_ty = if use_http_call {
            "Result[String, DriverError]"
        } else {
            "Result[String, String]"
        };

        out.push_str(&format!(
            "fn {}({}) -> {} {{\n",
            fn_name,
            sig_parts.join(", "),
            ret_ty
        ));
        out.push_str("    let mut args_map: Map[String, String] = map_new()\n");
        for (pname, _, base_ty) in &params_nk {
            let val_expr = if base_ty == "String" {
                pname.clone()
            } else {
                format!("to_string({})", pname)
            };
            out.push_str(&format!("    args_map[\"{}\"] = {}\n", pname, val_expr));
        }
        let escaped_tool = tool.name.replace('"', "\\\"");
        out.push_str(&format!(
            "    let payload = \"{{\\\"jsonrpc\\\":\\\"2.0\\\",\\\"id\\\":1,\\\"method\\\":\\\"tools/call\\\",\\\"params\\\":{{\\\"name\\\":\\\"{}\\\",\\\"arguments\\\":\" + json_stringify(args_map) + \"}}}}\"\n",
            escaped_tool
        ));
        if use_http_call {
            let escaped_url = source.replace('"', "\\\"");
            out.push_str(&format!(
                "    return http_post_json_try(net, \"{}\", payload)\n",
                escaped_url
            ));
        } else {
            out.push_str("    return Ok(payload)\n");
        }
        out.push_str("}\n\n");
    }

    Ok(out)
}
