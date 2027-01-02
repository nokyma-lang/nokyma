use super::introspect::inspect_program;
use super::protocol::{McpServerInfo, McpToolBackend, dispatch_mcp_jsonrpc_line};
use crate::diagnostics::Diagnostic;
use crate::frontend::ast::Program;
use crate::frontend::loader;
use crate::ir::{lower, perceus};
use crate::runtime::bytecode::{BytecodeCompiler, BytecodeVm, disassemble};
use crate::runtime::vm::VmLimits;
use crate::semantic::typecheck::TypeChecker;
use crate::stdlib::core::{begin_stdout_capture, finish_stdout_capture, format_value};
use crate::stdlib::docs_catalog::lookup_primitive_doc;
use crate::stdlib::fixed_signatures;
use crate::stdlib::json::{JsonVal, escape_json_str};
use crate::test_runner::{run_tests_from_source, run_tests_with_limits};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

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

struct CompilerMcpBackend;

impl McpToolBackend for CompilerMcpBackend {
    fn tools_array_json(&self) -> String {
        let full = tools_list_json();
        full.strip_prefix("{\"tools\":")
            .and_then(|s| s.strip_suffix('}'))
            .unwrap_or("[]")
            .to_string()
    }

    fn call_tool(&self, id_json: &str, params: &BTreeMap<String, JsonVal>) -> String {
        dispatch_tool_call(id_json, params)
    }
}

/// Procesa una línea JSON-RPC 2.0 MCP usando el motor unificado MCP `2026-07-28` y devuelve
/// `Some(json_response)` para peticiones con `id`, o `None` para notificaciones.
pub fn handle_mcp_request_line(line: &str) -> Option<String> {
    let info = McpServerInfo {
        name: "nokymac-mcp",
        version: env!("CARGO_PKG_VERSION"),
    };
    dispatch_mcp_jsonrpc_line(&info, &CompilerMcpBackend, line)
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

    let compact_mode = matches!(args.get("compact"), Some(JsonVal::Bool(true)));
    let max_bytes_arg = match args.get("max_bytes") {
        Some(JsonVal::Num(n))
            if *n >= crate::context::MIN_CONTEXT_MAX_BYTES as f64 && n.fract() == 0.0 =>
        {
            Some(*n as usize)
        }
        Some(_) if compact_mode => {
            return jsonrpc_error(id_json, -32602, "max_bytes must be an integer >= 256");
        }
        _ => None,
    };

    let (is_error, payload_text) = match tool_name {
        "nokyma_check" => {
            if compact_mode {
                let max_b = max_bytes_arg.unwrap_or(crate::context::DEFAULT_RETRY_MAX_BYTES);
                handle_compact_check(&args, lang, max_b)
            } else {
                match load_and_check(&args, lang) {
                    Ok((label, _prog)) => (
                        false,
                        Diagnostic::ok_with_lang(&label, crate::i18n::check_ok_message(lang), lang)
                            .to_json(),
                    ),
                    Err(diag_json) => (true, diag_json),
                }
            }
        }
        "nokyma_inspect" => match load_and_check(&args, lang) {
            Ok((label, prog)) => {
                let manifest = inspect_program(&label, &prog);
                let with_docs = matches!(args.get("with_docs"), Some(JsonVal::Bool(true)));
                let mode = match args.get("mode") {
                    Some(JsonVal::Str(m)) => m.as_str(),
                    _ if args.contains_key("symbol") => "symbol",
                    _ => "full",
                };
                match mode {
                    "index" => (false, manifest.to_index_json()),
                    "contracts" => (false, manifest.to_contracts_json()),
                    "symbol" => match args.get("symbol") {
                        Some(JsonVal::Str(sym)) if !sym.trim().is_empty() => {
                            if compact_mode {
                                let max_b = max_bytes_arg
                                    .unwrap_or(crate::context::DEFAULT_SYMBOL_MAX_BYTES);
                                let src_opt = match args.get("source") {
                                    Some(JsonVal::Str(s)) => Some(s.clone()),
                                    _ => args.get("path").and_then(|v| match v {
                                        JsonVal::Str(p) => std::fs::read_to_string(p).ok(),
                                        _ => None,
                                    }),
                                };
                                (
                                    false,
                                    crate::context::render_compact_symbol_context(
                                        &manifest,
                                        &prog,
                                        src_opt.as_deref(),
                                        sym,
                                        lang,
                                        max_b,
                                    ),
                                )
                            } else {
                                (false, manifest.query_symbol_json(sym, with_docs))
                            }
                        }
                        _ => (
                            true,
                            "{\"ok\":false,\"phase\":\"mcp\",\"message\":\"mode='symbol' requires a non-empty 'symbol' argument\"}".into(),
                        ),
                    },
                    _ => {
                        let out = if with_docs {
                            manifest.to_json_with_docs()
                        } else {
                            manifest.to_json()
                        };
                        (false, out)
                    }
                }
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
        "nokyma_test" => handle_nokyma_test(&args),
        "nokyma_fmt" => handle_nokyma_fmt(&args),
        "nokyma_stdlib" => handle_nokyma_stdlib(&args),
        "nokyma_apply_fix" => handle_nokyma_apply_fix(&args, lang),
        "nokyma_repro" => handle_nokyma_repro(&args, lang),
        "nokyma_impact" => handle_nokyma_impact(&args),
        "nokyma_apply_edit" => handle_nokyma_apply_edit(&args),
        "nokyma_ast" => handle_nokyma_ast(&args),
        "nokyma_patch_ops" => handle_nokyma_patch_ops(&args),
        "nokyma_verify" => handle_nokyma_verify(&args),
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

fn localized_diag(
    phase: &str,
    file: &str,
    message: String,
    lang: crate::i18n::Lang,
    source: Option<&str>,
    span: Option<&crate::frontend::ast::Span>,
) -> Diagnostic {
    let (code, cargs) = match crate::i18n::classify_static_error(phase, &message) {
        Some((c, a)) => (Some(c), a),
        None => (None, vec![]),
    };
    Diagnostic::error_localized(phase, file, code, &cargs, message, None, lang, source, span)
}

fn handle_compact_check(
    args: &BTreeMap<String, JsonVal>,
    lang: crate::i18n::Lang,
    max_bytes: usize,
) -> (bool, String) {
    if let Some(JsonVal::Str(path)) = args.get("path") {
        let p = Path::new(path);
        match loader::load_program_from_file(p) {
            Err(err) => {
                let diag = localized_diag(
                    err.phase,
                    &err.file.display().to_string(),
                    err.message,
                    lang,
                    err.source.as_deref(),
                    err.span.as_ref(),
                );
                let edits = crate::repair::file_plan(p, None, lang, None, false)
                    .ok()
                    .map(|(plan, _)| plan.edits().to_vec());
                (
                    true,
                    crate::context::render_compact_retry_context(
                        &diag,
                        err.source.as_deref(),
                        edits.as_deref(),
                        lang,
                        max_bytes,
                    ),
                )
            }
            Ok((prog, entry_src)) => {
                let mut checker = TypeChecker::new();
                match checker.check_program(&prog) {
                    Ok(()) => {
                        let ok_diag = Diagnostic::ok_with_lang(
                            path,
                            crate::i18n::check_ok_message(lang),
                            lang,
                        );
                        (
                            false,
                            crate::context::render_compact_retry_context(
                                &ok_diag,
                                Some(&entry_src),
                                None,
                                lang,
                                max_bytes,
                            ),
                        )
                    }
                    Err(e) => {
                        let diag = localized_diag(
                            "typecheck",
                            path,
                            e.message,
                            lang,
                            Some(&entry_src),
                            Some(&e.span),
                        );
                        let edits = crate::repair::file_plan(p, None, lang, None, false)
                            .ok()
                            .map(|(plan, _)| plan.edits().to_vec());
                        (
                            true,
                            crate::context::render_compact_retry_context(
                                &diag,
                                Some(&entry_src),
                                edits.as_deref(),
                                lang,
                                max_bytes,
                            ),
                        )
                    }
                }
            }
        }
    } else if let Some(JsonVal::Str(source)) = args.get("source") {
        let label = "<inline.nk>";
        match loader::load_program_from_source(source, label) {
            Err(err) => {
                let diag = localized_diag(
                    err.phase,
                    &err.file.display().to_string(),
                    err.message,
                    lang,
                    err.source.as_deref(),
                    err.span.as_ref(),
                );
                let edits = crate::repair::inline(source, None, lang)
                    .ok()
                    .map(|plan| plan.edits().to_vec());
                (
                    true,
                    crate::context::render_compact_retry_context(
                        &diag,
                        Some(source),
                        edits.as_deref(),
                        lang,
                        max_bytes,
                    ),
                )
            }
            Ok(prog) => {
                let mut checker = TypeChecker::new();
                match checker.check_program(&prog) {
                    Ok(()) => {
                        let ok_diag = Diagnostic::ok_with_lang(
                            label,
                            crate::i18n::check_ok_message(lang),
                            lang,
                        );
                        (
                            false,
                            crate::context::render_compact_retry_context(
                                &ok_diag,
                                Some(source),
                                None,
                                lang,
                                max_bytes,
                            ),
                        )
                    }
                    Err(e) => {
                        let diag = localized_diag(
                            "typecheck",
                            label,
                            e.message,
                            lang,
                            Some(source),
                            Some(&e.span),
                        );
                        let edits = crate::repair::inline(source, None, lang)
                            .ok()
                            .map(|plan| plan.edits().to_vec());
                        (
                            true,
                            crate::context::render_compact_retry_context(
                                &diag,
                                Some(source),
                                edits.as_deref(),
                                lang,
                                max_bytes,
                            ),
                        )
                    }
                }
            }
        }
    } else {
        let diag = Diagnostic::error(
            "mcp",
            "<none>",
            "Provide either 'path' or 'source'".into(),
            None,
            None,
        );
        (
            true,
            crate::context::render_compact_retry_context(&diag, None, None, lang, max_bytes),
        )
    }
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
        let prog = loader::load_program_from_source(source, &label).map_err(|err| {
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

fn parse_vm_limits(args: &BTreeMap<String, JsonVal>) -> VmLimits {
    let max_steps = match args.get("max_steps") {
        Some(JsonVal::Num(n)) if *n > 0.0 => *n as u64,
        _ => DEFAULT_MCP_MAX_STEPS,
    };
    let max_alloc = match args.get("max_alloc") {
        Some(JsonVal::Num(n)) if *n > 0.0 => *n as usize,
        _ => DEFAULT_MCP_MAX_ALLOC,
    };
    VmLimits {
        max_steps: Some(max_steps),
        max_collection_items: Some(max_alloc),
        max_memory_bytes: None,
    }
}

fn handle_nokyma_test(args: &BTreeMap<String, JsonVal>) -> (bool, String) {
    let filter = match args.get("filter") {
        Some(JsonVal::Str(s)) if !s.is_empty() => Some(s.as_str()),
        _ => None,
    };
    let limits = parse_vm_limits(args);

    let report_res = if let Some(JsonVal::Str(path)) = args.get("path") {
        run_tests_with_limits(&[PathBuf::from(path)], filter, limits)
    } else if let Some(JsonVal::Str(source)) = args.get("source") {
        run_tests_from_source(source, "<inline.nk>", filter, limits)
    } else {
        return (
            true,
            Diagnostic::error(
                "mcp",
                "<none>",
                "Provide either 'path' or 'source'".into(),
                None,
                None,
            )
            .to_json(),
        );
    };

    match report_res {
        Ok(report) => (report.failed > 0, report.to_json()),
        Err(msg) => (
            true,
            format!(
                "{{\"ok\":false,\"phase\":\"test\",\"message\":{}}}",
                escape_json_str(&msg)
            ),
        ),
    }
}

fn handle_nokyma_fmt(args: &BTreeMap<String, JsonVal>) -> (bool, String) {
    let check_only = matches!(args.get("check"), Some(JsonVal::Bool(true)));
    let (label, source) = if let Some(JsonVal::Str(path)) = args.get("path") {
        match fs::read_to_string(path) {
            Ok(s) => (path.clone(), s),
            Err(e) => {
                return (
                    true,
                    format!(
                        "{{\"ok\":false,\"phase\":\"io\",\"file\":{},\"message\":{}}}",
                        escape_json_str(path),
                        escape_json_str(&format!("Could not read '{}': {}", path, e))
                    ),
                );
            }
        }
    } else if let Some(JsonVal::Str(src)) = args.get("source") {
        ("<inline.nk>".to_string(), src.clone())
    } else {
        return (
            true,
            Diagnostic::error(
                "mcp",
                "<none>",
                "Provide either 'path' or 'source'".into(),
                None,
                None,
            )
            .to_json(),
        );
    };

    match crate::fmt::format_source(&source) {
        Ok(formatted) => {
            let changed = formatted != source;
            if check_only && changed {
                return (
                    true,
                    format!(
                        "{{\"ok\":false,\"file\":{},\"changed\":true,\"formatted\":{}}}",
                        escape_json_str(&label),
                        escape_json_str(&formatted)
                    ),
                );
            }
            (
                false,
                format!(
                    "{{\"ok\":true,\"file\":{},\"changed\":{},\"formatted\":{}}}",
                    escape_json_str(&label),
                    changed,
                    escape_json_str(&formatted)
                ),
            )
        }
        Err(msg) => (
            true,
            format!(
                "{{\"ok\":false,\"phase\":\"fmt\",\"file\":{},\"message\":{}}}",
                escape_json_str(&label),
                escape_json_str(&msg)
            ),
        ),
    }
}

fn handle_nokyma_stdlib(args: &BTreeMap<String, JsonVal>) -> (bool, String) {
    let query = match args.get("query") {
        Some(JsonVal::Str(s)) => s.trim().to_ascii_lowercase(),
        _ => String::new(),
    };
    let module_filter = match args.get("module") {
        Some(JsonVal::Str(s)) => Some(s.trim().to_ascii_lowercase()),
        _ => None,
    };
    let limit = match args.get("limit") {
        Some(JsonVal::Num(n)) if *n >= 1.0 => (*n as usize).min(300),
        _ => 25,
    };

    let mut matched_prims = Vec::new();
    for sig in fixed_signatures() {
        let doc = lookup_primitive_doc(sig.name);
        let summary = doc.map(|d| d.summary).unwrap_or("");
        if !query.is_empty() {
            let in_name = sig.name.to_ascii_lowercase().contains(&query);
            let in_sum = summary.to_ascii_lowercase().contains(&query);
            if !in_name && !in_sum {
                continue;
            }
        }
        if module_filter.is_some() && query.is_empty() {
            // When filtering specifically by a std/*.nk module, keep primitive list empty unless queried.
            continue;
        }
        let param_names = doc.map(|d| d.param_names).unwrap_or(&[]);
        let params: Vec<String> = sig
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let pname = param_names.get(i).copied().unwrap_or("arg");
                format!("{}: {}", pname, super::introspect::format_type_expr(p))
            })
            .collect();
        let signature_str = format!(
            "fn {}({}) -> {}",
            sig.name,
            params.join(", "),
            super::introspect::format_type_expr(&sig.return_type)
        );
        matched_prims.push(format!(
            "{{\"name\":{},\"signature\":{},\"summary\":{}}}",
            escape_json_str(sig.name),
            escape_json_str(&signature_str),
            escape_json_str(summary)
        ));
    }

    let total_prims = matched_prims.len();
    let returned_prims: Vec<String> = matched_prims.into_iter().take(limit).collect();

    let mut std_modules_json = Vec::new();
    for mod_path in loader::EMBEDDED_STD_MODULES {
        if let Some(ref mf) = module_filter
            && !mod_path.to_ascii_lowercase().contains(mf)
        {
            continue;
        }
        if !query.is_empty()
            && module_filter.is_none()
            && !mod_path.to_ascii_lowercase().contains(&query)
        {
            continue;
        }
        std_modules_json.push(escape_json_str(mod_path));
    }

    let payload = format!(
        "{{\"ok\":true,\"total\":{},\"returned\":{},\"primitives\":[{}],\"std_modules\":[{}]}}",
        total_prims,
        returned_prims.len(),
        returned_prims.join(","),
        std_modules_json.join(",")
    );
    (false, payload)
}

fn handle_nokyma_apply_fix(
    args: &BTreeMap<String, JsonVal>,
    lang: crate::i18n::Lang,
) -> (bool, String) {
    use crate::repair;
    let invalid = |msg: &str| {
        (
            true,
            Diagnostic::error("repair", "<request>", msg.into(), None, None).to_json(),
        )
    };
    for name in ["write", "dry_run", "auto_fix"] {
        if args
            .get(name)
            .is_some_and(|v| !matches!(v, JsonVal::Bool(_)))
        {
            return invalid("Expected boolean repair flags");
        }
    }
    let expected = match args.get("expected_sha256") {
        None => None,
        Some(JsonVal::Str(s)) => Some(s.as_str()),
        _ => return invalid("Invalid expected_sha256"),
    };
    let write = matches!(args.get("write"), Some(JsonVal::Bool(true)))
        && !matches!(args.get("dry_run"), Some(JsonVal::Bool(true)));
    let explicit = match (
        args.get("span_start"),
        args.get("span_end"),
        args.get("replacement"),
    ) {
        (None, None, None) => None,
        (Some(JsonVal::Num(a)), Some(JsonVal::Num(b)), Some(JsonVal::Str(s)))
            if *a >= 0.0 && b >= a && a.fract() == 0.0 && b.fract() == 0.0 =>
        {
            Some((*a as usize..*b as usize, s))
        }
        _ => return invalid("Incomplete or invalid byte range"),
    };
    if explicit.is_none() && matches!(args.get("auto_fix"), Some(JsonVal::Bool(false))) {
        return invalid("auto_fix disabled without a suggestion");
    }
    let (label, plan) = match (args.get("path"), args.get("source")) {
        (Some(JsonVal::Str(path)), None) => (
            path.as_str(),
            repair::file_plan_checked(
                Path::new(path),
                expected,
                lang,
                None,
                write,
                explicit.as_ref(),
            )
            .map(|(p, _)| p),
        ),
        (None, Some(JsonVal::Str(source))) if !write => {
            ("<inline.nk>", repair::inline(source, expected, lang))
        }
        _ => return invalid("Supply a path or inline source. Writing requires a path."),
    };
    let plan = match plan {
        Ok(p) => p,
        Err(e) => return (true, e.to_json()),
    };
    // An explicit patch must actually be the compiler's suggested edit.
    // User-authored changes belong to nokyma_apply_edit.
    if !write && !plan.matches_request(explicit.as_ref()) {
        return invalid("Explicit edit does not match the current machine-applicable fix");
    }
    let written = write && !plan.edits.is_empty();
    let check = Diagnostic::ok_with_lang(label, crate::i18n::check_ok_message(lang), lang);
    let json = plan.json(written);
    let first = plan
        .first
        .as_ref()
        .and_then(|d| d.suggested_fix.as_ref())
        .map_or_else(|| "null".to_owned(), repair::edit_json);

    (
        false,
        format!(
            r#"{{"ok":true,"applied":{},"written":{written},"file":{},"plan":{json},"fix":{first},"patched_source":{},"check":{}}}"#,
            !plan.edits.is_empty(),
            escape_json_str(label),
            escape_json_str(&plan.patched),
            check.to_json()
        ),
    )
}

fn check_source_to_diagnostic(label: &str, source: &str, lang: crate::i18n::Lang) -> Diagnostic {
    let prog = match loader::load_program_from_source(source, label) {
        Ok(p) => p,
        Err(err) => {
            let (code, cargs) = match crate::i18n::classify_static_error(err.phase, &err.message) {
                Some((c, a)) => (Some(c), a),
                None => (None, vec![]),
            };
            return Diagnostic::error_localized(
                err.phase,
                &err.file.display().to_string(),
                code,
                &cargs,
                err.message,
                None,
                lang,
                err.source.as_deref().or(Some(source)),
                err.span.as_ref(),
            );
        }
    };
    let mut checker = TypeChecker::new();
    if let Err(e) = checker.check_program(&prog) {
        let (code, cargs) = match crate::i18n::classify_static_error("typecheck", &e.message) {
            Some((c, a)) => (Some(c), a),
            None => (None, vec![]),
        };
        return Diagnostic::error_localized(
            "typecheck",
            label,
            code,
            &cargs,
            e.message,
            None,
            lang,
            Some(source),
            Some(&e.span),
        );
    }
    Diagnostic::ok_with_lang(label, crate::i18n::check_ok_message(lang), lang)
}

fn handle_nokyma_repro(
    args: &BTreeMap<String, JsonVal>,
    lang: crate::i18n::Lang,
) -> (bool, String) {
    let out_dir = match args.get("out_dir") {
        Some(JsonVal::Str(d)) if !d.trim().is_empty() => PathBuf::from(d),
        _ => {
            return (
                true,
                "{\"ok\":false,\"phase\":\"mcp\",\"message\":\"Provide a non-empty 'out_dir'\"}"
                    .into(),
            );
        }
    };
    let mode = match args.get("mode") {
        Some(JsonVal::Str(m)) => m.as_str(),
        _ => "check",
    };
    let filter = match args.get("filter") {
        Some(JsonVal::Str(s)) if !s.is_empty() => Some(s.as_str()),
        _ => None,
    };
    let (label, source) = if let Some(JsonVal::Str(path)) = args.get("path") {
        match fs::read_to_string(path) {
            Ok(s) => (path.clone(), s),
            Err(e) => {
                return (
                    true,
                    format!(
                        "{{\"ok\":false,\"phase\":\"io\",\"file\":{},\"message\":{}}}",
                        escape_json_str(path),
                        escape_json_str(&format!("Could not read '{}': {}", path, e))
                    ),
                );
            }
        }
    } else if let Some(JsonVal::Str(src)) = args.get("source") {
        ("<inline.nk>".to_string(), src.clone())
    } else {
        return (
            true,
            Diagnostic::error(
                "mcp",
                "<none>",
                "Provide either 'path' or 'source'".into(),
                None,
                None,
            )
            .to_json(),
        );
    };

    let diag_json = if mode == "test" {
        let limits = parse_vm_limits(args);
        match run_tests_from_source(&source, &label, filter, limits) {
            Ok(report) => report.to_json(),
            Err(e) => {
                return (
                    true,
                    format!(
                        "{{\"ok\":false,\"phase\":\"test\",\"message\":{}}}",
                        escape_json_str(&e)
                    ),
                );
            }
        }
    } else {
        check_source_to_diagnostic(&label, &source, lang).to_json()
    };

    match crate::repro::write_repro_bundle(&out_dir, mode, &label, &source, &diag_json, filter) {
        Ok(dir) => (
            false,
            format!(
                "{{\"ok\":true,\"bundle_dir\":{},\"files\":[{},{},{},{}]}}",
                escape_json_str(&dir.display().to_string()),
                escape_json_str(&dir.join("repro.nk").display().to_string()),
                escape_json_str(&dir.join("diagnostic.json").display().to_string()),
                escape_json_str(&dir.join("metadata.json").display().to_string()),
                escape_json_str(&dir.join("repro.sh").display().to_string()),
            ),
        ),
        Err(msg) => (
            true,
            format!(
                "{{\"ok\":false,\"phase\":\"repro\",\"message\":{}}}",
                escape_json_str(&msg)
            ),
        ),
    }
}

fn execute_sandboxed(args: &BTreeMap<String, JsonVal>, lang: crate::i18n::Lang) -> (bool, String) {
    let (label, prog) = match load_and_check(args, lang) {
        Ok(pair) => pair,
        Err(diag_json) => return (true, diag_json),
    };

    // P0-1 defense-in-depth: `nokyma_run` only executes pure computation (0 capabilities).
    let manifest = crate::mcp::introspect::inspect_program(&label, &prog);
    if !manifest.pure_computation
        || !manifest.capabilities_required.is_empty()
        || !manifest.capabilities_minted.is_empty()
    {
        return (
            true,
            format!(
                "{{\"ok\":false,\"phase\":\"security\",\"code\":\"NK1207\",\"message\":{}}}",
                escape_json_str(&format!(
                    "'nokyma_run' only executes pure computation (0 capabilities); denied required={:?}, minted={:?}",
                    manifest.capabilities_required, manifest.capabilities_minted
                ))
            ),
        );
    }

    let limits = parse_vm_limits(args);

    let mut lowerer = lower::LoweringContext::new();
    let mut ir = lowerer.lower_program(&prog);
    perceus::PerceusPass::transform_module(&mut ir);

    let main_fn = match ir.functions.iter().find(|f| f.name == "main") {
        Some(f) => f,
        None => {
            return (
                true,
                "{\"ok\":false,\"phase\":\"link\",\"code\":\"NK2403\",\"message\":\"Entry point 'fn main()' was not found. Use 'nokyma_test' to run test blocks.\"}".into(),
            );
        }
    };
    if !main_fn.params.is_empty() {
        return (
            true,
            format!(
                "{{\"ok\":false,\"phase\":\"link\",\"code\":\"NK2403\",\"message\":{}}}",
                escape_json_str(&format!(
                    "Entry point 'main' declares {} parameter(s); 'nokyma_run' requires a 0-argument 'fn main()'. Use 'nokyma_test' to test parameterized functions.",
                    main_fn.params.len()
                ))
            ),
        );
    }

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

    let mut vm = BytecodeVm::new(compiled).with_limits(limits);

    begin_stdout_capture();
    let exec_res = vm.execute_function("main", vec![]);
    let stdout_lines = finish_stdout_capture();
    let stdout_json: Vec<String> = stdout_lines.iter().map(|s| escape_json_str(s)).collect();

    match exec_res {
        Ok(val) => {
            let st = vm.memory_stats();
            let ok_payload = format!(
                "{{\"ok\":true,\"result\":{},\"stdout\":[{}],\"stats\":{{\"drops\":{},\"dups\":{},\"in_place_reuses\":{},\"moves\":{},\"spawns\":{},\"steps\":{}}}}}",
                escape_json_str(&format_value(&val)),
                stdout_json.join(","),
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
                    "{{\"ok\":false,\"phase\":\"runtime\",\"code\":{},\"category\":{},\"lang\":\"{}\",\"message\":{},\"message_en\":{},\"help\":{},\"stdout\":[{}]}}",
                    escape_json_str(&loc.code),
                    escape_json_str(loc.category),
                    lang.tag(),
                    escape_json_str(&loc.message),
                    escape_json_str(&loc.message_en),
                    help_json,
                    stdout_json.join(",")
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
        "{\"description\":\"Statically validates Nokyma (.nk) modules, interfaces, refined types, Perceus linearity, and Share-Nothing concurrency with localized NKxxxx diagnostics. Inline source resolves std/* imports. Set compact=true for a byte-bounded single-language retry context with validated repair plan.\",",
        "\"inputSchema\":{\"properties\":{\"compact\":{\"type\":\"boolean\"},\"lang\":{\"type\":\"string\"},\"max_bytes\":{\"type\":\"integer\",\"minimum\":256},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_check\"},",
        "{\"description\":\"Extracts the AI-First Manifest (interfaces, requires/ensures contracts, refined types, and required capabilities) without bodies or comments. Supports incremental mode (full|index|contracts|symbol) and compact=true with max_bytes to minimize Context Overhead.\",",
        "\"inputSchema\":{\"properties\":{\"compact\":{\"type\":\"boolean\"},\"lang\":{\"type\":\"string\"},\"max_bytes\":{\"type\":\"integer\",\"minimum\":256},\"mode\":{\"enum\":[\"full\",\"index\",\"contracts\",\"symbol\"],\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"},\"symbol\":{\"type\":\"string\"},\"with_docs\":{\"type\":\"boolean\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_inspect\"},",
        "{\"description\":\"Compiles and runs a 0-argument fn main() on BytecodeVm with mandatory safety quotas (max_steps, max_alloc), capturing stdout and returning the result and Perceus metrics.\",",
        "\"inputSchema\":{\"properties\":{\"lang\":{\"type\":\"string\"},\"max_alloc\":{\"type\":\"integer\"},\"max_steps\":{\"type\":\"integer\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_run\"},",
        "{\"description\":\"Executes native Nokyma test blocks from a file/directory path or inline source (resolving std/* imports) with optional substring filter and safety quotas.\",",
        "\"inputSchema\":{\"properties\":{\"filter\":{\"type\":\"string\"},\"lang\":{\"type\":\"string\"},\"max_alloc\":{\"type\":\"integer\"},\"max_steps\":{\"type\":\"integer\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_test\"},",
        "{\"description\":\"Formats Nokyma (.nk) source code canonically from path or inline source, optionally checking compliance without failing on clean input.\",",
        "\"inputSchema\":{\"properties\":{\"check\":{\"type\":\"boolean\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_fmt\"},",
        "{\"description\":\"Searches Nokyma stdlib primitive signatures, summaries, and embedded std/*.nk module names without loading the entire docs catalog into context.\",",
        "\"inputSchema\":{\"properties\":{\"limit\":{\"type\":\"integer\"},\"module\":{\"type\":\"string\"},\"query\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_stdlib\"},",
        "{\"description\":\"Preview verified compiler fixes. Set write=true and expected_sha256 to commit. Explicit spans must match a single current suggestion. dry_run overrides write.\",",
        "\"inputSchema\":{\"properties\":{\"auto_fix\":{\"type\":\"boolean\"},\"dry_run\":{\"type\":\"boolean\"},\"expected_sha256\":{\"type\":\"string\"},\"lang\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"replacement\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"},\"span_end\":{\"type\":\"integer\"},\"span_start\":{\"type\":\"integer\"},\"write\":{\"type\":\"boolean\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_apply_fix\"},",
        "{\"description\":\"Generates a deterministic minimal reproduction bundle (repro.nk, diagnostic.json, metadata.json, repro.sh) for a check or test failure.\",",
        "\"inputSchema\":{\"properties\":{\"filter\":{\"type\":\"string\"},\"lang\":{\"type\":\"string\"},\"mode\":{\"enum\":[\"check\",\"test\"],\"type\":\"string\"},\"out_dir\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"required\":[\"out_dir\"],\"type\":\"object\"},",
        "\"name\":\"nokyma_repro\"},",
        "{\"description\":\"Computes deterministic symbol impact analysis (direct/transitive callers, dependent types, affected tests, capabilities, and blast radius) across multi-file imports.\",",
        "\"inputSchema\":{\"properties\":{\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"},\"symbol\":{\"type\":\"string\"}},\"required\":[\"symbol\"],\"type\":\"object\"},",
        "\"name\":\"nokyma_impact\"},",
        "{\"description\":\"Atomically applies a surgical edit (old_text/new_text or start_line/end_line), runs check + contract diff + tests in 1 turn, and rolls back automatically on failure or breaking contract changes.\",",
        "\"inputSchema\":{\"properties\":{\"allow_breaking\":{\"type\":\"boolean\"},\"end_line\":{\"type\":\"integer\"},\"new_text\":{\"type\":\"string\"},\"old_text\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"rollback_on_error\":{\"type\":\"boolean\"},\"start_line\":{\"type\":\"integer\"}},\"required\":[\"path\",\"new_text\"],\"type\":\"object\"},",
        "\"name\":\"nokyma_apply_edit\"},",
        "{\"description\":\"Emits a deterministic, span-annotated canonical AST JSON (schema nokyma.ast.v1, or nokyma.ast.v3 with full expression trees, resolved static types, bodies/calls/contracts when full=true) with ast_hash.\",",
        "\"inputSchema\":{\"properties\":{\"full\":{\"type\":\"boolean\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_ast\"},",
        "{\"description\":\"Applies typed structural AST patch operations (rename_fn, rename_symbol, add_import, update_body, add_param, add_contract, add_field, replace_fn, add_decl, remove_decl, insert_stmt, replace_expr, wrap_try), formats canonically, and typechecks atomically with fail-closed rollback.\",",
        "\"inputSchema\":{\"properties\":{\"ops\":{\"type\":\"array\"},\"ops_json\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"rollback_on_error\":{\"type\":\"boolean\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_patch_ops\"},",
        "{\"description\":\"Single-turn project verification running canonical fmt check, static type/linearity/contract check, native tests, and optional contract diff in one atomic call.\",",
        "\"inputSchema\":{\"properties\":{\"check_fmt\":{\"type\":\"boolean\"},\"contract_baseline\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"}},\"required\":[\"path\"],\"type\":\"object\"},",
        "\"name\":\"nokyma_verify\"},",
        "{\"description\":\"Disassembles a Nokyma program showing stack opcodes and deterministic Perceus instructions (PERCEUS_DUP, PERCEUS_DROP, MOVE_VAR).\",",
        "\"inputSchema\":{\"properties\":{\"lang\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"source\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_disasm\"},",
        "{\"description\":\"Explains any NKxxxx diagnostic code with localized help and compiler-verified bad/good examples in 8 languages (en, es, fr, de, pt, it, ja, zh).\",",
        "\"inputSchema\":{\"properties\":{\"code\":{\"type\":\"string\"},\"lang\":{\"type\":\"string\"}},\"type\":\"object\"},",
        "\"name\":\"nokyma_explain\"}",
        "]}"
    )
}

fn get_str<'a>(args: &'a BTreeMap<String, JsonVal>, key: &str) -> Option<&'a str> {
    match args.get(key) {
        Some(JsonVal::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn handle_nokyma_impact(args: &BTreeMap<String, JsonVal>) -> (bool, String) {
    let Some(symbol) = get_str(args, "symbol") else {
        return (
            true,
            r#"{"ok":false,"error":"nokyma_impact requires 'symbol'"}"#.to_string(),
        );
    };
    let loaded = if let Some(path) = get_str(args, "path") {
        let p = Path::new(path);
        crate::frontend::loader::load_program_raw_no_policy(p)
            .map(|(prog, _)| {
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("module.nk")
                    .to_string();
                (prog, name)
            })
            .map_err(|e| e.message)
    } else if let Some(src) = get_str(args, "source") {
        crate::frontend::loader::load_program_from_source("<inline>", src)
            .map(|prog| (prog, "<inline>".to_string()))
            .map_err(|e| e.message)
    } else {
        Err("nokyma_impact requires 'path' or 'source'".to_string())
    };
    match loaded {
        Ok((prog, mod_name)) => {
            let report = crate::mcp::impact::analyze_symbol_impact(&prog, &mod_name, symbol);
            (false, report.to_json())
        }
        Err(e) => (
            true,
            format!("{{\"ok\":false,\"error\":{}}}", escape_json_str(&e)),
        ),
    }
}

fn handle_nokyma_apply_edit(args: &BTreeMap<String, JsonVal>) -> (bool, String) {
    let Some(path) = get_str(args, "path") else {
        return (
            true,
            r#"{"ok":false,"error":"nokyma_apply_edit requires 'path'"}"#.to_string(),
        );
    };
    let Some(new_text) = get_str(args, "new_text") else {
        return (
            true,
            r#"{"ok":false,"error":"nokyma_apply_edit requires 'new_text'"}"#.to_string(),
        );
    };
    let get_usize = |k: &str| match args.get(k) {
        Some(JsonVal::Num(n)) if *n >= 0.0 => Some(*n as usize),
        _ => None,
    };
    let get_bool_val = |k: &str| match args.get(k) {
        Some(JsonVal::Bool(b)) => Some(*b),
        _ => None,
    };
    let spec = crate::mcp::impact::AtomicEditSpec {
        old_text: get_str(args, "old_text").map(|s| s.to_string()),
        new_text: new_text.to_string(),
        start_line: get_usize("start_line"),
        end_line: get_usize("end_line"),
        allow_breaking: get_bool_val("allow_breaking").unwrap_or(false),
        rollback_on_error: get_bool_val("rollback_on_error").unwrap_or(true),
    };
    let report = crate::mcp::impact::apply_atomic_edit(Path::new(path), &spec);
    (!report.ok, report.to_json())
}

fn handle_nokyma_ast(args: &BTreeMap<String, JsonVal>) -> (bool, String) {
    let full = matches!(args.get("full"), Some(JsonVal::Bool(true)));
    let res = if let Some(path) = get_str(args, "path") {
        crate::mcp::ast_patch::emit_canonical_ast_json_file_with_options(Path::new(path), full)
    } else if let Some(src) = get_str(args, "source") {
        crate::mcp::ast_patch::emit_canonical_ast_json_with_options(src, full)
    } else {
        Err("nokyma_ast requires 'path' or 'source'".to_string())
    };
    match res {
        Ok(json) => (false, json),
        Err(e) => (
            true,
            format!("{{\"ok\":false,\"error\":{}}}", escape_json_str(&e)),
        ),
    }
}

fn handle_nokyma_verify(args: &BTreeMap<String, JsonVal>) -> (bool, String) {
    let Some(path) = get_str(args, "path") else {
        return (
            true,
            r#"{"ok":false,"error":"nokyma_verify requires 'path'"}"#.to_string(),
        );
    };
    let check_fmt = match args.get("check_fmt") {
        Some(JsonVal::Bool(b)) => *b,
        _ => true,
    };
    let baseline = get_str(args, "contract_baseline").map(Path::new);
    let report = crate::mcp::ast_patch::verify_file(Path::new(path), baseline, check_fmt);
    (!report.ok, report.to_json())
}

fn handle_nokyma_patch_ops(args: &BTreeMap<String, JsonVal>) -> (bool, String) {
    let ops_json = if let Some(s) = get_str(args, "ops_json") {
        s.to_string()
    } else if let Some(val) = args.get("ops") {
        val.to_canonical_string()
    } else {
        return (
            true,
            r#"{"ok":false,"error":"nokyma_patch_ops requires 'ops' (array) or 'ops_json' (string)"}"#
                .to_string(),
        );
    };
    let res = if let Some(path) = get_str(args, "path") {
        crate::mcp::ast_patch::apply_structural_ops_file(Path::new(path), &ops_json)
    } else if let Some(src) = get_str(args, "source") {
        crate::mcp::ast_patch::apply_structural_ops_source(src, &ops_json)
    } else {
        Err("nokyma_patch_ops requires 'path' or 'source'".to_string())
    };
    match res {
        Ok(report) => (!report.ok, report.to_json()),
        Err(e) => (
            true,
            format!("{{\"ok\":false,\"error\":{}}}", escape_json_str(&e)),
        ),
    }
}
