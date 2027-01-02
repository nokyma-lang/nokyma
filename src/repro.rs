//! Deterministic multi-file reproduction bundles and source-free shareable
//! failure reports (#298), complementing the #287 runtime trace model.
//!
//! Two explicitly separated outputs:
//! 1. **Local private bundle (`manifest.json` + `files/<rel_path>`):** opt-in,
//!    preserves relative import graph and SHA-256 checksums so a multi-file
//!    failure can be replayed from another directory without network access,
//!    credentials, or business writes.
//! 2. **Shareable diagnostic report (`shareable_report.json`):** source-free by
//!    default, strips host paths, environment values, and secret-bearing
//!    literals/tokens, distinguishes external data errors from VM invariants,
//!    and explicitly marks `reproducible: false` when omitted evidence prevents
//!    direct replay.

use crate::frontend::ast::TopLevelDecl;
use crate::frontend::{lexer, loader, parser};
use crate::i18n::{self, Lang};
use crate::ir::lower::LoweringContext;
use crate::ir::perceus::PerceusPass;
use crate::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use crate::runtime::vm::VmLimits;
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::{Document as JsonVal, escape_json_str, parse_document};
use nokyma_sec::crypto::sha256_bytes;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const MANIFEST_SCHEMA_V2: &str = "nokyma.repro_manifest.v2";
pub const SHAREABLE_SCHEMA_V1: &str = "nokyma.shareable_report.v1";

/// High-level failure classification distinguishing external data errors from VM invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureClass {
    ExternalDataError,
    BudgetOrCapability,
    ContractViolation,
    StaticDiagnostic,
    VmInvariant,
}

impl FailureClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExternalDataError => "external_data_error",
            Self::BudgetOrCapability => "budget_or_capability",
            Self::ContractViolation => "contract_violation",
            Self::StaticDiagnostic => "static_diagnostic",
            Self::VmInvariant => "vm_invariant",
        }
    }
}

/// Classifies an error code + raw message into an explicit root-cause category.
pub fn classify_failure(phase: &str, code: &str, message: &str) -> FailureClass {
    let lower = message.to_ascii_lowercase();
    if matches!(phase, "lex" | "parse" | "module" | "typecheck" | "backend")
        || code.starts_with("NK0")
        || code.starts_with("NK1")
        || code.starts_with("NK26")
    {
        return FailureClass::StaticDiagnostic;
    }
    if matches!(code, "NK2201" | "NK2202" | "NK2301")
        || lower.contains("cuota de memoria")
        || lower.contains("presupuesto vm")
        || lower.contains("violación de capacidad")
        || lower.contains("capability")
    {
        return FailureClass::BudgetOrCapability;
    }
    if code == "NK2101"
        || lower.contains("violación de contrato")
        || lower.contains("assertion failed")
        || lower.contains("contract")
    {
        return FailureClass::ContractViolation;
    }
    if matches!(code, "NK2401" | "NK2402" | "NK2403")
        || lower.contains("jdoc_")
        || lower.contains("json_parse")
        || lower.contains("parse_int")
        || lower.contains("parse_float")
        || lower.contains("división")
        || lower.contains("division by zero")
        || lower.contains("fuera de rango")
        || lower.contains("out of bounds")
        || lower.contains("not found")
        || lower.contains("no encontrada")
        || lower.contains("wrong type")
        || lower.contains("missing field")
    {
        return FailureClass::ExternalDataError;
    }
    FailureClass::VmInvariant
}

/// Consumer event matching the #287 task/call trace model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTraceEvent {
    pub task_id: String,
    pub parent_task_id: Option<String>,
    pub kind: String,
    pub function: String,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub detail: Option<String>,
}

/// First causal failure and its task/call chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CausalFailure {
    pub phase: String,
    pub code: String,
    pub classification: FailureClass,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
    pub task_chain: Vec<TaskTraceEvent>,
}

/// Metadata for a single file in a multi-file project graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedFile {
    pub rel_path: String,
    pub sha256: String,
    pub bytes: usize,
    pub included: bool,
}

/// Captured multi-file project graph rooted at a relative entry path.
#[derive(Debug, Clone)]
pub struct ProjectGraph {
    pub root_dir: PathBuf,
    pub entry_rel: String,
    pub files: BTreeMap<String, (CapturedFile, String)>,
    pub missing_dependencies: Vec<String>,
}

/// Result of replaying a local private reproduction bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayResult {
    pub matched: bool,
    pub command: String,
    pub backend: String,
    pub recorded_code: String,
    pub replayed_code: String,
    pub recorded_location: String,
    pub replayed_location: String,
    pub classification: String,
    pub replayed_error: String,
}

impl ReplayResult {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"matched\":{},\"command\":{},\"backend\":{},\"recorded_code\":{},\"replayed_code\":{},\"recorded_location\":{},\"replayed_location\":{},\"classification\":{},\"replayed_error\":{}}}",
            self.matched,
            escape_json_str(&self.command),
            escape_json_str(&self.backend),
            escape_json_str(&self.recorded_code),
            escape_json_str(&self.replayed_code),
            escape_json_str(&self.recorded_location),
            escape_json_str(&self.replayed_location),
            escape_json_str(&self.classification),
            escape_json_str(&self.replayed_error),
        )
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = sha256_bytes(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp);
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn to_posix_rel(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(os) => Some(os.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn common_ancestor(paths: &[PathBuf]) -> PathBuf {
    let mut iter = paths.iter();
    let Some(first) = iter.next() else {
        return PathBuf::from(".");
    };
    let mut prefix: Vec<Component<'_>> = first.parent().unwrap_or(first).components().collect();
    for p in iter {
        let dir = p.parent().unwrap_or(p);
        let comps: Vec<Component<'_>> = dir.components().collect();
        let mut common_len = 0usize;
        while common_len < prefix.len()
            && common_len < comps.len()
            && prefix[common_len] == comps[common_len]
        {
            common_len += 1;
        }
        prefix.truncate(common_len);
    }
    let mut out = PathBuf::new();
    for c in prefix {
        out.push(c);
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

/// Extracts `import "..."` targets from source without failing on later syntax errors.
fn extract_import_paths(source: &str) -> Vec<String> {
    if let Ok(tokens) = lexer::tokenize(source)
        && let Ok(ast) = parser::Parser::new(tokens).parse_program()
    {
        let mut out = Vec::new();
        for decl in ast.declarations {
            if let TopLevelDecl::Import(raw) = decl.node {
                let target = raw
                    .split_once(" as ")
                    .map(|(p, _)| p.trim())
                    .unwrap_or(raw.trim());
                if !target.is_empty() {
                    out.push(target.to_string());
                }
            }
        }
        return out;
    }

    // Best-effort line fallback when a file fails to parse after its import header.
    let mut out = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("import ")
            && let Some(first_q) = rest.find('"')
            && let Some(end_q) = rest[first_q + 1..].find('"')
        {
            let raw = &rest[first_q + 1..first_q + 1 + end_q];
            let target = raw
                .split_once(" as ")
                .map(|(p, _)| p.trim())
                .unwrap_or(raw.trim());
            if !target.is_empty() {
                out.push(target.to_string());
            }
        }
    }
    out
}

/// Walks an entry `.nk` file and all reachable local relative imports.
pub fn collect_project_graph(
    entry_path: &Path,
    entry_override_source: Option<&str>,
) -> ProjectGraph {
    let abs_entry = if entry_path.is_absolute() {
        normalize_lexical(entry_path)
    } else {
        normalize_lexical(
            &std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(entry_path),
        )
    };

    let mut visited: BTreeSet<PathBuf> = BTreeSet::new();
    let mut queue: Vec<PathBuf> = vec![abs_entry.clone()];
    let mut collected_raw: Vec<(PathBuf, String)> = Vec::new();
    let mut missing: BTreeSet<String> = BTreeSet::new();

    while let Some(current) = queue.pop() {
        if !visited.insert(current.clone()) {
            continue;
        }
        let source_opt = if current == abs_entry {
            entry_override_source
                .map(ToOwned::to_owned)
                .or_else(|| fs::read_to_string(&current).ok())
        } else {
            fs::read_to_string(&current).ok()
        };
        let Some(src) = source_opt else {
            missing.insert(
                current
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "unknown.nk".to_string()),
            );
            continue;
        };
        let cur_dir = current.parent().unwrap_or_else(|| Path::new("."));
        for imp in extract_import_paths(&src) {
            if imp.starts_with("std/") {
                continue;
            }
            if imp.starts_with('/') || imp.starts_with('\\') || imp.contains('\0') {
                missing.insert(imp);
                continue;
            }
            let candidate = normalize_lexical(&cur_dir.join(&imp));
            let with_ext = if candidate.extension().is_none() {
                candidate.with_extension("nk")
            } else {
                candidate
            };
            if with_ext.exists() {
                queue.push(with_ext);
            } else {
                missing.insert(imp);
            }
        }
        collected_raw.push((current, src));
    }

    let all_paths: Vec<PathBuf> = collected_raw.iter().map(|(p, _)| p.clone()).collect();
    let root_dir = common_ancestor(&all_paths);
    let entry_rel = abs_entry
        .strip_prefix(&root_dir)
        .map(to_posix_rel)
        .unwrap_or_else(|_| {
            abs_entry
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "main.nk".to_string())
        });

    let mut files = BTreeMap::new();
    for (abs_path, src) in collected_raw {
        let rel = abs_path
            .strip_prefix(&root_dir)
            .map(to_posix_rel)
            .unwrap_or_else(|_| {
                abs_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "module.nk".to_string())
            });
        let meta = CapturedFile {
            rel_path: rel.clone(),
            sha256: sha256_hex(src.as_bytes()),
            bytes: src.len(),
            included: true,
        };
        files.insert(rel, (meta, src));
    }

    ProjectGraph {
        root_dir,
        entry_rel,
        files,
        missing_dependencies: missing.into_iter().collect(),
    }
}

/// Redacts host paths, credentials, tokens, quoted literals, free-form user
/// assertion/contract payloads, and sensitive key/value assignments so shareable
/// diagnostic reports never leak secrets.
pub fn redact_shareable_text(input: &str, project_root: Option<&Path>) -> String {
    let mut out = input.to_string();

    // 1. Free-form user assertion / contract messages may contain arbitrary unquoted secrets.
    for prefix in [
        "Assertion failed:",
        "VIOLACIÓN DE CONTRATO:",
        "CONTRACT VIOLATION:",
    ] {
        if let Some(idx) = out.find(prefix) {
            let head = &out[..idx + prefix.len()];
            out = format!("{} <redacted_message>", head);
            break;
        }
    }

    // 2. Replace project root prefix with relative paths before generic path scrubbing.
    if let Some(root) = project_root {
        let root_str = root.to_string_lossy();
        if !root_str.is_empty() && root_str != "." && root_str != "/" {
            let with_slash = format!("{}/", root_str.trim_end_matches('/'));
            out = out.replace(&with_slash, "");
            out = out.replace(root_str.as_ref(), "<project_root>");
        }
    }

    // 3. Scrub credential URLs, auth headers, token prefixes, and key=value secret assignments
    //    BEFORE path scrubbing so scheme://user:pass@host is not partially matched as a drive path.
    out = scrub_secret_tokens(&out);

    // 4. Scrub absolute Unix/Windows paths (e.g. /home/user/..., /tmp/..., C:\Users\...).
    out = scrub_absolute_paths(&out);

    // 5. Scrub quoted string literals (`"..."` and `'...'`) that may carry user/secret values.
    out = scrub_quoted_literals(&out);

    out
}

fn scrub_absolute_paths(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let is_unix_abs = bytes[i] == b'/'
            && (i == 0
                || matches!(
                    bytes[i - 1],
                    b' ' | b'\t' | b'\n' | b'\r' | b'(' | b'[' | b':' | b'=' | b',' | b'"' | b'\''
                ))
            && i + 1 < bytes.len()
            && bytes[i + 1].is_ascii_alphabetic();
        let is_win_abs = i + 2 < bytes.len()
            && bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == b':'
            && (bytes[i + 2] == b'\\' || bytes[i + 2] == b'/');

        if is_unix_abs || is_win_abs {
            let mut j = i;
            while j < bytes.len()
                && !matches!(
                    bytes[j],
                    b' ' | b'\t' | b'\n' | b'\r' | b')' | b']' | b',' | b'"' | b'\'' | b';'
                )
            {
                // Preserve trailing :line:col suffixes outside the scrubbed path.
                if bytes[j] == b':' && j > i + 1 && bytes.get(j + 1).is_some_and(u8::is_ascii_digit)
                {
                    break;
                }
                j += 1;
            }
            out.push_str("<redacted_path>");
            i = j;
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn scrub_quoted_literals(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' || c == '\'' {
            let quote = c;
            let mut j = i + 1;
            let mut closed = false;
            while j < chars.len() {
                if chars[j] == '\\' && j + 1 < chars.len() {
                    j += 2;
                    continue;
                }
                if chars[j] == quote {
                    closed = true;
                    break;
                }
                j += 1;
            }
            if closed {
                let inner: String = chars[i + 1..j].iter().collect();
                // Keep short safe identifier-like tokens only if they don't look secret,
                // otherwise redact any literal content so arbitrary secret canaries never leak.
                if inner.is_empty() {
                    out.push(quote);
                    out.push(quote);
                } else {
                    out.push(quote);
                    out.push_str("<redacted>");
                    out.push(quote);
                }
                i = j + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn scrub_secret_tokens(s: &str) -> String {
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
        "mongodb+srv://",
        "redis://",
        "mysql://",
        "amqp://",
    ];
    const SECRET_KEYS: &[&str] = &[
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "authorization",
        "bearer",
        "credential",
        "private_key",
        "dsn",
    ];

    let mut out = Vec::new();
    let mut redact_next = false;
    for raw_word in s.split_whitespace() {
        if redact_next {
            out.push("<redacted>".to_string());
            redact_next = false;
            continue;
        }
        let lower = raw_word.to_ascii_lowercase();
        if lower == "bearer" || lower == "basic" {
            out.push(raw_word.to_string());
            redact_next = true;
            continue;
        }
        if SECRET_PREFIXES.iter().any(|p| raw_word.contains(p)) {
            out.push("<redacted_secret>".to_string());
            continue;
        }
        if let Some((lhs, _rhs)) = raw_word.split_once('=') {
            let lhs_lower = lhs.to_ascii_lowercase();
            if SECRET_KEYS.iter().any(|k| lhs_lower.contains(k)) {
                out.push(format!("{}=<redacted>", lhs));
                continue;
            }
        }
        if let Some((lhs, _rhs)) = raw_word.split_once(':') {
            let lhs_lower = lhs.to_ascii_lowercase();
            if SECRET_KEYS.iter().any(|k| lhs_lower.contains(k)) && !raw_word.ends_with(':') {
                out.push(format!("{}:<redacted>", lhs));
                continue;
            }
        }
        out.push(raw_word.to_string());
    }
    out.join(" ")
}

fn serialize_task_chain(
    events: &[TaskTraceEvent],
    redact_root: Option<&Path>,
    redact: bool,
) -> String {
    let items: Vec<String> = events
        .iter()
        .map(|ev| {
            let parent = match &ev.parent_task_id {
                Some(p) => escape_json_str(p),
                None => "null".to_string(),
            };
            let file = match &ev.file {
                Some(f) if redact => escape_json_str(&redact_shareable_text(f, redact_root)),
                Some(f) => escape_json_str(f),
                None => "null".to_string(),
            };
            let line = match ev.line {
                Some(l) => l.to_string(),
                None => "null".to_string(),
            };
            let detail = match &ev.detail {
                Some(d) if redact => escape_json_str(&redact_shareable_text(d, redact_root)),
                Some(d) => escape_json_str(d),
                None => "null".to_string(),
            };
            format!(
                "{{\"task_id\":{},\"parent_task_id\":{},\"kind\":{},\"function\":{},\"file\":{},\"line\":{},\"detail\":{}}}",
                escape_json_str(&ev.task_id),
                parent,
                escape_json_str(&ev.kind),
                escape_json_str(&ev.function),
                file,
                line,
                detail
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn serialize_files_array(graph: &ProjectGraph, include_sources: bool) -> String {
    let items: Vec<String> = graph
        .files
        .values()
        .map(|(meta, _)| {
            format!(
                "{{\"path\":{},\"sha256\":{},\"bytes\":{},\"included\":{}}}",
                escape_json_str(&meta.rel_path),
                escape_json_str(&meta.sha256),
                meta.bytes,
                include_sources
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn serialize_string_array(items: &[String]) -> String {
    let encoded: Vec<String> = items.iter().map(|s| escape_json_str(s)).collect();
    format!("[{}]", encoded.join(","))
}

fn normalize_file_to_rel(file: &str, graph: &ProjectGraph) -> String {
    let p = Path::new(file);
    let norm = if p.is_absolute() {
        normalize_lexical(p)
    } else {
        normalize_lexical(
            &std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(p),
        )
    };
    norm.strip_prefix(&graph.root_dir)
        .map(to_posix_rel)
        .unwrap_or_else(|_| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| graph.entry_rel.clone())
        })
}

/// Builds a source-free, secret-redacted shareable diagnostic report JSON string.
///
/// Explicitly sets `reproducible: false` and `insufficient_for_replay: true` so
/// consumers know the redacted report cannot be replayed directly.
pub fn build_shareable_report(
    graph: &ProjectGraph,
    command: &str,
    backend: &str,
    failure: &CausalFailure,
) -> String {
    let rel_file = failure
        .file
        .as_deref()
        .map(|f| normalize_file_to_rel(f, graph))
        .unwrap_or_else(|| graph.entry_rel.clone());
    let redacted_msg = redact_shareable_text(&failure.message, Some(&graph.root_dir));
    let task_chain_json = serialize_task_chain(&failure.task_chain, Some(&graph.root_dir), true);
    let files_json = serialize_files_array(graph, false);
    let missing_json = serialize_string_array(&graph.missing_dependencies);
    let line_json = failure
        .line
        .map(|l| l.to_string())
        .unwrap_or_else(|| "null".to_string());
    let col_json = failure
        .column
        .map(|c| c.to_string())
        .unwrap_or_else(|| "null".to_string());

    format!(
        "{{\"schema\":{},\"mode\":\"shareable_redacted\",\"reproducible\":false,\"insufficient_for_replay\":true,\"insufficient_reason\":{},\"env_captured\":false,\"sources_included\":false,\"compiler_version\":{},\"command\":{},\"backend\":{},\"root\":{},\"files\":{},\"missing_dependencies\":{},\"causal_failure\":{{\"phase\":{},\"code\":{},\"classification\":{},\"file\":{},\"line\":{},\"column\":{},\"message\":{},\"task_chain\":{}}}}}\n",
        escape_json_str(SHAREABLE_SCHEMA_V1),
        escape_json_str(
            "Shareable report omits source files, environment variables, and raw literals by default; generate an explicit local reproduction bundle to replay."
        ),
        escape_json_str(env!("CARGO_PKG_VERSION")),
        escape_json_str(command),
        escape_json_str(backend),
        escape_json_str(&graph.entry_rel),
        files_json,
        missing_json,
        escape_json_str(&failure.phase),
        escape_json_str(&failure.code),
        escape_json_str(failure.classification.as_str()),
        escape_json_str(&rel_file),
        line_json,
        col_json,
        escape_json_str(&redacted_msg),
        task_chain_json,
    )
}

/// Builds a local private multi-file reproduction manifest JSON string.
pub fn build_local_manifest(
    graph: &ProjectGraph,
    command: &str,
    backend: &str,
    failure: &CausalFailure,
    filter: Option<&str>,
) -> String {
    let rel_file = failure
        .file
        .as_deref()
        .map(|f| normalize_file_to_rel(f, graph))
        .unwrap_or_else(|| graph.entry_rel.clone());
    let reproducible = graph.missing_dependencies.is_empty();
    let insufficient_reason = if reproducible {
        "null".to_string()
    } else {
        escape_json_str("One or more local imports were missing when capturing the bundle.")
    };
    let filter_json = filter
        .map(escape_json_str)
        .unwrap_or_else(|| "null".to_string());
    let line_json = failure
        .line
        .map(|l| l.to_string())
        .unwrap_or_else(|| "null".to_string());
    let col_json = failure
        .column
        .map(|c| c.to_string())
        .unwrap_or_else(|| "null".to_string());
    let task_chain_json = serialize_task_chain(&failure.task_chain, Some(&graph.root_dir), false);
    let files_json = serialize_files_array(graph, true);
    let missing_json = serialize_string_array(&graph.missing_dependencies);

    format!(
        "{{\"schema\":{},\"mode\":\"local_private\",\"reproducible\":{},\"insufficient_for_replay\":{},\"insufficient_reason\":{},\"env_captured\":false,\"sources_included\":true,\"compiler_version\":{},\"command\":{},\"backend\":{},\"filter\":{},\"root\":{},\"files\":{},\"missing_dependencies\":{},\"causal_failure\":{{\"phase\":{},\"code\":{},\"classification\":{},\"file\":{},\"line\":{},\"column\":{},\"message\":{},\"task_chain\":{}}}}}\n",
        escape_json_str(MANIFEST_SCHEMA_V2),
        reproducible,
        !reproducible,
        insufficient_reason,
        escape_json_str(env!("CARGO_PKG_VERSION")),
        escape_json_str(command),
        escape_json_str(backend),
        filter_json,
        escape_json_str(&graph.entry_rel),
        files_json,
        missing_json,
        escape_json_str(&failure.phase),
        escape_json_str(&failure.code),
        escape_json_str(failure.classification.as_str()),
        escape_json_str(&rel_file),
        line_json,
        col_json,
        escape_json_str(&failure.message),
        task_chain_json,
    )
}

/// Writes an explicit local multi-file reproduction bundle (`manifest.json`,
/// `files/<rel_path>`, `shareable_report.json`, plus legacy `repro.nk`,
/// `diagnostic.json`, `metadata.json`, `repro.sh` for backwards compatibility).
#[allow(clippy::too_many_arguments)]
pub fn write_multifile_repro_bundle(
    repro_dir: &Path,
    command: &str,
    backend: &str,
    entry_path: &Path,
    entry_source: &str,
    diagnostic_json: &str,
    failure: &CausalFailure,
    filter: Option<&str>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(repro_dir).map_err(|e| {
        format!(
            "Could not create repro directory '{}': {}",
            repro_dir.display(),
            e
        )
    })?;

    let graph = collect_project_graph(entry_path, Some(entry_source));
    let files_root = repro_dir.join("files");
    fs::create_dir_all(&files_root).map_err(|e| {
        format!(
            "Could not create repro files directory '{}': {}",
            files_root.display(),
            e
        )
    })?;

    for (rel, (_, src)) in &graph.files {
        let dest = files_root.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("Could not create parent dir '{}': {}", parent.display(), e)
            })?;
        }
        fs::write(&dest, src)
            .map_err(|e| format!("Could not write '{}': {}", dest.display(), e))?;
    }

    let manifest = build_local_manifest(&graph, command, backend, failure, filter);
    fs::write(repro_dir.join("manifest.json"), manifest)
        .map_err(|e| format!("Could not write manifest.json: {}", e))?;

    let shareable = build_shareable_report(&graph, command, backend, failure);
    fs::write(repro_dir.join("shareable_report.json"), shareable)
        .map_err(|e| format!("Could not write shareable_report.json: {}", e))?;

    // Preserve legacy 4-file contract (`repro.nk`, `diagnostic.json`, `metadata.json`, `repro.sh`).
    let repro_nk = repro_dir.join("repro.nk");
    let diag_file = repro_dir.join("diagnostic.json");
    let meta_file = repro_dir.join("metadata.json");
    let script_file = repro_dir.join("repro.sh");

    fs::write(&repro_nk, entry_source)
        .map_err(|e| format!("Could not write '{}': {}", repro_nk.display(), e))?;
    fs::write(&diag_file, format!("{}\n", diagnostic_json.trim()))
        .map_err(|e| format!("Could not write '{}': {}", diag_file.display(), e))?;

    let sha_hex = sha256_hex(entry_source.as_bytes());
    let filter_json = filter
        .map(escape_json_str)
        .unwrap_or_else(|| "null".to_string());
    let metadata = format!(
        "{{\"command\":{},\"file\":{},\"filter\":{},\"nokymac_version\":{},\"source_sha256\":{},\"manifest\":\"manifest.json\",\"shareable_report\":\"shareable_report.json\"}}\n",
        escape_json_str(command),
        escape_json_str(&graph.entry_rel),
        filter_json,
        escape_json_str(env!("CARGO_PKG_VERSION")),
        escape_json_str(&sha_hex),
    );
    fs::write(&meta_file, metadata)
        .map_err(|e| format!("Could not write '{}': {}", meta_file.display(), e))?;

    let entry_in_bundle = format!("files/{}", graph.entry_rel);
    let shell_cmd = match (command, filter) {
        ("test", Some(f)) => format!(
            "#!/usr/bin/env sh\nset -eu\nnokymac test --filter '{}' --json \"$(dirname \"$0\")/{}\"\n",
            f.replace('\'', "'\\''"),
            entry_in_bundle
        ),
        ("test", None) => format!(
            "#!/usr/bin/env sh\nset -eu\nnokymac test --json \"$(dirname \"$0\")/{}\"\n",
            entry_in_bundle
        ),
        ("run", _) => format!(
            "#!/usr/bin/env sh\nset -eu\nnokymac run --json \"$(dirname \"$0\")/{}\"\n",
            entry_in_bundle
        ),
        _ => format!(
            "#!/usr/bin/env sh\nset -eu\nnokymac check --json \"$(dirname \"$0\")/{}\"\n",
            entry_in_bundle
        ),
    };
    fs::write(&script_file, shell_cmd)
        .map_err(|e| format!("Could not write '{}': {}", script_file.display(), e))?;

    Ok(repro_dir.to_path_buf())
}

/// Writes ONLY a source-free redacted shareable diagnostic report to `out_path`.
pub fn write_shareable_report_file(
    out_path: &Path,
    command: &str,
    backend: &str,
    entry_path: &Path,
    entry_source: &str,
    failure: &CausalFailure,
) -> Result<PathBuf, String> {
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create directory '{}': {}", parent.display(), e))?;
    }
    let graph = collect_project_graph(entry_path, Some(entry_source));
    let report = build_shareable_report(&graph, command, backend, failure);
    fs::write(out_path, report)
        .map_err(|e| format!("Could not write '{}': {}", out_path.display(), e))?;
    Ok(out_path.to_path_buf())
}

/// Legacy single-entry helper preserved for backwards compatibility; upgrades
/// automatically to multi-file capture when `file_label` points to a file on disk.
pub fn write_repro_bundle(
    repro_dir: &Path,
    command: &str,
    file_label: &str,
    source: &str,
    diagnostic_json: &str,
    filter: Option<&str>,
) -> Result<PathBuf, String> {
    let (phase, code, line, col, message) = extract_diag_fields(diagnostic_json, command);
    let classification = classify_failure(&phase, &code, &message);
    let failure = CausalFailure {
        phase,
        code,
        classification,
        file: Some(file_label.to_string()),
        line,
        column: col,
        message,
        task_chain: vec![TaskTraceEvent {
            task_id: "root".to_string(),
            parent_task_id: None,
            kind: "error".to_string(),
            function: "main".to_string(),
            file: Some(file_label.to_string()),
            line,
            detail: None,
        }],
    };
    write_multifile_repro_bundle(
        repro_dir,
        command,
        if command == "run" {
            "bytecode_vm"
        } else {
            command
        },
        Path::new(file_label),
        source,
        diagnostic_json,
        &failure,
        filter,
    )
}

fn extract_diag_fields(
    diagnostic_json: &str,
    fallback_phase: &str,
) -> (String, String, Option<usize>, Option<usize>, String) {
    if let Ok(JsonVal::Obj(map)) = parse_document(diagnostic_json) {
        let phase = match map.get("phase") {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => fallback_phase.to_string(),
        };
        let code = match map.get("code") {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => "NK2900".to_string(),
        };
        let line = match map.get("line") {
            Some(JsonVal::Num(n)) => n.integer().and_then(|v| usize::try_from(v).ok()),
            _ => None,
        };
        let col = match map.get("column") {
            Some(JsonVal::Num(n)) => n.integer().and_then(|v| usize::try_from(v).ok()),
            _ => None,
        };
        let msg = match map.get("message") {
            Some(JsonVal::Str(s)) => s.clone(),
            _ => diagnostic_json.trim().to_string(),
        };
        return (phase, code, line, col, msg);
    }
    (
        fallback_phase.to_string(),
        "NK2900".to_string(),
        None,
        None,
        diagnostic_json.trim().to_string(),
    )
}

fn json_str<'a>(obj: &'a BTreeMap<String, JsonVal>, key: &str) -> Option<&'a str> {
    match obj.get(key) {
        Some(JsonVal::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn json_bool(obj: &BTreeMap<String, JsonVal>, key: &str) -> Option<bool> {
    match obj.get(key) {
        Some(JsonVal::Bool(b)) => Some(*b),
        _ => None,
    }
}

fn json_usize(obj: &BTreeMap<String, JsonVal>, key: &str) -> Option<usize> {
    match obj.get(key) {
        Some(JsonVal::Num(n)) => n.integer().and_then(|v| usize::try_from(v).ok()),
        _ => None,
    }
}

/// Safely replays a local multi-file reproduction bundle from any directory.
///
/// Safety guarantees:
/// - Rejects redacted/shareable reports with an explicit insufficient-evidence error.
/// - Rejects missing or checksum-mismatched dependencies instead of simulating success.
/// - Runs strictly pure (no network, no credentials, no host capabilities, no business writes).
pub fn replay_bundle(bundle_or_report: &Path) -> Result<ReplayResult, String> {
    let manifest_path = if bundle_or_report.is_dir() {
        bundle_or_report.join("manifest.json")
    } else {
        bundle_or_report.to_path_buf()
    };
    let bundle_dir = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    let raw = fs::read_to_string(&manifest_path).map_err(|e| {
        format!(
            "Cannot read repro manifest '{}': {}",
            manifest_path.display(),
            e
        )
    })?;
    let JsonVal::Obj(root_obj) = parse_document(&raw).map_err(|e| {
        format!(
            "Invalid repro manifest JSON '{}': {}",
            manifest_path.display(),
            e
        )
    })?
    else {
        return Err("Repro manifest root must be a JSON object".into());
    };

    let mode = json_str(&root_obj, "mode").unwrap_or("unknown");
    let reproducible = json_bool(&root_obj, "reproducible").unwrap_or(false);
    if mode == "shareable_redacted" || !reproducible {
        let reason = json_str(&root_obj, "insufficient_reason")
            .unwrap_or("Report is redacted or missing required source dependencies.");
        return Err(format!(
            "Insufficient evidence to replay (mode={}): {}",
            mode, reason
        ));
    }

    if let Some(JsonVal::Arr(missing)) = root_obj.get("missing_dependencies")
        && !missing.is_empty()
    {
        let names: Vec<String> = missing
            .iter()
            .filter_map(|v| match v {
                JsonVal::Str(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        return Err(format!(
            "Missing dependencies recorded in manifest: {}",
            names.join(", ")
        ));
    }

    let command = json_str(&root_obj, "command")
        .unwrap_or("check")
        .to_string();
    let backend = json_str(&root_obj, "backend")
        .unwrap_or("bytecode_vm")
        .to_string();
    let entry_rel = json_str(&root_obj, "root")
        .ok_or_else(|| "Repro manifest is missing 'root' entry path".to_string())?
        .to_string();

    let files_root = bundle_dir.join("files");
    if let Some(JsonVal::Arr(files)) = root_obj.get("files") {
        for item in files {
            let JsonVal::Obj(fobj) = item else {
                continue;
            };
            let Some(rel) = json_str(fobj, "path") else {
                continue;
            };
            let expected_sha = json_str(fobj, "sha256").unwrap_or("");
            let full = files_root.join(rel);
            if !full.exists() {
                return Err(format!("Missing dependency file in bundle: {}", rel));
            }
            let bytes = fs::read(&full)
                .map_err(|e| format!("Cannot read bundled dependency '{}': {}", rel, e))?;
            let actual_sha = sha256_hex(&bytes);
            if !expected_sha.is_empty() && actual_sha != expected_sha {
                return Err(format!(
                    "Checksum mismatch for bundled dependency '{}': expected {}, found {}",
                    rel, expected_sha, actual_sha
                ));
            }
        }
    }

    let entry_full = files_root.join(&entry_rel);
    if !entry_full.exists() {
        return Err(format!("Missing entry file in bundle: {}", entry_rel));
    }

    let (recorded_code, recorded_loc) = match root_obj.get("causal_failure") {
        Some(JsonVal::Obj(cf)) => {
            let code = json_str(cf, "code").unwrap_or("NK2900").to_string();
            let file = json_str(cf, "file").unwrap_or(&entry_rel);
            let loc = match (json_usize(cf, "line"), json_usize(cf, "column")) {
                (Some(l), Some(c)) => format!("{}:{}:{}", file, l, c),
                (Some(l), None) => format!("{}:{}", file, l),
                _ => file.to_string(),
            };
            (code, loc)
        }
        _ => ("NK2900".to_string(), entry_rel.clone()),
    };

    // Replay strictly pure (no host capabilities, no network, no credentials, no business writes).
    let mut origins = Vec::new();
    let loaded = loader::load_for_report(&entry_full, &mut origins);
    let (replayed_phase, replayed_code, replayed_loc, replayed_error) = match loaded {
        Err(err) => {
            let (code_opt, _) = i18n::classify_static_error(err.phase, &err.message)
                .map(|(c, a)| (Some(c), a))
                .unwrap_or((None, vec![]));
            let code = code_opt.unwrap_or("NK0001").to_string();
            let rel_err_file = err
                .file
                .strip_prefix(&files_root)
                .map(to_posix_rel)
                .unwrap_or_else(|_| entry_rel.clone());
            let loc = if let (Some(src), Some(span)) = (err.source.as_deref(), err.span.as_ref()) {
                let (l, c) = offset_to_line_col(src, span.start);
                format!("{}:{}:{}", rel_err_file, l, c)
            } else {
                rel_err_file
            };
            (err.phase.to_string(), code, loc, err.message)
        }
        Ok((ast, entry_src)) => {
            let mut checker = TypeChecker::new();
            match checker.check_program(&ast) {
                Err(e) => {
                    let code = i18n::classify_static_error("typecheck", &e.message)
                        .map(|(c, _)| c)
                        .unwrap_or("NK1000")
                        .to_string();
                    let (rel_f, line, col) = resolve_span_location(
                        &entry_rel,
                        &entry_src,
                        &files_root,
                        &origins,
                        e.span.start,
                    );
                    let loc = format!("{}:{}:{}", rel_f, line, col);
                    ("typecheck".to_string(), code, loc, e.message)
                }
                Ok(()) => {
                    if command == "check" {
                        return Err(
                            "Replay unexpectedly passed static check without reproducing failure"
                                .into(),
                        );
                    }
                    let mut ir = LoweringContext::new().lower_program(&ast);
                    PerceusPass::transform_module(&mut ir);
                    let compiled = BytecodeCompiler::compile_module(&ir)?;
                    let limits =
                        VmLimits::unified_budget(1_000_000, 16 * 1024 * 1024, Some(100_000));
                    let mut vm = BytecodeVm::new(compiled).with_limits(limits);
                    match vm.execute_function("main", vec![]) {
                        Ok(_) => {
                            return Err(
                                "Replay unexpectedly succeeded without reproducing recorded failure"
                                    .into(),
                            );
                        }
                        Err(rt_err) => {
                            let loc_err = i18n::localize_runtime_error(&rt_err, Lang::En);
                            let top_fn = vm
                                .stack_trace()
                                .last()
                                .cloned()
                                .unwrap_or_else(|| "main".to_string());
                            let rel_loc = format!("{}::{}", entry_rel, top_fn);
                            (
                                "runtime".to_string(),
                                loc_err.code.to_string(),
                                rel_loc,
                                rt_err,
                            )
                        }
                    }
                }
            }
        }
    };

    let classification = classify_failure(&replayed_phase, &replayed_code, &replayed_error);
    let matched = replayed_code == recorded_code
        && (replayed_loc == recorded_loc
            || recorded_loc.starts_with(&replayed_loc)
            || replayed_loc.starts_with(&recorded_loc));

    Ok(ReplayResult {
        matched,
        command,
        backend,
        recorded_code,
        replayed_code,
        recorded_location: recorded_loc,
        replayed_location: replayed_loc,
        classification: classification.as_str().to_string(),
        replayed_error,
    })
}

fn offset_to_line_col(src: &str, offset: usize) -> (usize, usize) {
    let clamped = offset.min(src.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in src.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn resolve_span_location(
    entry_rel: &str,
    entry_src: &str,
    files_root: &Path,
    origins: &[loader::Origin],
    offset: usize,
) -> (String, usize, usize) {
    if offset <= entry_src.len() {
        let (l, c) = offset_to_line_col(entry_src, offset);
        return (entry_rel.to_string(), l, c);
    }
    for (origin_path, origin_src) in origins {
        if offset <= origin_src.len() {
            let rel = origin_path
                .strip_prefix(files_root)
                .map(to_posix_rel)
                .unwrap_or_else(|_| entry_rel.to_string());
            let (l, c) = offset_to_line_col(origin_src, offset);
            return (rel, l, c);
        }
    }
    let (l, c) = offset_to_line_col(entry_src, offset);
    (entry_rel.to_string(), l, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_external_data_vs_vm_invariant() {
        assert_eq!(
            classify_failure("runtime", "NK2401", "División o módulo por cero"),
            FailureClass::ExternalDataError
        );
        assert_eq!(
            classify_failure("runtime", "NK2900", "jdoc_int: wrong type"),
            FailureClass::ExternalDataError
        );
        assert_eq!(
            classify_failure("runtime", "NK2202", "CUOTA DE MEMORIA VM EXCEDIDA: ..."),
            FailureClass::BudgetOrCapability
        );
        assert_eq!(
            classify_failure("runtime", "NK2900", "Underflow de pila en ADD"),
            FailureClass::VmInvariant
        );
    }

    #[test]
    fn shareable_redaction_strips_paths_quotes_and_tokens() {
        let raw = "Error at /tmp/secret_tenant_99/app.nk:12:4: Authorization: Bearer sk-live-secret999 token=MY_CANARY_TOK \"SECRET_LITERAL_123\" postgres://admin:hunter2@db.internal/prod";
        let scrubbed = redact_shareable_text(raw, None);
        assert!(
            !scrubbed.contains("secret_tenant_99"),
            "scrubbed={scrubbed}"
        );
        assert!(
            !scrubbed.contains("sk-live-secret999"),
            "scrubbed={scrubbed}"
        );
        assert!(!scrubbed.contains("MY_CANARY_TOK"), "scrubbed={scrubbed}");
        assert!(
            !scrubbed.contains("SECRET_LITERAL_123"),
            "scrubbed={scrubbed}"
        );
        assert!(!scrubbed.contains("hunter2"), "scrubbed={scrubbed}");
        assert!(
            scrubbed.contains("<redacted_path>:12:4"),
            "scrubbed={scrubbed}"
        );
    }
}
