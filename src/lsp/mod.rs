//! Native zero-dependency Language Server Protocol (LSP 3.17) implementation (`nokymac lsp`).
//!
//! Communicates over `stdin`/`stdout` using standard `Content-Length` JSON-RPC 2.0 framing
//! and provides:
//! - Live localized diagnostics (`NK0001`–`NK2900`) on `didOpen`/`didChange`/`didSave`
//! - Rich Markdown `textDocument/hover` for user declarations (contracts, capabilities, `///` docs) and all stdlib primitives
//! - `textDocument/definition` for local functions, structs, types, interfaces, and tasks
//! - `textDocument/formatting` powered by [`crate::fmt::format_source`]
//! - `textDocument/codeAction` with `NKxxxx` remediation hints

mod index;
mod protocol;
use crate::diagnostics::Diagnostic;
use crate::docgen::stdlib_doc::collect_stdlib_categories;
use crate::fmt::format_source;
use crate::frontend::ast::TopLevelDecl;
use crate::frontend::{lexer, parser};
use crate::i18n::{Lang, help as explain_help};
use crate::mcp::introspect::inspect_program;
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::{JsonVal, escape_json_str, parse_json_str};
use protocol::{Session, number, offset, range};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};

/// Runs the LSP server over standard input and output.
pub fn serve_stdio(lang: Lang) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve_io(BufReader::new(stdin.lock()), stdout.lock(), lang)
}

/// Runs the LSP server over any `BufRead` / `Write` pair (used by both CLI and tests).
pub fn serve_io<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: W,
    lang: Lang,
) -> Result<(), String> {
    let mut docs: HashMap<String, String> = HashMap::new();
    let mut session = Session::default();
    let mut shutdown_requested = false;

    while let Some(body) = read_lsp_message(&mut reader)? {
        let parsed = match parse_json_str(&body) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let obj = match parsed {
            JsonVal::Obj(m) => m,
            _ => continue,
        };
        let method = obj
            .get("method")
            .and_then(|v| match v {
                JsonVal::Str(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("");
        let id_raw = obj.get("id").map(json_val_to_raw);
        let params = obj.get("params");

        let td = get_obj(params).and_then(|p| get_obj(p.get("textDocument")));
        let incoming = td.and_then(|m| number(m.get("version")));
        let known = extract_doc_uri(params).and_then(|u| session.versions.get(&u).copied());
        if method == "textDocument/didChange" && known.is_some() && incoming <= known {
            continue;
        }
        if let Some(ref id) = id_raw
            && incoming.is_some()
            && known != incoming
        {
            write_lsp_message(
                &mut writer,
                &format!(
                    r#"{{"jsonrpc":"2.0","id":{},"error":{{"code":-32801,"message":"Content modified"}}}}"#,
                    id
                ),
            )?;
            continue;
        }
        match method {
            "initialize" => {
                session.versioned = ["capabilities", "workspace", "workspaceEdit"]
                    .iter()
                    .fold(get_obj(params), |m, k| get_obj(m?.get(*k)))
                    .is_some_and(|m| matches!(m.get("documentChanges"), Some(JsonVal::Bool(true))));
                let result = format!(
                    r#"{{"capabilities":{{"textDocumentSync":1,"hoverProvider":true,"definitionProvider":true,"documentFormattingProvider":true,"codeActionProvider":true,"completionProvider":{{"triggerCharacters":[".",":"]}},"referencesProvider":true,"renameProvider":true,"documentSymbolProvider":true,"workspaceSymbolProvider":true}},"serverInfo":{{"name":"nokymac-lsp","version":{}}}}}"#,
                    escape_json_str(env!("CARGO_PKG_VERSION"))
                );
                if let Some(id) = id_raw {
                    write_lsp_response(&mut writer, &id, &result)?;
                }
            }
            "initialized" => {}
            "shutdown" => {
                shutdown_requested = true;
                if let Some(id) = id_raw {
                    write_lsp_response(&mut writer, &id, "null")?;
                }
            }
            "exit" => break,
            "textDocument/didOpen" => {
                if let Some((uri, text)) = extract_did_open(params) {
                    if let Some(v) = incoming {
                        session.versions.insert(uri.clone(), v);
                    }
                    docs.insert(uri.clone(), text.clone());
                    publish_diagnostics(&mut writer, &uri, &text, &docs, lang)?;
                }
            }
            "textDocument/didChange" => {
                if let Some((uri, text)) = extract_did_change(params) {
                    if let Some(v) = incoming {
                        session.versions.insert(uri.clone(), v);
                    }
                    docs.insert(uri.clone(), text.clone());
                    publish_diagnostics(&mut writer, &uri, &text, &docs, lang)?;
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = extract_doc_uri(params)
                    && let Some(text) = docs.get(&uri).cloned()
                {
                    publish_diagnostics(&mut writer, &uri, &text, &docs, lang)?;
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = extract_doc_uri(params) {
                    docs.remove(&uri);
                    session.versions.remove(&uri);
                    let notif = format!(
                        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":{},"diagnostics":[]}}}}"#,
                        escape_json_str(&uri)
                    );
                    write_lsp_message(&mut writer, &notif)?;
                }
            }
            "textDocument/hover" => {
                if let Some(id) = id_raw {
                    let hover_json = handle_hover(params, &docs).unwrap_or_else(|| "null".into());
                    write_lsp_response(&mut writer, &id, &hover_json)?;
                }
            }
            "textDocument/definition" => {
                if let Some(id) = id_raw {
                    let def_json =
                        handle_definition(params, &docs).unwrap_or_else(|| "null".into());
                    write_lsp_response(&mut writer, &id, &def_json)?;
                }
            }
            "textDocument/formatting" => {
                if let Some(id) = id_raw {
                    let edits_json = handle_formatting(params, &docs);
                    write_lsp_response(&mut writer, &id, &edits_json)?;
                }
            }
            "textDocument/completion"
            | "textDocument/references"
            | "textDocument/rename"
            | "textDocument/documentSymbol"
            | "workspace/symbol" => {
                if let Some(id) = id_raw {
                    let result =
                        index::request(method, params, &docs, &session).unwrap_or_else(|| {
                            if method == "textDocument/rename" {
                                "null".into()
                            } else {
                                "[]".into()
                            }
                        });
                    write_lsp_response(&mut writer, &id, &result)?;
                }
            }
            "textDocument/codeAction" => {
                if let Some(id) = id_raw {
                    let actions_json = handle_code_actions(params, &docs, lang, &session);
                    write_lsp_response(&mut writer, &id, &actions_json)?;
                }
            }
            _ => {
                if let Some(id) = id_raw {
                    write_lsp_message(
                        &mut writer,
                        &format!(
                            r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32601,"message":"Method not found"}}}}"#
                        ),
                    )?;
                }
            }
        }

        if shutdown_requested && method == "exit" {
            break;
        }
    }

    Ok(())
}

fn read_lsp_message<R: BufRead>(reader: &mut R) -> Result<Option<String>, String> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("LSP read header error: {}", e))?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            content_length = rest.trim().parse::<usize>().ok();
        }
    }
    let len = match content_length {
        Some(l) => l,
        None => return Ok(None),
    };
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("LSP read body error: {}", e))?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|e| format!("LSP UTF-8 error: {}", e))
}

fn write_lsp_message<W: Write>(writer: &mut W, payload: &str) -> Result<(), String> {
    let header = format!("Content-Length: {}\r\n\r\n", payload.len());
    writer
        .write_all(header.as_bytes())
        .and_then(|_| writer.write_all(payload.as_bytes()))
        .and_then(|_| writer.flush())
        .map_err(|e| format!("LSP write error: {}", e))
}

fn write_lsp_response<W: Write>(
    writer: &mut W,
    id_raw: &str,
    result_raw: &str,
) -> Result<(), String> {
    let payload = format!(
        r#"{{"jsonrpc":"2.0","id":{},"result":{}}}"#,
        id_raw, result_raw
    );
    write_lsp_message(writer, &payload)
}

fn json_val_to_raw(v: &JsonVal) -> String {
    match v {
        JsonVal::Num(n) => {
            if n.fract() == 0.0 && *n >= i64::MIN as f64 && *n <= i64::MAX as f64 {
                (*n as i64).to_string()
            } else {
                n.to_string()
            }
        }
        JsonVal::Str(s) => escape_json_str(s),
        JsonVal::Bool(b) => b.to_string(),
        JsonVal::Null => "null".into(),
        _ => "null".into(),
    }
}

fn get_obj(v: Option<&JsonVal>) -> Option<&std::collections::BTreeMap<String, JsonVal>> {
    match v {
        Some(JsonVal::Obj(m)) => Some(m),
        _ => None,
    }
}

fn get_str<'a>(m: &'a std::collections::BTreeMap<String, JsonVal>, k: &str) -> Option<&'a str> {
    match m.get(k) {
        Some(JsonVal::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn extract_doc_uri(params: Option<&JsonVal>) -> Option<String> {
    let td = get_obj(get_obj(params)?.get("textDocument"))?;
    get_str(td, "uri").map(|s| s.to_string())
}

fn extract_did_open(params: Option<&JsonVal>) -> Option<(String, String)> {
    let td = get_obj(get_obj(params)?.get("textDocument"))?;
    let uri = get_str(td, "uri")?.to_string();
    let text = get_str(td, "text")?.to_string();
    Some((uri, text))
}

fn extract_did_change(params: Option<&JsonVal>) -> Option<(String, String)> {
    let p = get_obj(params)?;
    let td = get_obj(p.get("textDocument"))?;
    let uri = get_str(td, "uri")?.to_string();
    let changes = match p.get("contentChanges") {
        Some(JsonVal::Arr(arr)) => arr,
        _ => return None,
    };
    if changes
        .iter()
        .any(|c| get_obj(Some(c)).is_none_or(|m| m.contains_key("range")))
    {
        return None;
    }
    let last = changes.last()?;
    let text = get_str(get_obj(Some(last))?, "text")?.to_string();
    Some((uri, text))
}

fn extract_uri_and_pos(params: Option<&JsonVal>) -> Option<(String, usize, usize)> {
    let p = get_obj(params)?;
    let td = get_obj(p.get("textDocument"))?;
    let uri = get_str(td, "uri")?.to_string();
    let pos = get_obj(p.get("position"))?;
    let line = match pos.get("line") {
        Some(JsonVal::Num(n)) => *n as usize,
        _ => return None,
    };
    let ch = match pos.get("character") {
        Some(JsonVal::Num(n)) => *n as usize,
        _ => return None,
    };
    Some((uri, line, ch))
}

fn uri_to_path(uri: &str) -> Option<std::path::PathBuf> {
    uri.strip_prefix("file://").map(std::path::PathBuf::from)
}

fn path_to_uri(path: &std::path::Path) -> String {
    format!("file://{}", path.display())
}

fn find_lsp_std_roots() -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        let p = cwd.join("std");
        if p.is_dir() {
            roots.push(p);
        }
    }
    let manifest_std = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("std");
    if manifest_std.is_dir() && !roots.contains(&manifest_std) {
        roots.push(manifest_std);
    }
    roots
}

fn resolve_import_source(
    base_uri: &str,
    rel_path: &str,
    docs: &HashMap<String, String>,
) -> Option<(String, String)> {
    if rel_path.is_empty() || rel_path.contains('\0') || rel_path.starts_with('/') {
        return None;
    }
    let normalized = if rel_path.ends_with(".nk") {
        rel_path.to_string()
    } else {
        format!("{}.nk", rel_path)
    };
    if let Some(std_sub) = normalized.strip_prefix("std/") {
        if std_sub.contains("..") {
            return None;
        }
        for root in find_lsp_std_roots() {
            let candidate = root.join(std_sub);
            let cand_uri = path_to_uri(&candidate);
            if let Some(buf) = docs.get(&cand_uri) {
                return Some((cand_uri, buf.clone()));
            }
            if let Ok(text) = std::fs::read_to_string(&candidate) {
                return Some((cand_uri, text));
            }
        }
        return None;
    }

    let base_path = uri_to_path(base_uri)?;
    let base_dir = base_path.parent()?;
    let candidate = base_dir.join(rel_path);
    let cand_uri = path_to_uri(&candidate);
    if let Some(buf) = docs.get(&cand_uri) {
        return Some((cand_uri, buf.clone()));
    }
    if let Ok(canon) = std::fs::canonicalize(&candidate) {
        let canon_uri = path_to_uri(&canon);
        if let Some(buf) = docs.get(&canon_uri) {
            return Some((canon_uri, buf.clone()));
        }
        if let Ok(text) = std::fs::read_to_string(&canon) {
            return Some((canon_uri, text));
        }
    }
    None
}

struct LoadedLspFile {
    uri: String,
    source: String,
    program: crate::frontend::ast::Program,
}

#[allow(clippy::result_large_err)]
fn load_lsp_program(
    checking: bool,
    uri: &str,
    source: &str,
    docs: &HashMap<String, String>,
    lang: Lang,
) -> Result<(crate::frontend::ast::Program, Vec<LoadedLspFile>), Diagnostic> {
    let mut merged = Vec::new();
    let mut files = Vec::new();
    let mut visited = std::collections::HashSet::new();

    #[allow(clippy::too_many_arguments, clippy::result_large_err)]
    fn walk(
        import_base: usize,
        cur_uri: &str,
        cur_src: &str,
        is_root: bool,
        alias_opt: Option<&str>,
        docs: &HashMap<String, String>,
        lang: Lang,
        visited: &mut std::collections::HashSet<String>,
        merged: &mut Vec<crate::frontend::ast::Spanned<TopLevelDecl>>,
        files: &mut Vec<LoadedLspFile>,
    ) -> Result<(), Diagnostic> {
        let visit_key = format!("{}::{}", cur_uri, alias_opt.unwrap_or(""));
        if !visited.insert(visit_key) {
            return Ok(());
        }
        let mut tokens = lexer::tokenize(cur_src).map_err(|(msg, span)| {
            let (code, args) = crate::i18n::classify_static_error("lex", &msg)
                .map(|(c, a)| (Some(c), a))
                .unwrap_or((None, Vec::new()));
            Diagnostic::error_localized(
                "lex",
                cur_uri,
                code,
                &args,
                msg,
                None,
                lang,
                Some(cur_src),
                Some(&span),
            )
        })?;
        // During checking, keep dependency spans outside the active buffer.
        // A type error in a dependency must never generate a patch here.
        let base = if is_root { 0 } else { import_base };
        for token in &mut tokens {
            token.span.start += base;
            token.span.end += base;
        }
        let prog = parser::Parser::new(tokens).parse_program().map_err(|e| {
            let (code, args) = crate::i18n::classify_static_error("parse", &e.message)
                .map(|(c, a)| (Some(c), a))
                .unwrap_or((None, Vec::new()));
            Diagnostic::error_localized(
                "parse",
                cur_uri,
                code,
                &args,
                e.message,
                None,
                lang,
                Some(cur_src),
                Some(&(e.span.start.saturating_sub(base)..e.span.end.saturating_sub(base))),
            )
        })?;

        files.push(LoadedLspFile {
            uri: cur_uri.to_string(),
            source: cur_src.to_string(),
            program: prog.clone(),
        });

        for mut decl in prog.declarations {
            match &mut decl.node {
                TopLevelDecl::Import(raw) => {
                    let (rel_path, sub_alias) = match raw.split_once(" as ") {
                        Some((p, a)) => (p.trim(), Some(a.trim())),
                        None => (raw.as_str(), None),
                    };
                    if let Some((imp_uri, imp_src)) = resolve_import_source(cur_uri, rel_path, docs)
                    {
                        walk(
                            import_base,
                            &imp_uri,
                            &imp_src,
                            false,
                            sub_alias,
                            docs,
                            lang,
                            visited,
                            merged,
                            files,
                        )?;
                    } else if import_base != 0 {
                        return Err(Diagnostic::error(
                            "module",
                            cur_uri,
                            format!("Unresolved import: {rel_path}"),
                            Some(cur_src),
                            Some(&decl.span),
                        ));
                    }
                }
                TopLevelDecl::Test(_) if !is_root => {}
                _ => {
                    if let Some(alias) = alias_opt {
                        match &mut decl.node {
                            TopLevelDecl::Fn(f) => {
                                f.name = crate::semantic::typecheck::interfaces::mangle_method_name(
                                    alias, &f.name,
                                );
                            }
                            TopLevelDecl::Task(t) => {
                                t.name = crate::semantic::typecheck::interfaces::mangle_method_name(
                                    alias, &t.name,
                                );
                            }
                            _ => {}
                        }
                    }
                    merged.push(decl);
                }
            }
        }
        Ok(())
    }

    walk(
        if checking { source.len() + 1 } else { 0 },
        uri,
        source,
        true,
        None,
        docs,
        lang,
        &mut visited,
        &mut merged,
        &mut files,
    )?;
    Ok((
        crate::frontend::ast::Program {
            declarations: merged,
        },
        files,
    ))
}

fn check_document_diagnostics(
    uri: &str,
    source: &str,
    docs: &HashMap<String, String>,
    lang: Lang,
) -> Vec<Diagnostic> {
    let (program, _) = match load_lsp_program(true, uri, source, docs, lang) {
        Ok(res) => res,
        Err(diag) if diag.file == uri => return vec![diag],
        Err(_) => return vec![],
    };
    let mut checker = TypeChecker::new();
    if let Err(e) = checker.check_program(&program) {
        if e.span.end > source.len() {
            return vec![];
        }
        let (code, args) = crate::i18n::classify_static_error("typecheck", &e.message)
            .map(|(c, a)| (Some(c), a))
            .unwrap_or((None, Vec::new()));
        return vec![Diagnostic::error_localized(
            "typecheck",
            uri,
            code,
            &args,
            e.message,
            None,
            lang,
            Some(source),
            Some(&e.span),
        )];
    }
    Vec::new()
}

fn publish_diagnostics<W: Write>(
    writer: &mut W,
    uri: &str,
    source: &str,
    docs: &HashMap<String, String>,
    lang: Lang,
) -> Result<(), String> {
    let diags = check_document_diagnostics(uri, source, docs, lang);
    let mut items = Vec::with_capacity(diags.len());
    for d in &diags {
        let line0 = d.line.unwrap_or(1).saturating_sub(1);
        let col0 = d
            .snippet
            .as_deref()
            .unwrap_or("")
            .chars()
            .take(d.column.unwrap_or(1).saturating_sub(1))
            .map(char::len_utf16)
            .sum::<usize>();
        let full_msg = match &d.help {
            Some(h) if !h.is_empty() => format!("{}\nHelp: {}", d.message, h),
            _ => d.message.clone(),
        };
        let code_str = d.code.as_deref().unwrap_or("NK0000");
        items.push(format!(
            r#"{{"range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}},"severity":1,"code":{},"source":"nokymac","message":{}}}"#,
            line0,
            col0,
            line0,
            col0 + 1,
            escape_json_str(code_str),
            escape_json_str(&full_msg)
        ));
    }
    let notif = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":{},"diagnostics":[{}]}}}}"#,
        escape_json_str(uri),
        items.join(",")
    );
    write_lsp_message(writer, &notif)
}

fn word_at(source: &str, line0: usize, col0: usize) -> Option<String> {
    let line = source.lines().nth(line0)?;
    let bytes = line.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let idx = line
        .char_indices()
        .find(|(i, _)| line[..*i].encode_utf16().count() == col0)?
        .0;
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    if !is_ident(bytes[idx]) {
        return None;
    }
    let mut start = idx;
    while start > 0 && is_ident(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < bytes.len() && is_ident(bytes[end]) {
        end += 1;
    }
    Some(line[start..end].to_string())
}

fn handle_hover(params: Option<&JsonVal>, docs: &HashMap<String, String>) -> Option<String> {
    let (uri, line0, col0) = extract_uri_and_pos(params)?;
    let source = docs.get(&uri)?;
    let word = word_at(source, line0, col0)?;

    // 1. Check user declarations in current document and all imported files
    if let Ok((_, files)) = load_lsp_program(false, &uri, source, docs, Lang::En) {
        for fobj in &files {
            let manifest = inspect_program(&fobj.uri, &fobj.program);
            for f in &manifest.functions {
                if f.name == word {
                    let mut md = format!(
                        "```nokyma\nfn {}({}) -> {}\n```",
                        f.name,
                        f.params.join(", "),
                        f.return_type
                    );
                    if !f.docs.is_empty() {
                        md.push_str("\n\n");
                        md.push_str(&f.docs.join("\n"));
                    }
                    if !f.requires.is_empty() {
                        md.push_str(&format!("\n\n**Requires:** `{}`", f.requires.join("`, `")));
                    }
                    if !f.ensures.is_empty() {
                        md.push_str(&format!("\n\n**Ensures:** `{}`", f.ensures.join("`, `")));
                    }
                    if !f.capabilities.is_empty() {
                        md.push_str(&format!(
                            "\n\n**Capabilities:** `{}`",
                            f.capabilities.join("`, `")
                        ));
                    }
                    return Some(format!(
                        r#"{{"contents":{{"kind":"markdown","value":{}}}}}"#,
                        escape_json_str(&md)
                    ));
                }
            }
            for decl in &fobj.program.declarations {
                if let TopLevelDecl::Struct(s) = &decl.node
                    && s.name == word
                {
                    let fields: Vec<String> = s.fields.iter().map(|f| f.name.clone()).collect();
                    let md = format!(
                        "```nokyma\nstruct {} {{ {} }}\n```",
                        s.name,
                        fields.join(", ")
                    );
                    return Some(format!(
                        r#"{{"contents":{{"kind":"markdown","value":{}}}}}"#,
                        escape_json_str(&md)
                    ));
                }
            }
        }
    }

    // 2. Check stdlib catalog
    for cat in collect_stdlib_categories() {
        for f in cat.functions {
            if f.name == word {
                let mut md = format!("```nokyma\n{}\n```\n\n{}", f.signature, f.summary);
                if !f.linear_note.is_empty() {
                    md.push_str(&format!("\n\n*Perceus / Capabilities:* {}", f.linear_note));
                }
                return Some(format!(
                    r#"{{"contents":{{"kind":"markdown","value":{}}}}}"#,
                    escape_json_str(&md)
                ));
            }
        }
    }

    None
}

fn byte_offset_to_line_col(source: &str, offset: usize) -> (usize, usize) {
    let clamped = source.floor_char_boundary(offset.min(source.len()));
    let prefix = &source[..clamped];
    let line = prefix.bytes().filter(|&b| b == b'\n').count();
    let col = prefix
        .rsplit('\n')
        .next()
        .map(|s| s.encode_utf16().count())
        .unwrap_or(0);
    (line, col)
}

fn handle_definition(params: Option<&JsonVal>, docs: &HashMap<String, String>) -> Option<String> {
    let (uri, line0, col0) = extract_uri_and_pos(params)?;
    let source = docs.get(&uri)?;
    let word = word_at(source, line0, col0)?;

    let (_, files) = load_lsp_program(false, &uri, source, docs, Lang::En).ok()?;
    for fobj in &files {
        for decl in &fobj.program.declarations {
            let matched = match &decl.node {
                TopLevelDecl::Fn(f) => f.name == word,
                TopLevelDecl::Struct(s) => s.name == word,
                TopLevelDecl::Type(t) => t.name == word,
                TopLevelDecl::Interface(i) => i.name == word,
                TopLevelDecl::Task(t) => t.name == word,
                _ => false,
            };
            if matched {
                let (sl, sc) = byte_offset_to_line_col(&fobj.source, decl.span.start);
                let (el, ec) = byte_offset_to_line_col(&fobj.source, decl.span.end);
                return Some(format!(
                    r#"{{"uri":{},"range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}}}}"#,
                    escape_json_str(&fobj.uri),
                    sl,
                    sc,
                    el,
                    ec
                ));
            }
        }
    }
    None
}

fn handle_formatting(params: Option<&JsonVal>, docs: &HashMap<String, String>) -> String {
    let uri = match extract_doc_uri(params) {
        Some(u) => u,
        None => return "[]".into(),
    };
    let source = match docs.get(&uri) {
        Some(s) => s,
        None => return "[]".into(),
    };
    let formatted = match format_source(source) {
        Ok(f) => f,
        Err(_) => return "[]".into(),
    };
    format!(
        r#"[{{"range":{},"newText":{}}}]"#,
        range(source, 0..source.len()),
        escape_json_str(&formatted)
    )
}

fn handle_code_actions(
    params: Option<&JsonVal>,
    docs: &HashMap<String, String>,
    lang: Lang,
    session: &Session,
) -> String {
    let p = match get_obj(params) {
        Some(m) => m,
        None => return "[]".into(),
    };
    let doc_uri = extract_doc_uri(params);
    let mut actions = Vec::new();

    // 1. Machine-applicable WorkspaceEdit quick-fixes from live diagnostics
    if let Some(ref uri) = doc_uri
        && let Some(src) = docs.get(uri)
    {
        let requested = if let Some(r) = p.get("range") {
            let Some((a, b)) = get_obj(Some(r))
                .and_then(|r| Some((offset(src, r.get("start"))?, offset(src, r.get("end"))?)))
            else {
                return "[]".into();
            };
            if a > b {
                return "[]".into();
            }
            Some(a..=b)
        } else {
            None
        };
        let plan = crate::repair::preview(uri, src, None, |candidate| {
            let (program, _) =
                load_lsp_program(true, uri, candidate, docs, lang).map_err(Box::new)?;
            crate::repair::check_program(uri, candidate, &program, lang, None)
        });
        if let Ok(plan) = plan
            && let Some(diag) = &plan.first
            && let Some(fix) = diag.suggested_fix.as_ref()
        {
            let at = diag.line.unwrap_or(1) - 1;
            let col = diag.column.unwrap_or(1) - 1;
            let point = src
                .split_inclusive('\n')
                .take(at)
                .map(str::len)
                .sum::<usize>()
                + src
                    .split('\n')
                    .nth(at)
                    .unwrap_or("")
                    .chars()
                    .take(col)
                    .map(char::len_utf8)
                    .sum::<usize>();
            if requested
                .as_ref()
                .is_none_or(|r| r.contains(&point) || r.contains(&fix.span.start))
            {
                let edits = plan
                    .edits
                    .iter()
                    .map(|edit| {
                        format!(
                            r#"{{"range":{},"newText":{}}}"#,
                            range(src, edit.span.clone()),
                            escape_json_str(&edit.replacement)
                        )
                    })
                    .collect();
                let workspace = session.edit([(uri.as_str(), edits)].into());
                let title = if plan.edits.len() == 1 {
                    format!("Quick Fix: {}", fix.title)
                } else {
                    format!("Apply {} verified fixes in this file", plan.edits.len())
                };
                actions.push(format!(
                    r#"{{"title":{},"kind":"quickfix","edit":{workspace},"data":{}}}"#,
                    escape_json_str(&title),
                    plan.json(false)
                ));
            }
        }
    }
    // 2. NKxxxx explanatory hints from client-provided context diagnostics
    if let Some(ctx) = get_obj(p.get("context"))
        && let Some(JsonVal::Arr(diags)) = ctx.get("diagnostics")
    {
        for d in diags {
            if let JsonVal::Obj(m) = d
                && let Some(code) = get_str(m, "code")
                && let Some(h) = explain_help(code, &[], lang)
            {
                let title = format!("Explain {}: {}", code, h);
                actions.push(format!(
                    r#"{{"title":{},"kind":"quickfix"}}"#,
                    escape_json_str(&title)
                ));
            }
        }
    }
    format!("[{}]", actions.join(","))
}
