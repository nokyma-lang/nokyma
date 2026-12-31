//! 2-Tool MCP Agent Code Executor (`search` + `execute`) with Pre-Execution
//! Human-Readable Permission Manifest, Capability Ceiling Gate, WASM/VM Execution,
//! and JSONL Audit Logging (`nokymac mcp-executor`).
//!
//! Uses the unified MCP `2026-07-28` JSON-RPC engine in [`crate::mcp::protocol`].

use crate::codegen::wasm_emit;
use crate::frontend::lexer::tokenize;
use crate::frontend::parser::Parser;
use crate::ir::{lower, perceus};
use crate::mcp::importer::{ImportedTool, generate_nokyma_module};
use crate::mcp::introspect::inspect_program;
use crate::mcp::protocol::{
    McpServerInfo, McpToolBackend, dispatch_mcp_jsonrpc_line, jsonrpc_error, jsonrpc_ok,
};
use crate::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use crate::runtime::vm::VmLimits;
use crate::semantic::typecheck::TypeChecker;
use crate::stdlib::json::{JsonVal, escape_json_str};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const ALL_HOST_CAPS: [&str; 6] = [
    "FsCap", "NetCap", "EnvCap", "ClockCap", "RandCap", "StdioCap",
];

#[derive(Debug, Clone, Default)]
pub struct ExecutorConfig {
    pub catalog: Vec<ImportedTool>,
    pub allowed_caps: Vec<String>,
    pub limits: VmLimits,
    pub audit_log_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ExecutionPermissionManifest {
    pub summary: String,
    pub required_capabilities: Vec<String>,
    pub denied_capabilities: Vec<String>,
    pub escalated_capabilities: Vec<String>,
    pub functions: Vec<String>,
    pub wasm_eligible: bool,
    pub wasm_bytes: usize,
}

/// Analyze `.nk` source statically and produce a human-readable pre-execution permission manifest.
pub fn build_permission_manifest(
    source: &str,
    allowed_caps: &[String],
) -> Result<(ExecutionPermissionManifest, crate::ir::IrModule), String> {
    let tokens = tokenize(source).map_err(|e| format!("Lex error: {}", e.0))?;
    let mut parser = Parser::new(tokens);
    let program = parser
        .parse_program()
        .map_err(|e| format!("Parse error: {}", e.message))?;
    let mut tc = TypeChecker::new();
    tc.check_program(&program)
        .map_err(|e| format!("Typecheck error: {}", e.message))?;

    let manifest = inspect_program("<mcp-executor>", &program);
    let mut required_set: BTreeSet<String> = BTreeSet::new();
    let mut fn_names: Vec<String> = Vec::new();
    for f in &manifest.functions {
        fn_names.push(f.name.clone());
        for c in &f.capabilities {
            required_set.insert(c.clone());
        }
    }
    let required_capabilities: Vec<String> = required_set.iter().cloned().collect();
    let allowed_set: BTreeSet<&str> = allowed_caps.iter().map(String::as_str).collect();
    let escalated_capabilities: Vec<String> = required_capabilities
        .iter()
        .filter(|c| !allowed_set.contains(c.as_str()))
        .cloned()
        .collect();
    let denied_capabilities: Vec<String> = ALL_HOST_CAPS
        .iter()
        .filter(|c| !required_set.contains(**c))
        .map(|s| (*s).to_string())
        .collect();

    let summary = if required_capabilities.is_empty() {
        format!(
            "Pure computation (functions: [{}]): no filesystem, no network, no environment, no clock, no randomness.",
            fn_names.join(", ")
        )
    } else {
        format!(
            "Will require capabilities: [{}]; functions: [{}]; unused/denied: [{}].",
            required_capabilities.join(", "),
            fn_names.join(", "),
            denied_capabilities.join(", ")
        )
    };

    let mut lowerer = lower::LoweringContext::new();
    let mut ir_module = lowerer.lower_program(&program);
    perceus::PerceusPass::transform_module(&mut ir_module);

    // Check real WASM binary emission eligibility
    let (wasm_eligible, wasm_bytes) =
        match wasm_emit::emit_wasm_binary(&ir_module, &wasm_emit::WasmEmitOptions::default()) {
            Ok(bytes) => (true, bytes.len()),
            Err(_) => (false, 0),
        };

    Ok((
        ExecutionPermissionManifest {
            summary,
            required_capabilities,
            denied_capabilities,
            escalated_capabilities,
            functions: fn_names,
            wasm_eligible,
            wasm_bytes,
        },
        ir_module,
    ))
}

fn manifest_to_json(m: &ExecutionPermissionManifest) -> JsonVal {
    let mut obj = BTreeMap::new();
    obj.insert("summary".to_string(), JsonVal::Str(m.summary.clone()));
    obj.insert(
        "required_capabilities".to_string(),
        JsonVal::Arr(
            m.required_capabilities
                .iter()
                .map(|s| JsonVal::Str(s.clone()))
                .collect(),
        ),
    );
    obj.insert(
        "denied_capabilities".to_string(),
        JsonVal::Arr(
            m.denied_capabilities
                .iter()
                .map(|s| JsonVal::Str(s.clone()))
                .collect(),
        ),
    );
    obj.insert(
        "escalated_capabilities".to_string(),
        JsonVal::Arr(
            m.escalated_capabilities
                .iter()
                .map(|s| JsonVal::Str(s.clone()))
                .collect(),
        ),
    );
    obj.insert(
        "functions".to_string(),
        JsonVal::Arr(
            m.functions
                .iter()
                .map(|s| JsonVal::Str(s.clone()))
                .collect(),
        ),
    );
    obj.insert("wasm_eligible".to_string(), JsonVal::Bool(m.wasm_eligible));
    obj.insert("wasm_bytes".to_string(), JsonVal::Num(m.wasm_bytes as f64));
    JsonVal::Obj(obj)
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn append_audit_log(path: &PathBuf, entry: &JsonVal) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", entry.to_canonical_string());
    }
}

fn format_vm_value(val: &crate::runtime::vm::Value) -> String {
    match val {
        crate::runtime::vm::Value::Int(n) => n.to_string(),
        crate::runtime::vm::Value::Float(f) => f.to_string(),
        crate::runtime::vm::Value::Bool(b) => b.to_string(),
        crate::runtime::vm::Value::String(s) => s.as_ref().clone(),
        crate::runtime::vm::Value::Unit => "()".to_string(),
        other => format!("{:?}", other),
    }
}

pub struct ExecutorBackend<'a> {
    pub config: &'a ExecutorConfig,
}

impl McpToolBackend for ExecutorBackend<'_> {
    fn tools_array_json(&self) -> String {
        r#"[{"name":"search","description":"Search available MCP tools in the executor catalog and return compact typed Nokyma signatures.","inputSchema":{"type":"object","properties":{"query":{"type":"string","description":"Case-insensitive keyword to match tool names or descriptions (empty returns all)."},"limit":{"type":"integer","description":"Maximum number of tools to return (default: 10)."}},"required":[]}},{"name":"execute","description":"Statically audit permissions, verify capability ceiling fail-closed, and execute Nokyma (.nk) orchestration code under deterministic step/memory budgets.","inputSchema":{"type":"object","properties":{"code":{"type":"string","description":"Nokyma (.nk) source code to audit and execute."},"function":{"type":"string","description":"Entrypoint function name (default: main)."},"dry_run":{"type":"boolean","description":"If true, return the human-readable permission manifest and WASM eligibility without executing."}},"required":["code"]}}]"#
            .to_string()
    }

    fn call_tool(&self, id_json: &str, params: &BTreeMap<String, JsonVal>) -> String {
        let tool_name = match params.get("name") {
            Some(JsonVal::Str(s)) => s.as_str(),
            _ => return jsonrpc_error(id_json, -32602, "Missing tool 'name'"),
        };
        let empty = BTreeMap::new();
        let args = match params.get("arguments") {
            Some(JsonVal::Obj(m)) => m,
            _ => &empty,
        };
        let res = match tool_name {
            "search" => self.handle_search(args),
            "execute" => self.handle_execute(args),
            other => Err(format!(
                "Unknown executor tool '{}'. Available tools: search, execute.",
                other
            )),
        };
        match res {
            Ok(text_json) => {
                let result = format!(
                    "{{\"content\":[{{\"type\":\"text\",\"text\":{}}}],\"isError\":false}}",
                    escape_json_str(&text_json)
                );
                jsonrpc_ok(id_json, &result)
            }
            Err(err) => {
                let result = format!(
                    "{{\"content\":[{{\"type\":\"text\",\"text\":{}}}],\"isError\":true}}",
                    escape_json_str(&err)
                );
                jsonrpc_ok(id_json, &result)
            }
        }
    }
}

impl ExecutorBackend<'_> {
    fn handle_search(&self, args: &BTreeMap<String, JsonVal>) -> Result<String, String> {
        let query = match args.get("query") {
            Some(JsonVal::Str(s)) => s.to_lowercase(),
            _ => String::new(),
        };
        let limit = match args.get("limit") {
            Some(JsonVal::Num(n)) if *n > 0.0 => *n as usize,
            _ => 10,
        };

        let matched: Vec<&ImportedTool> = self
            .config
            .catalog
            .iter()
            .filter(|t| {
                query.is_empty()
                    || t.name.to_lowercase().contains(&query)
                    || t.description.to_lowercase().contains(&query)
            })
            .take(limit)
            .collect();

        let mut items = Vec::new();
        for t in &matched {
            let mut item = BTreeMap::new();
            item.insert("name".to_string(), JsonVal::Str(t.name.clone()));
            item.insert(
                "description".to_string(),
                JsonVal::Str(t.description.clone()),
            );
            if let Ok(nk_stub) = generate_nokyma_module("catalog", &[(*t).clone()], "NetCap") {
                item.insert("nokyma_binding".to_string(), JsonVal::Str(nk_stub));
            }
            items.push(JsonVal::Obj(item));
        }

        let mut resp = BTreeMap::new();
        resp.insert("ok".to_string(), JsonVal::Bool(true));
        resp.insert(
            "total_catalog".to_string(),
            JsonVal::Num(self.config.catalog.len() as f64),
        );
        resp.insert("matched".to_string(), JsonVal::Num(items.len() as f64));
        resp.insert("tools".to_string(), JsonVal::Arr(items));
        let out_val = JsonVal::Obj(resp);

        if let Some(log_path) = &self.config.audit_log_path {
            let mut audit = BTreeMap::new();
            audit.insert(
                "timestamp_ms".to_string(),
                JsonVal::Num(now_unix_ms() as f64),
            );
            audit.insert("tool".to_string(), JsonVal::Str("search".to_string()));
            audit.insert("query".to_string(), JsonVal::Str(query));
            audit.insert("matched".to_string(), JsonVal::Num(matched.len() as f64));
            append_audit_log(log_path, &JsonVal::Obj(audit));
        }

        Ok(out_val.to_canonical_string())
    }

    fn handle_execute(&self, args: &BTreeMap<String, JsonVal>) -> Result<String, String> {
        let code = match args.get("code") {
            Some(JsonVal::Str(s)) => s.as_str(),
            _ => return Err("Missing required string argument 'code'".to_string()),
        };
        let entry_fn = match args.get("function") {
            Some(JsonVal::Str(s)) if !s.trim().is_empty() => s.as_str(),
            _ => "main",
        };
        let dry_run = matches!(args.get("dry_run"), Some(JsonVal::Bool(true)));

        let (manifest, ir_module) = match build_permission_manifest(code, &self.config.allowed_caps)
        {
            Ok(pair) => pair,
            Err(err) => {
                let mut resp = BTreeMap::new();
                resp.insert("ok".to_string(), JsonVal::Bool(false));
                resp.insert("blocked".to_string(), JsonVal::Bool(true));
                resp.insert(
                    "blocked_reason".to_string(),
                    JsonVal::Str("compile_or_capability_error".to_string()),
                );
                resp.insert("error".to_string(), JsonVal::Str(err.clone()));
                let out_val = JsonVal::Obj(resp);
                if let Some(log_path) = &self.config.audit_log_path {
                    let mut audit = BTreeMap::new();
                    audit.insert(
                        "timestamp_ms".to_string(),
                        JsonVal::Num(now_unix_ms() as f64),
                    );
                    audit.insert("tool".to_string(), JsonVal::Str("execute".to_string()));
                    audit.insert("ok".to_string(), JsonVal::Bool(false));
                    audit.insert("blocked".to_string(), JsonVal::Bool(true));
                    audit.insert(
                        "blocked_reason".to_string(),
                        JsonVal::Str("compile_or_capability_error".to_string()),
                    );
                    audit.insert("error".to_string(), JsonVal::Str(err));
                    append_audit_log(log_path, &JsonVal::Obj(audit));
                }
                return Ok(out_val.to_canonical_string());
            }
        };

        // Fail-closed capability ceiling check BEFORE execution
        if !manifest.escalated_capabilities.is_empty() {
            let mut resp = BTreeMap::new();
            resp.insert("ok".to_string(), JsonVal::Bool(false));
            resp.insert("blocked".to_string(), JsonVal::Bool(true));
            resp.insert(
                "blocked_reason".to_string(),
                JsonVal::Str("capability_ceiling_exceeded".to_string()),
            );
            resp.insert("manifest".to_string(), manifest_to_json(&manifest));
            let out_val = JsonVal::Obj(resp);
            if let Some(log_path) = &self.config.audit_log_path {
                let mut audit = BTreeMap::new();
                audit.insert(
                    "timestamp_ms".to_string(),
                    JsonVal::Num(now_unix_ms() as f64),
                );
                audit.insert("tool".to_string(), JsonVal::Str("execute".to_string()));
                audit.insert("ok".to_string(), JsonVal::Bool(false));
                audit.insert("blocked".to_string(), JsonVal::Bool(true));
                audit.insert(
                    "blocked_reason".to_string(),
                    JsonVal::Str("capability_ceiling_exceeded".to_string()),
                );
                audit.insert("manifest".to_string(), manifest_to_json(&manifest));
                append_audit_log(log_path, &JsonVal::Obj(audit));
            }
            return Ok(out_val.to_canonical_string());
        }

        if dry_run {
            let mut resp = BTreeMap::new();
            resp.insert("ok".to_string(), JsonVal::Bool(true));
            resp.insert("dry_run".to_string(), JsonVal::Bool(true));
            resp.insert("manifest".to_string(), manifest_to_json(&manifest));
            let out_val = JsonVal::Obj(resp);
            if let Some(log_path) = &self.config.audit_log_path {
                let mut audit = BTreeMap::new();
                audit.insert(
                    "timestamp_ms".to_string(),
                    JsonVal::Num(now_unix_ms() as f64),
                );
                audit.insert("tool".to_string(), JsonVal::Str("execute".to_string()));
                audit.insert("dry_run".to_string(), JsonVal::Bool(true));
                audit.insert("ok".to_string(), JsonVal::Bool(true));
                audit.insert("manifest".to_string(), manifest_to_json(&manifest));
                append_audit_log(log_path, &JsonVal::Obj(audit));
            }
            return Ok(out_val.to_canonical_string());
        }

        let compiled = BytecodeCompiler::compile_module(&ir_module)
            .map_err(|e| format!("Bytecode compile error: {}", e))?;
        let mut vm = BytecodeVm::new(compiled).with_limits(self.config.limits);
        match vm.execute_function(entry_fn, Vec::new()) {
            Ok(val) => {
                let stats = vm.memory_stats();
                let mut resp = BTreeMap::new();
                resp.insert("ok".to_string(), JsonVal::Bool(true));
                resp.insert("blocked".to_string(), JsonVal::Bool(false));
                resp.insert("result".to_string(), JsonVal::Str(format_vm_value(&val)));
                resp.insert("steps_used".to_string(), JsonVal::Num(stats.steps as f64));
                resp.insert("manifest".to_string(), manifest_to_json(&manifest));
                let out_val = JsonVal::Obj(resp);
                if let Some(log_path) = &self.config.audit_log_path {
                    let mut audit = BTreeMap::new();
                    audit.insert(
                        "timestamp_ms".to_string(),
                        JsonVal::Num(now_unix_ms() as f64),
                    );
                    audit.insert("tool".to_string(), JsonVal::Str("execute".to_string()));
                    audit.insert("ok".to_string(), JsonVal::Bool(true));
                    audit.insert("steps_used".to_string(), JsonVal::Num(stats.steps as f64));
                    audit.insert("manifest".to_string(), manifest_to_json(&manifest));
                    append_audit_log(log_path, &JsonVal::Obj(audit));
                }
                Ok(out_val.to_canonical_string())
            }
            Err(err) => {
                let mut resp = BTreeMap::new();
                resp.insert("ok".to_string(), JsonVal::Bool(false));
                resp.insert("blocked".to_string(), JsonVal::Bool(false));
                resp.insert("error".to_string(), JsonVal::Str(err.clone()));
                resp.insert("manifest".to_string(), manifest_to_json(&manifest));
                let out_val = JsonVal::Obj(resp);
                if let Some(log_path) = &self.config.audit_log_path {
                    let mut audit = BTreeMap::new();
                    audit.insert(
                        "timestamp_ms".to_string(),
                        JsonVal::Num(now_unix_ms() as f64),
                    );
                    audit.insert("tool".to_string(), JsonVal::Str("execute".to_string()));
                    audit.insert("ok".to_string(), JsonVal::Bool(false));
                    audit.insert("error".to_string(), JsonVal::Str(err));
                    append_audit_log(log_path, &JsonVal::Obj(audit));
                }
                Ok(out_val.to_canonical_string())
            }
        }
    }
}

/// Dispatch a single JSON-RPC 2.0 line against the 2-tool MCP executor.
pub fn dispatch_executor_jsonrpc(config: &ExecutorConfig, line: &str) -> Option<String> {
    let info = McpServerInfo {
        name: "nokyma-mcp-executor",
        version: env!("CARGO_PKG_VERSION"),
    };
    let backend = ExecutorBackend { config };
    dispatch_mcp_jsonrpc_line(&info, &backend, line)
}

/// Run the 2-tool MCP executor over stdio (`nokymac mcp-executor`).
pub fn run_executor_stdio(config: &ExecutorConfig) -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = dispatch_executor_jsonrpc(config, &line) {
            writeln!(out, "{}", resp)?;
            out.flush()?;
        }
    }
    Ok(())
}
