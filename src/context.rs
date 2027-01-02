//! Minimal bounded agent context views for first-attempt authoring and failure
//! repair (#297), shared by CLI (`inspect --symbol --compact`, `check --json --compact`)
//! and MCP (`nokyma_inspect`, `nokyma_check`).
//!
//! Design guarantees:
//! - Opt-in only: full outputs remain unchanged when `--compact` / `compact: true` is omitted.
//! - Single-language output (`en` or `es`): never duplicates English + Spanish messages.
//! - Strict deterministic byte budget (`max_bytes`): sheds low-priority fields in fixed
//!   order, explicitly listing `omitted` fields and a `fetch_more` pointer.
//! - Read-only and secret-redacted: never delegates capabilities or leaks host paths/secrets.

use crate::diagnostics::{Diagnostic, SuggestedFix};
use crate::frontend::ast::{Program, TopLevelDecl};
use crate::i18n::Lang;
use crate::mcp::introspect::{FunctionSummary, ModuleManifest, TypeSummary};
use crate::repro::redact_shareable_text;
use nokyma_json::escape_json_str;
use nokyma_sec::crypto::sha256_bytes;
use std::path::Path;

pub const SYMBOL_CONTEXT_SCHEMA_V1: &str = "nokyma.context.symbol.v1";
pub const RETRY_CONTEXT_SCHEMA_V1: &str = "nokyma.context.retry.v1";
pub const DEFAULT_SYMBOL_MAX_BYTES: usize = 2048;
pub const DEFAULT_RETRY_MAX_BYTES: usize = 1536;
pub const MIN_CONTEXT_MAX_BYTES: usize = 256;

fn safe_file_label(file: &str) -> String {
    let p = Path::new(file);
    if p.is_absolute() {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "<redacted_path>".to_string())
    } else {
        redact_shareable_text(file, None)
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for b in sha256_bytes(bytes) {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn json_str_array(items: &[String]) -> String {
    let enc: Vec<String> = items.iter().map(|s| escape_json_str(s)).collect();
    format!("[{}]", enc.join(","))
}

// Keep whole JSON fields in priority order, measuring after escaping.
// The fixed envelope contains only constants, a boolean and a usize.
fn minimal_context(
    schema: &str,
    lang: Lang,
    budget: usize,
    status: &str,
    fields: &[(&str, String)],
) -> String {
    let mut json = format!(
        r#"{{"schema":"{schema}","lang":"{}",{status},"max_bytes":{budget},"omitted":["details"],"fetch_more":"omit compact"}}"#,
        lang.tag()
    );
    for (key, value) in fields {
        let field = format!(r#","{key}":{value}"#);
        if json.len() + field.len() < budget {
            json.insert_str(json.len() - 1, &field);
        }
    }
    json
}

/// Extracts `import "..."` declarations from raw source and/or parsed AST in deterministic order.
pub fn extract_imports(program: &Program, source: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(src) = source {
        for line in src.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("import ")
                && let Some(first_q) = rest.find('"')
                && let Some(end_q) = rest[first_q + 1..].find('"')
            {
                let raw = &rest[first_q + 1..first_q + 1 + end_q];
                let clean = redact_shareable_text(raw.trim(), None);
                if !clean.is_empty() && !out.contains(&clean) {
                    out.push(clean);
                }
            }
        }
    }
    for decl in &program.declarations {
        if let TopLevelDecl::Import(raw) = &decl.node {
            let clean = redact_shareable_text(raw.trim(), None);
            if !clean.is_empty() && !out.contains(&clean) {
                out.push(clean);
            }
        }
    }
    out
}

fn dummy_arg_for_type(ty: &str, types: &[TypeSummary]) -> &'static str {
    let t = ty.trim();
    let resolved = types
        .iter()
        .find(|ts| ts.name == t)
        .map(|ts| ts.detail.as_str())
        .unwrap_or(t);
    if resolved.starts_with("Int")
        || (resolved.contains("Int")
            && !resolved.starts_with("List")
            && !resolved.starts_with("Map"))
    {
        "1"
    } else if resolved.starts_with("Float") {
        "1.0"
    } else if resolved.starts_with("Bool") {
        "true"
    } else if resolved.starts_with("String") {
        "\"sample\""
    } else if resolved.starts_with("List[") {
        "[]"
    } else if resolved.starts_with("Map[") {
        "map_new()"
    } else {
        "arg"
    }
}

fn format_fn_signature(f: &FunctionSummary) -> String {
    let kw = if f.is_task { "task fn" } else { "fn" };
    format!(
        "{} {}({}) -> {}",
        kw,
        f.name,
        f.params.join(", "),
        f.return_type
    )
}

fn synthesize_fn_example(f: &FunctionSummary, types: &[TypeSummary]) -> String {
    let args: Vec<&str> = f
        .params
        .iter()
        .map(|p| {
            let ty = p.split_once(':').map(|(_, rhs)| rhs).unwrap_or(p);
            dummy_arg_for_type(ty, types)
        })
        .collect();
    if f.return_type == "Unit" {
        format!("{}({})", f.name, args.join(", "))
    } else {
        format!("let res = {}({})", f.name, args.join(", "))
    }
}

fn format_type_signature(t: &TypeSummary) -> String {
    if let Some(ref r) = t.refinement {
        format!("type {} = {} where {}", t.name, t.detail, r)
    } else {
        format!("{} {} {{ {} }}", t.kind, t.name, t.detail)
    }
}

/// Renders an opt-in compact, byte-bounded first-attempt symbol context JSON
/// (`nokyma.context.symbol.v1`) in a single language (`en` or `es`).
pub fn render_compact_symbol_context(
    manifest: &ModuleManifest,
    program: &Program,
    source: Option<&str>,
    symbol: &str,
    lang: Lang,
    max_bytes: usize,
) -> String {
    let budget = max_bytes.max(MIN_CONTEXT_MAX_BYTES);
    let q = symbol.trim();
    let ql = q.to_ascii_lowercase();
    let file_label = safe_file_label(&manifest.file);
    let mut imports = extract_imports(program, source);

    let matched_fn = manifest.functions.iter().find(|f| f.name == q).or_else(|| {
        manifest
            .functions
            .iter()
            .find(|f| f.name.to_ascii_lowercase().contains(&ql))
    });
    let matched_type = manifest.types.iter().find(|t| t.name == q).or_else(|| {
        manifest
            .types
            .iter()
            .find(|t| t.name.to_ascii_lowercase().contains(&ql))
    });

    let (found, signature, capabilities, mut requires, mut ensures, mut refinements, example) =
        if let Some(f) = matched_fn {
            let sig = format_fn_signature(f);
            let caps = f.capabilities.clone();
            let reqs = f.requires.clone();
            let enss = f.ensures.clone();
            let refs: Vec<String> = manifest
                .types
                .iter()
                .filter_map(|t| {
                    let r = t.refinement.as_ref()?;
                    if sig.contains(&t.name) {
                        Some(format!("type {} = {} where {}", t.name, t.detail, r))
                    } else {
                        None
                    }
                })
                .collect();
            let ex = synthesize_fn_example(f, &manifest.types);
            (true, sig, caps, reqs, enss, refs, Some(ex))
        } else if let Some(t) = matched_type {
            let sig = format_type_signature(t);
            let refs = t
                .refinement
                .as_ref()
                .map(|r| vec![format!("type {} = {} where {}", t.name, t.detail, r)])
                .unwrap_or_default();
            (true, sig, Vec::new(), Vec::new(), Vec::new(), refs, None)
        } else if let Some(doc) = crate::stdlib::docs_catalog::lookup_primitive_doc(q) {
            let sig = format!("fn {} — {}", doc.name, doc.summary);
            let ex = Some(doc.example.to_string());
            (
                true,
                sig,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                ex,
            )
        } else {
            let not_found_sig = match lang {
                Lang::Es => format!("Símbolo '{}' no encontrado", redact_shareable_text(q, None)),
                _ => format!("Symbol '{}' not found", redact_shareable_text(q, None)),
            };
            (
                false,
                not_found_sig,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                None,
            )
        };

    let mut omitted: Vec<String> = Vec::new();
    let fetch_cmd = format!("nokymac inspect --symbol {} --with-docs {}", q, file_label);

    let build_json = |imports: &[String],
                      requires: &[String],
                      ensures: &[String],
                      refinements: &[String],
                      example: Option<&str>,
                      omitted: &[String],
                      fetch_more: Option<&str>|
     -> String {
        let ex_json = example
            .map(escape_json_str)
            .unwrap_or_else(|| "null".to_string());
        let fetch_json = fetch_more
            .map(escape_json_str)
            .unwrap_or_else(|| "null".to_string());
        let contracts_json = format!(
            "{{\"requires\":{},\"ensures\":{},\"refinements\":{}}}",
            json_str_array(requires),
            json_str_array(ensures),
            json_str_array(refinements),
        );
        let body_without_bytes = format!(
            "{{\"schema\":{},\"lang\":{},\"file\":{},\"symbol\":{},\"found\":{},\"signature\":{},\"imports\":{},\"capabilities\":{},\"contracts\":{},\"example\":{},\"omitted\":{},\"fetch_more\":{},\"max_bytes\":{}}}",
            escape_json_str(SYMBOL_CONTEXT_SCHEMA_V1),
            escape_json_str(lang.tag()),
            escape_json_str(&file_label),
            escape_json_str(q),
            found,
            escape_json_str(&signature),
            json_str_array(imports),
            json_str_array(&capabilities),
            contracts_json,
            ex_json,
            json_str_array(omitted),
            fetch_json,
            budget
        );
        body_without_bytes
    };

    let mut rendered = build_json(
        &imports,
        &requires,
        &ensures,
        &refinements,
        example.as_deref(),
        &omitted,
        None,
    );

    // Deterministic progressive shedding to guarantee rendered.len() <= budget.
    if rendered.len() > budget && example.is_some() {
        omitted.push("example".to_string());
        rendered = build_json(
            &imports,
            &requires,
            &ensures,
            &refinements,
            None,
            &omitted,
            Some(&fetch_cmd),
        );
    }
    if rendered.len() > budget
        && (!requires.is_empty() || !ensures.is_empty() || !refinements.is_empty())
    {
        requires.clear();
        ensures.clear();
        refinements.clear();
        omitted.push("contracts".to_string());
        rendered = build_json(
            &imports,
            &requires,
            &ensures,
            &refinements,
            None,
            &omitted,
            Some(&fetch_cmd),
        );
    }
    if rendered.len() > budget && !imports.is_empty() {
        imports.clear();
        omitted.push("imports".to_string());
        rendered = build_json(
            &imports,
            &requires,
            &ensures,
            &refinements,
            None,
            &omitted,
            Some(&fetch_cmd),
        );
    }

    if rendered.len() >= budget {
        return minimal_context(
            SYMBOL_CONTEXT_SCHEMA_V1,
            lang,
            budget,
            &format!(r#""found":{found}"#),
            &[
                ("symbol", escape_json_str(q)),
                ("signature", escape_json_str(&signature)),
                ("file", escape_json_str(&file_label)),
            ],
        );
    }
    rendered
}

/// Extracts `(expected, actual)` pairs from EN/ES type or arity diagnostics.
pub fn extract_expected_actual(message: &str) -> (Option<String>, Option<String>) {
    // English: "expected X, found Y"
    if let Some(idx) = message.find("expected ") {
        let rest = &message[idx + "expected ".len()..];
        if let Some((exp, after)) = rest.split_once(", found ") {
            let act = after
                .split(['.', '\n', ';', ')'])
                .next()
                .unwrap_or(after)
                .trim();
            return (Some(exp.trim().to_string()), Some(act.to_string()));
        }
    }
    // Spanish variants
    for (pat_start, pat_mid) in [
        ("se esperaba ", ", se encontró "),
        ("se esperaba ", ", pero se obtuvo "),
        ("esperaba ", ", pero se encontró "),
        ("esperaba ", ", pero se obtuvo "),
        ("espera ", " argumentos, pero se pasaron "),
    ] {
        if let Some(idx) = message.find(pat_start) {
            let rest = &message[idx + pat_start.len()..];
            if let Some((exp, after)) = rest.split_once(pat_mid) {
                let act = after
                    .split(['.', '\n', ';', ')'])
                    .next()
                    .unwrap_or(after)
                    .trim();
                return (
                    Some(exp.trim().trim_matches('\'').to_string()),
                    Some(act.trim_matches('\'').to_string()),
                );
            }
        }
    }
    (None, None)
}

/// Redacts host paths, credentials, auth headers, and secret tokens while
/// preserving safe compiler syntax hints (such as `'let mut'` or type names).
fn redact_context_text(input: &str) -> String {
    const SECRET_PREFIXES: &[&str] = &[
        "sk-",
        "sk_live_",
        "sk_test_",
        "ghp_",
        "gho_",
        "github_pat_",
        "hf_",
        "AIza",
        "AKIA",
        "xoxb-",
        "xoxp-",
        "eyJ",
        "postgres://",
        "postgresql://",
        "mongodb://",
        "redis://",
    ];
    const SECRET_KEYS: &[&str] = &[
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "authorization",
        "credential",
        "private_key",
        "dsn",
    ];

    let mut words = Vec::new();
    let mut redact_next = false;
    for raw in input.split_whitespace() {
        if redact_next {
            words.push("<redacted>".to_string());
            redact_next = false;
            continue;
        }
        let lower = raw.to_ascii_lowercase();
        if lower == "bearer" || lower == "basic" {
            words.push(raw.to_string());
            redact_next = true;
            continue;
        }
        if SECRET_PREFIXES.iter().any(|p| raw.contains(p)) {
            words.push("<redacted_secret>".to_string());
            continue;
        }
        if let Some((lhs, _)) = raw.split_once('=')
            && SECRET_KEYS
                .iter()
                .any(|k| lhs.to_ascii_lowercase().contains(k))
        {
            words.push(format!("{}=<redacted>", lhs));
            continue;
        }
        // Scrub absolute host paths while keeping trailing :line:col if present.
        if (raw.starts_with('/') && raw.len() > 1 && raw.as_bytes()[1].is_ascii_alphabetic())
            || (raw.len() > 2
                && raw.as_bytes()[0].is_ascii_alphabetic()
                && raw.as_bytes()[1] == b':'
                && (raw.as_bytes()[2] == b'\\' || raw.as_bytes()[2] == b'/'))
        {
            words.push("<redacted_path>".to_string());
            continue;
        }
        words.push(raw.to_string());
    }
    words.join(" ")
}

/// Renders an opt-in compact, byte-bounded retry/failure diagnostic JSON
/// (`nokyma.context.retry.v1`) in a single language (`en` or `es`).
pub fn render_compact_retry_context(
    diag: &Diagnostic,
    source: Option<&str>,
    validated_edits: Option<&[SuggestedFix]>,
    lang: Lang,
    max_bytes: usize,
) -> String {
    let budget = max_bytes.max(MIN_CONTEXT_MAX_BYTES);
    let file_label = safe_file_label(&diag.file);

    if diag.ok {
        let rendered = format!(
            "{{\"schema\":{},\"ok\":true,\"lang\":{},\"file\":{},\"max_bytes\":{}}}",
            escape_json_str(RETRY_CONTEXT_SCHEMA_V1),
            escape_json_str(lang.tag()),
            escape_json_str(&file_label),
            budget
        );
        if rendered.len() >= budget {
            return minimal_context(RETRY_CONTEXT_SCHEMA_V1, lang, budget, r#""ok":true"#, &[]);
        }
        return rendered;
    }

    let code = diag.code.as_deref().unwrap_or("NK0000");
    let raw_cause = if matches!(lang, Lang::En) && !diag.message_en.is_empty() {
        &diag.message_en
    } else {
        &diag.message
    };
    let (expected_raw, actual_raw) = extract_expected_actual(raw_cause);
    let cause = redact_context_text(raw_cause);
    let expected = expected_raw.map(|s| redact_context_text(&s));
    let actual = actual_raw.map(|s| redact_context_text(&s));
    let next_action = diag.help.as_deref().map(redact_context_text);

    let source_sha = source.map(|s| sha256_hex(s.as_bytes()));
    let repair_plan_json: Option<String> =
        validated_edits
            .filter(|edits| !edits.is_empty())
            .map(|edits| {
                let items: Vec<String> = edits
                .iter()
                .map(|e| {
                    format!(
                        "{{\"span\":[{},{}],\"replacement\":{},\"title\":{},\"applicability\":{}}}",
                        e.span.start,
                        e.span.end,
                        escape_json_str(&e.replacement),
                        escape_json_str(&e.title),
                        escape_json_str(e.applicability)
                    )
                })
                .collect();
                let sha_json = source_sha
                    .as_deref()
                    .map(escape_json_str)
                    .unwrap_or_else(|| "null".to_string());
                format!(
                    "{{\"source_sha256\":{},\"edits\":[{}]}}",
                    sha_json,
                    items.join(",")
                )
            });

    let line_json = diag
        .line
        .map(|l| l.to_string())
        .unwrap_or_else(|| "null".to_string());
    let col_json = diag
        .column
        .map(|c| c.to_string())
        .unwrap_or_else(|| "null".to_string());
    let exp_json = expected
        .as_deref()
        .map(escape_json_str)
        .unwrap_or_else(|| "null".to_string());
    let act_json = actual
        .as_deref()
        .map(escape_json_str)
        .unwrap_or_else(|| "null".to_string());

    let mut omitted: Vec<String> = Vec::new();
    let fetch_full = format!("nokymac check --json {}", file_label);
    let fetch_fix = format!("nokymac check --fix --dry-run --json {}", file_label);

    let build = |cause: &str,
                 next_action: Option<&str>,
                 repair_plan: Option<&str>,
                 omitted: &[String],
                 fetch_more: Option<&str>|
     -> String {
        let next_json = next_action
            .map(escape_json_str)
            .unwrap_or_else(|| "null".to_string());
        let plan_json = repair_plan.unwrap_or("null");
        let fetch_json = fetch_more
            .map(escape_json_str)
            .unwrap_or_else(|| "null".to_string());
        format!(
            "{{\"schema\":{},\"ok\":false,\"lang\":{},\"code\":{},\"phase\":{},\"cause\":{},\"location\":{{\"file\":{},\"line\":{},\"column\":{}}},\"expected\":{},\"actual\":{},\"next_action\":{},\"repair_plan\":{},\"omitted\":{},\"fetch_more\":{},\"max_bytes\":{}}}",
            escape_json_str(RETRY_CONTEXT_SCHEMA_V1),
            escape_json_str(lang.tag()),
            escape_json_str(code),
            escape_json_str(&diag.phase),
            escape_json_str(cause),
            escape_json_str(&file_label),
            line_json,
            col_json,
            exp_json,
            act_json,
            next_json,
            plan_json,
            json_str_array(omitted),
            fetch_json,
            budget
        )
    };

    let mut fetch_more: Option<&str> = None;
    let mut rendered = build(
        &cause,
        next_action.as_deref(),
        repair_plan_json.as_deref(),
        &omitted,
        fetch_more,
    );

    if rendered.len() > budget && repair_plan_json.is_some() {
        omitted.push("repair_plan".to_string());
        fetch_more = Some(&fetch_fix);
        rendered = build(&cause, next_action.as_deref(), None, &omitted, fetch_more);
    }
    if rendered.len() > budget && next_action.is_some() {
        omitted.push("next_action".to_string());
        fetch_more = Some(&fetch_full);
        rendered = build(&cause, None, None, &omitted, fetch_more);
    }
    if rendered.len() >= budget {
        return minimal_context(
            RETRY_CONTEXT_SCHEMA_V1,
            lang,
            budget,
            r#""ok":false"#,
            &[
                ("code", escape_json_str(code)),
                (
                    "location",
                    format!(r#"{{"line":{line_json},"column":{col_json}}}"#),
                ),
                ("cause", escape_json_str(&cause)),
                ("phase", escape_json_str(&diag.phase)),
            ],
        );
    }
    rendered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_expected_and_actual_en_and_es() {
        assert_eq!(
            extract_expected_actual("Type mismatch: expected Int, found String"),
            (Some("Int".into()), Some("String".into()))
        );
        assert_eq!(
            extract_expected_actual(
                "Incompatibilidad de tipos: se esperaba Bool, se encontró Int."
            ),
            (Some("Bool".into()), Some("Int".into()))
        );
    }

    #[test]
    fn retry_context_enforces_byte_budget_and_omits_bilingual_duplication() {
        let diag = Diagnostic::error_localized(
            "typecheck",
            "/tmp/secret_tenant/app.nk",
            Some("NK1001"),
            &["Int".into(), "String".into()],
            "Type mismatch: expected Int, found String".into(),
            None,
            Lang::Es,
            None,
            None,
        );
        let compact = render_compact_retry_context(&diag, None, None, Lang::Es, 360);
        assert!(compact.len() <= 360, "len={} json={compact}", compact.len());
        assert!(
            !compact.contains("message_en"),
            "must not duplicate bilingual messages"
        );
        assert!(!compact.contains("secret_tenant"), "must redact host path");
        assert!(compact.contains("\"lang\":\"es\""), "json={compact}");
    }
}
