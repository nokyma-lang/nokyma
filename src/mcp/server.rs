use super::introspect::inspect_program;
use crate::diagnostics::Diagnostic;
use crate::frontend::ast::Program;
use crate::frontend::{lexer, loader, parser};
use crate::ir::{lower, perceus};
use crate::runtime::bytecode::{BytecodeCompiler, BytecodeVm, disassemble};
use crate::runtime::vm::{Value, VmLimits};
use crate::semantic::typecheck::TypeChecker;
use crate::stdlib::core::format_value;
use crate::stdlib::json::{JsonVal, escape_json_str, parse_json_str};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::Path;

const DEFAULT_MCP_MAX_STEPS: u64 = 100_000;
const DEFAULT_MCP_MAX_ALLOC: usize = 65_536;

/// Ejecuta el servidor Model Context Protocol (MCP) JSON-RPC 2.0 sobre `stdio`.
pub fn run_stdio_server() -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = handle_mcp_request_line(&line) {
            writeln!(stdout, "{}", resp)?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// Procesa una línea JSON-RPC 2.0 MCP y devuelve `Some(json_response)` para peticiones con `id`,
/// o `None` para notificaciones (`notifications/initialized`, etc.).
pub fn handle_mcp_request_line(line: &str) -> Option<String> {
    let parsed = match parse_json_str(line) {
        Ok(JsonVal::Obj(map)) => map,
        _ => {
            return Some(jsonrpc_error(
                "null",
                -32700,
                "Parse error: se esperaba objeto JSON-RPC 2.0",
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
                    "Invalid Request: falta 'method'",
                ))
            } else {
                None
            };
        }
    };

    // Las notificaciones sin `id` (ej. `notifications/initialized`) no emiten respuesta
    if !has_id {
        return None;
    }

    let params = match parsed.get("params") {
        Some(JsonVal::Obj(m)) => m.clone(),
        _ => BTreeMap::new(),
    };

    match method {
        "initialize" => {
            let result = concat!(
                "{\"capabilities\":{\"tools\":{\"listChanged\":false}},",
                "\"protocolVersion\":\"2024-11-05\",",
                "\"serverInfo\":{\"name\":\"nokymac-mcp\",\"version\":\"2.0.0\"}}"
            );
            Some(jsonrpc_ok(&id_json, result))
        }
        "ping" => Some(jsonrpc_ok(&id_json, "{}")),
        "tools/list" => Some(jsonrpc_ok(&id_json, tools_list_json())),
        "tools/call" => Some(dispatch_tool_call(&id_json, &params)),
        other => Some(jsonrpc_error(
            &id_json,
            -32601,
            &format!("Method not found: {}", other),
        )),
    }
}

fn resolve_mcp_lang(args: &BTreeMap<String, JsonVal>) -> crate::i18n::Lang {
    match args.get("lang") {
        Some(JsonVal::Str(s)) => crate::i18n::resolve_lang(Some(s)),
        _ => crate::i18n::Lang::En,
    }
}

fn localized_diag_json(
    phase: &str,
    file: &str,
    raw_message: String,
    lang: crate::i18n::Lang,
    source: Option<&str>,
    span: Option<&crate::frontend::ast::Span>,
) -> String {
    let (code, cargs) = match crate::i18n::classify_static_error(phase, &raw_message) {
        Some((c, a)) => (Some(c), a),
        None => (None, vec![]),
    };
    Diagnostic::error_localized(
        phase,
        file,
        code,
        &cargs,
        raw_message,
        None,
        lang,
        source,
        span,
    )
    .to_json()
}

fn dispatch_tool_call(id_json: &str, params: &BTreeMap<String, JsonVal>) -> String {
    let tool_name = match params.get("name") {
        Some(JsonVal::Str(n)) => n.as_str(),
        _ => {
            return jsonrpc_error(
                id_json,
                -32602,
                "Invalid params: falta 'name' en tools/call",
            );
        }
    };
    let args = match params.get("arguments") {
        Some(JsonVal::Obj(a)) => a.clone(),
        _ => BTreeMap::new(),
    };
    let lang = resolve_mcp_lang(&args);

    let (is_error, payload_text) = match tool_name {
        "nokyma_check" => match load_and_check(&args, lang) {
            Ok((label, _prog)) => (
                false,
                Diagnostic::ok_with_lang(&label, crate::i18n::check_ok_message(lang), lang)
                    .to_json(),
            ),
            Err(diag_json) => (true, diag_json),
        },
        "nokyma_inspect" => match load_and_check(&args, lang) {
            Ok((label, prog)) => {
                let manifest = inspect_program(&label, &prog);
                (false, manifest.to_json())
            }
            Err(diag_json) => (true, diag_json),
        },
        "nokyma_disasm" => match load_and_check(&args, lang) {
            Ok((_label, prog)) => {
                let mut lowerer = lower::LoweringContext::new();
                let mut ir = lowerer.lower_program(&prog);
                perceus::PerceusPass::transform_module(&mut ir);
                match BytecodeCompiler::compile_module(&ir) {
                    Ok(compiled) => (false, disassemble(&compiled)),
                    Err(e) => (
                        true,
                        format!("{{\"ok\":false,\"error\":{}}}", escape_json_str(&e)),
                    ),
                }
            }
            Err(diag_json) => (true, diag_json),
        },
        "nokyma_explain" => match args.get("code") {
            Some(JsonVal::Str(c)) => match crate::i18n::explain_json(&c.to_ascii_uppercase(), lang)
            {
                Some(j) => (false, j),
                None => (
                    true,
                    format!(
                        "{{\"ok\":false,\"error\":\"unknown_code\",\"code\":{}}}",
                        escape_json_str(c)
                    ),
                ),
            },
            _ => {
                let items: Vec<String> = crate::i18n::all_codes()
                    .iter()
                    .map(|c| format!("\"{}\"", c))
                    .collect();
                (
                    false,
                    format!(
                        "{{\"lang\":\"{}\",\"codes\":[{}]}}",
                        lang.tag(),
                        items.join(",")
                    ),
                )
            }
        },
        "nokyma_run" => execute_sandboxed(&args, lang),
        unknown => {
            return jsonrpc_error(
                id_json,
                -32602,
                &format!("Herramienta MCP desconocida: {}", unknown),
            );
        }
    };

    let result = format!(
        "{{\"content\":[{{\"text\":{},\"type\":\"text\"}}],\"isError\":{}}}",
        escape_json_str(&payload_text),
        is_error
    );
    jsonrpc_ok(id_json, &result)
}

fn load_and_check(
    args: &BTreeMap<String, JsonVal>,
    lang: crate::i18n::Lang,
) -> Result<(String, Program), String> {
    if let Some(JsonVal::Str(path)) = args.get("path") {
        let (prog, entry_src) = loader::load_program_from_file(Path::new(path)).map_err(|err| {
            localized_diag_json(
                err.phase,
                &err.file.display().to_string(),
                err.message,
                lang,
                err.source.as_deref(),
                err.span.as_ref(),
            )
        })?;
        let mut checker = TypeChecker::new();
        checker.check_program(&prog).map_err(|e| {
            localized_diag_json(
                "typecheck",
                path,
                e.message,
                lang,
                Some(&entry_src),
                Some(&e.span),
            )
        })?;
        return Ok((path.clone(), prog));
    }

    if let Some(JsonVal::Str(source)) = args.get("source") {
        let label = "<inline.nk>".to_string();
        let tokens = lexer::tokenize(source).map_err(|(msg, sp)| {
            localized_diag_json("lex", &label, msg, lang, Some(source), Some(&sp))
        })?;
        let prog = parser::Parser::new(tokens).parse_program().map_err(|err| {
            localized_diag_json(
                "parse",
                &label,
                err.message,
                lang,
                Some(source),
                Some(&err.span),
            )
        })?;
        let mut checker = TypeChecker::new();
        checker.check_program(&prog).map_err(|e| {
            localized_diag_json(
                "typecheck",
                &label,
                e.message,
                lang,
                Some(source),
                Some(&e.span),
            )
        })?;
        return Ok((label, prog));
    }

    Err(Diagnostic::error(
        "mcp",
        "<none>",
        "Provide either 'path' or 'source'".into(),
        None,
        None,
    )
    .to_json())
}

fn execute_sandboxed(args: &BTreeMap<String, JsonVal>, lang: crate::i18n::Lang) -> (bool, String) {
    let (_label, prog) = match load_and_check(args, lang) {
        Ok(pair) => pair,
        Err(diag_json) => return (true, diag_json),
    };

    let max_steps = match args.get("max_steps") {
        Some(JsonVal::Num(n)) if *n > 0.0 => *n as u64,
        _ => DEFAULT_MCP_MAX_STEPS,
    };
    let max_alloc = match args.get("max_alloc") {
        Some(JsonVal::Num(n)) if *n > 0.0 => *n as usize,
        _ => DEFAULT_MCP_MAX_ALLOC,
    };

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&prog);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = match ir.functions.iter().find(|f| f.name == "main") {
        Some(f) => f,
        None => {
            return (
                true,
                "{\"ok\":false,\"phase\":\"link\",\"message\":\"No se encontró 'main'\"}".into(),
            );
        }
    };
    let input_args = if main_fn.params.is_empty() {
        vec![]
    } else {
        vec![Value::Tensor(100)]
    };

    let compiled = match BytecodeCompiler::compile_module(&ir) {
        Ok(c) => c,
        Err(e) => {
            return (
                true,
                format!(
                    "{{\"ok\":false,\"phase\":\"bytecode\",\"message\":{}}}",
                    escape_json_str(&e)
                ),
            );
        }
    };

    let mut vm = BytecodeVm::new(compiled).with_limits(VmLimits {
        max_steps: Some(max_steps),
        max_collection_items: Some(max_alloc),
    });

    match vm.execute_function("main", input_args) {
        Ok(val) => {
            let st = vm.memory_stats();
            let ok_payload = format!(
                "{{\"ok\":true,\"result\":{},\"stats\":{{\"drops\":{},\"dups\":{},\"in_place_reuses\":{},\"moves\":{},\"spawns\":{},\"steps\":{}}}}}",
                escape_json_str(&format_value(&val)),
                st.drops,
                st.dups,
                st.in_place_reuses,
                st.moves,
                st.spawns,
                st.steps
            );
            (false, ok_payload)
        }
        Err(err) => {
            let loc = crate::i18n::localize_runtime_error(&err, lang);
            let help_json = match &loc.help {
                Some(h) => escape_json_str(h),
                None => "null".into(),
            };
            (
                true,
                format!(
                    "{{\"ok\":false,\"phase\":\"runtime\",\"code\":{},\"category\":{},\"lang\":\"{}\",\"message\":{},\"message_en\":{},\"help\":{}}}",
                    escape_json_str(&loc.code),
                    escape_json_str(loc.category),
                    lang.tag(),
                    escape_json_str(&loc.message),
                    escape_json_str(&loc.message_en),
                    help_json
                ),
            )
        }
    }
}

fn jsonrpc_ok(id_json: &str, result_json: &str) -> String {
    format!(
        "{{\"id\":{},\"jsonrpc\":\"2.0\",\"result\":{}}}",
        id_json, result_json
    )
}

fn jsonrpc_error(id_json: &str, code: i64, message: &str) -> String {
    format!(
        "{{\"error\":{{\"code\":{},\"message\":{}}},\"id\":{},\"jsonrpc\":\"2.0\"}}",
        code,
        escape_json_str(message),
        id_json
    )
}

fn tools_list_json() -> &'static str {
    concat!(
        "{\"tools\":[",
        "{\"description\":\"Statically validates Nokyma (.nk) modules, interfaces, refined types, Perceus linearity, and Share-Nothing concurrency with localized NKxxxx diagnostics.\",",
        "\"inputSchema\":{\"properties\":{\"lang\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_check\"},",
        "{\"description\":\"Extracts the AI-First Manifest (interfaces, requires/ensures contracts, refined types, and required capabilities) without bodies or comments.\",",
        "\"inputSchema\":{\"properties\":{\"lang\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_inspect\"},",
        "{\"description\":\"Compiles and runs Nokyma code on BytecodeVm with mandatory safety quotas (max_steps, max_alloc), returning the result and Perceus metrics.\",",
        "\"inputSchema\":{\"properties\":{\"lang\":{\"type\":\"string\"},\"max_alloc\":{\"type\":\"integer\"},\"max_steps\":{\"type\":\"integer\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_run\"},",
        "{\"description\":\"Disassembles a Nokyma program showing stack opcodes and deterministic Perceus instructions (PERCEUS_DUP, PERCEUS_DROP, MOVE_VAR).\",",
        "\"inputSchema\":{\"properties\":{\"lang\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_disasm\"},",
        "{\"description\":\"Explains any NKxxxx diagnostic code with localized help and compiler-verified bad/good examples in 8 languages (en, es, fr, de, pt, it, ja, zh).\",",
        "\"inputSchema\":{\"properties\":{\"code\":{\"type\":\"string\"},\"lang\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_explain\"}",
        "]}"
    )
}
