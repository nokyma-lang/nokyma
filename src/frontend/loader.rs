use crate::frontend::ast::{Program, Span, Spanned, TopLevelDecl};
use crate::frontend::{lexer, parser};
use crate::pkg::policy::ProjectPolicy;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct LoadError {
    pub file: PathBuf,
    pub phase: &'static str,
    pub message: String,
    pub source: Option<String>,
    pub span: Option<Span>,
}

/// Carga un programa `.nk` aplicando automáticamente `nokyma.policy.json` (si existe junto a `entry_path`)
/// para verificar firmas Ed25519/HMAC, hash canónico AST y techo de capacidades en cada `import` externo.
pub fn load_program_from_file(entry_path: &Path) -> Result<(Program, String), LoadError> {
    load_with_overlay(entry_path, None)
}

/// Only the entry point is editable. Imports still go through normal path and
/// package-policy checks. Remember their bytes across repair iterations.
pub(crate) struct Overlay<'a> {
    pub entry: &'a str,
    pub dependencies: &'a mut std::collections::BTreeMap<PathBuf, String>,
}

pub(crate) fn load_with_overlay(
    entry_path: &Path,
    overlay: Option<&mut Overlay<'_>>,
) -> Result<(Program, String), LoadError> {
    load_with_origins(entry_path, overlay, None)
}

pub type Origin = (PathBuf, std::sync::Arc<str>);

/// One origin per merged declaration, including aliased and embedded modules.
pub fn load_for_report(
    entry: &Path,
    origins: &mut Vec<Origin>,
) -> Result<(Program, String), LoadError> {
    origins.clear();
    load_with_origins(entry, None, Some(origins))
}

fn load_with_origins(
    entry_path: &Path,
    overlay: Option<&mut Overlay<'_>>,
    origins: Option<&mut Vec<Origin>>,
) -> Result<(Program, String), LoadError> {
    let policy = ProjectPolicy::load_for_entry(entry_path).map_err(|msg| LoadError {
        file: entry_path.to_path_buf(),
        phase: "pkg_policy",
        message: msg,
        source: None,
        span: None,
    })?;

    load_with_optional_policy(entry_path, policy.as_ref(), overlay, origins)
}

/// Carga un archivo `.nk` y sus imports internos sin evaluar una política externa (usado por `pkg sign`/`verify`).
pub fn load_program_raw_no_policy(entry_path: &Path) -> Result<(Program, String), LoadError> {
    load_with_optional_policy(entry_path, None, None, None)
}

/// Loads an inline Nokyma source snippet, resolving `import "std/..."` (from disk `std/` roots
/// or embedded `EMBEDDED_STD_MODULES`) while rejecting non-`std/` filesystem imports.
pub fn load_program_from_source(source: &str, label: &str) -> Result<Program, LoadError> {
    inline_with_overlay(source, label, None)
}

pub(crate) fn inline_with_overlay(
    source: &str,
    label: &str,
    mut overlay: Option<&mut Overlay<'_>>,
) -> Result<Program, LoadError> {
    let label_path = PathBuf::from(label);
    let tokens = lexer::tokenize(source).map_err(|(msg, span)| LoadError {
        file: label_path.clone(),
        phase: "lex",
        message: msg,
        source: Some(source.to_string()),
        span: Some(span),
    })?;
    let ast = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|err| LoadError {
            file: label_path.clone(),
            phase: "parse",
            message: err.message,
            source: Some(source.to_string()),
            span: Some(err.span),
        })?;

    let std_roots = find_std_roots();
    let mut loaded: HashSet<PathBuf> = HashSet::new();
    let mut in_progress: HashSet<PathBuf> = HashSet::new();
    let mut merged_decls: Vec<Spanned<TopLevelDecl>> = Vec::new();

    for decl in ast.declarations {
        match decl.node {
            TopLevelDecl::Import(raw_import) => {
                let (rel_path, alias_opt) = match raw_import.split_once(" as ") {
                    Some((p, a)) => (p.trim(), Some(a.trim())),
                    None => (raw_import.as_str(), None),
                };
                if rel_path.is_empty()
                    || rel_path.contains('\0')
                    || rel_path.starts_with('/')
                    || rel_path.starts_with('\\')
                    || Path::new(rel_path).is_absolute()
                {
                    return Err(LoadError {
                        file: PathBuf::from(rel_path),
                        phase: "module",
                        message: format!(
                            "Absolute or malformed import path '{}' is forbidden",
                            rel_path
                        ),
                        source: Some(source.to_string()),
                        span: Some(decl.span),
                    });
                }
                let normalized = if rel_path.ends_with(".nk") {
                    rel_path.to_string()
                } else {
                    format!("{}.nk", rel_path)
                };
                let Some(std_sub) = normalized.strip_prefix("std/") else {
                    return Err(LoadError {
                        file: PathBuf::from(rel_path),
                        phase: "module",
                        message: format!(
                            "Import path '{}' escapes project root and is forbidden",
                            rel_path
                        ),
                        source: Some(source.to_string()),
                        span: Some(decl.span),
                    });
                };
                if Path::new(std_sub).components().any(|c| {
                    matches!(
                        c,
                        std::path::Component::ParentDir
                            | std::path::Component::RootDir
                            | std::path::Component::Prefix(_)
                    )
                }) {
                    return Err(LoadError {
                        file: PathBuf::from(rel_path),
                        phase: "module",
                        message: format!("Invalid std/ import path '{}'", rel_path),
                        source: Some(source.to_string()),
                        span: Some(decl.span),
                    });
                }

                let disk_candidate = std_roots
                    .iter()
                    .map(|r| r.join(std_sub))
                    .find(|c| c.exists());

                if let Some(target) = disk_candidate {
                    let project_root = target.parent().unwrap_or_else(|| Path::new("."));
                    if let Some(alias) = alias_opt {
                        let mut sub_decls = Vec::new();
                        let mut sub_loaded = HashSet::new();
                        let _ = load_recursive(
                            &target,
                            project_root,
                            &std_roots,
                            None,
                            false,
                            &mut sub_loaded,
                            &mut in_progress,
                            &mut sub_decls,
                            overlay.as_deref_mut(),
                            None,
                        )?;
                        for mut sd in sub_decls {
                            mangle_aliased_decl(&mut sd.node, alias);
                            merged_decls.push(sd);
                        }
                    } else {
                        let _ = load_recursive(
                            &target,
                            project_root,
                            &std_roots,
                            None,
                            false,
                            &mut loaded,
                            &mut in_progress,
                            &mut merged_decls,
                            overlay.as_deref_mut(),
                            None,
                        )?;
                    }
                } else if let Some(emb_src) = embedded_std_module(std_sub) {
                    let virt_key = PathBuf::from(format!("__embedded_std__/{}", std_sub));
                    if alias_opt.is_none() && loaded.contains(&virt_key) {
                        continue;
                    }
                    let emb_tokens = lexer::tokenize(emb_src).map_err(|(msg, span)| LoadError {
                        file: virt_key.clone(),
                        phase: "lex",
                        message: msg,
                        source: Some(emb_src.to_string()),
                        span: Some(span),
                    })?;
                    let emb_ast = parser::Parser::new(offset_tokens(
                        emb_tokens,
                        overlay.as_ref().map_or(0, |v| v.entry.len() + 1),
                    ))
                    .parse_program()
                    .map_err(|err| LoadError {
                        file: virt_key.clone(),
                        phase: "parse",
                        message: err.message,
                        source: Some(emb_src.to_string()),
                        span: Some(err.span),
                    })?;
                    for mut sd in emb_ast.declarations {
                        if matches!(sd.node, TopLevelDecl::Test(_)) {
                            continue;
                        }
                        if let Some(alias) = alias_opt {
                            mangle_aliased_decl(&mut sd.node, alias);
                        }
                        merged_decls.push(sd);
                    }
                    if alias_opt.is_none() {
                        loaded.insert(virt_key);
                    }
                } else {
                    return Err(LoadError {
                        file: PathBuf::from(rel_path),
                        phase: "module",
                        message: format!("No se encontró el módulo estándar '{}'", rel_path),
                        source: Some(source.to_string()),
                        span: Some(decl.span),
                    });
                }
            }
            other => merged_decls.push(Spanned {
                node: other,
                span: decl.span,
            }),
        }
    }

    Ok(Program {
        declarations: merged_decls,
    })
}

fn mangle_aliased_decl(decl: &mut TopLevelDecl, alias: &str) {
    match decl {
        TopLevelDecl::Fn(f) => {
            f.name = crate::semantic::typecheck::interfaces::mangle_method_name(alias, &f.name);
        }
        TopLevelDecl::Task(t) => {
            t.name = crate::semantic::typecheck::interfaces::mangle_method_name(alias, &t.name);
        }
        _ => {}
    }
}

fn find_project_root(entry_canonical: &Path) -> PathBuf {
    let entry_dir = entry_canonical
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let mut cur = entry_dir.as_path();
    for _ in 0..8 {
        if cur.join("nokyma.toml").is_file() || cur.join("nokyma.policy.json").is_file() {
            return cur.to_path_buf();
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => break,
        }
    }
    entry_dir
}

fn find_std_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(cwd) = std::env::current_dir()
        && let Ok(c) = fs::canonicalize(cwd.join("std"))
    {
        roots.push(c);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && let Ok(c) = fs::canonicalize(dir.join("std"))
        && !roots.contains(&c)
    {
        roots.push(c);
    }
    if let Ok(c) = fs::canonicalize(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("std"))
        && !roots.contains(&c)
    {
        roots.push(c);
    }
    roots
}

/// Canonical sorted list of embedded self-hosted `std/*.nk` modules.
pub const EMBEDDED_STD_MODULES: &[&str] = &[
    "std/a2a.nk",
    "std/auth.nk",
    "std/collections.nk",
    "std/concurrency.nk",
    "std/context.nk",
    "std/http_client.nk",
    "std/http_middleware.nk",
    "std/http_router.nk",
    "std/mcp.nk",
    "std/observability.nk",
    "std/option.nk",
    "std/resp.nk",
    "std/result.nk",
    "std/session.nk",
    "std/validation.nk",
];

/// Embedded self-hosted `std/*.nk` modules so standalone `nokymac` binaries
/// resolve `import "std/..."` anywhere without requiring a sibling `std/` folder.
pub fn embedded_std_module(std_sub: &str) -> Option<&'static str> {
    match std_sub {
        "a2a.nk" => Some(include_str!("../../std/a2a.nk")),
        "auth.nk" => Some(include_str!("../../std/auth.nk")),
        "collections.nk" => Some(include_str!("../../std/collections.nk")),
        "concurrency.nk" => Some(include_str!("../../std/concurrency.nk")),
        "context.nk" => Some(include_str!("../../std/context.nk")),
        "http_client.nk" => Some(include_str!("../../std/http_client.nk")),
        "http_middleware.nk" => Some(include_str!("../../std/http_middleware.nk")),
        "http_router.nk" => Some(include_str!("../../std/http_router.nk")),
        "mcp.nk" => Some(include_str!("../../std/mcp.nk")),
        "observability.nk" => Some(include_str!("../../std/observability.nk")),
        "option.nk" => Some(include_str!("../../std/option.nk")),
        "resp.nk" => Some(include_str!("../../std/resp.nk")),
        "result.nk" => Some(include_str!("../../std/result.nk")),
        "session.nk" => Some(include_str!("../../std/session.nk")),
        "validation.nk" => Some(include_str!("../../std/validation.nk")),
        _ => None,
    }
}

fn load_with_optional_policy(
    entry_path: &Path,
    policy: Option<&ProjectPolicy>,
    overlay: Option<&mut Overlay<'_>>,
    origins: Option<&mut Vec<Origin>>,
) -> Result<(Program, String), LoadError> {
    let entry_canonical = fs::canonicalize(entry_path).map_err(|err| LoadError {
        file: entry_path.to_path_buf(),
        phase: "io",
        message: format!("Could not open '{}': {}", entry_path.display(), err),
        source: None,
        span: None,
    })?;
    let project_root = find_project_root(&entry_canonical);
    let std_roots = find_std_roots();

    let mut loaded = HashSet::new();
    let mut in_progress = HashSet::new();
    let mut merged_decls: Vec<Spanned<TopLevelDecl>> = Vec::new();

    let entry_source = load_recursive(
        &entry_canonical,
        &project_root,
        &std_roots,
        policy,
        true,
        &mut loaded,
        &mut in_progress,
        &mut merged_decls,
        overlay,
        origins,
    )?;

    Ok((
        Program {
            declarations: merged_decls,
        },
        entry_source,
    ))
}

#[allow(clippy::too_many_arguments)]
fn load_recursive(
    path: &Path,
    project_root: &Path,
    std_roots: &[PathBuf],
    policy: Option<&ProjectPolicy>,
    is_root: bool,
    loaded: &mut HashSet<PathBuf>,
    in_progress: &mut HashSet<PathBuf>,
    merged_decls: &mut Vec<Spanned<TopLevelDecl>>,
    mut overlay: Option<&mut Overlay<'_>>,
    mut origins: Option<&mut Vec<Origin>>,
) -> Result<String, LoadError> {
    let canonical = fs::canonicalize(path).map_err(|err| {
        let p_str = path.to_string_lossy();
        let hint = if p_str.ends_with("std/map.nk")
            || p_str.ends_with("std/list.nk")
            || p_str.ends_with("std/string.nk")
            || p_str.ends_with("std/math.nk")
        {
            " (Hint: Map, List, String, and Math operations such as map_new, map_set, map_get, len are built-in primitives and do not require an import.)"
        } else {
            ""
        };
        LoadError {
            file: path.to_path_buf(),
            phase: "io",
            message: format!("Could not open '{}': {}{}", path.display(), err, hint),
            source: None,
            span: None,
        }
    })?;

    if !is_root {
        if !is_allowed_import_path(&canonical, project_root, std_roots, policy) {
            return Err(LoadError {
                file: path.to_path_buf(),
                phase: "module",
                message: format!(
                    "Import path '{}' escapes project root and is forbidden",
                    path.display()
                ),
                source: None,
                span: None,
            });
        }
        if canonical.extension().and_then(|e| e.to_str()) != Some("nk") {
            return Err(LoadError {
                file: path.to_path_buf(),
                phase: "module",
                message: format!(
                    "Import target '{}' must be a '.nk' Nokyma source file",
                    path.display()
                ),
                source: None,
                span: None,
            });
        }
        if let Some(pol) = policy {
            pol.audit_imported_file(&canonical)
                .map_err(|msg| LoadError {
                    file: path.to_path_buf(),
                    phase: "pkg_policy",
                    message: msg,
                    source: None,
                    span: None,
                })?;
        }
    }

    if in_progress.contains(&canonical) {
        return Err(LoadError {
            file: path.to_path_buf(),
            phase: "module",
            message: format!(
                "Ciclo de importación detectado al incluir '{}'",
                path.display()
            ),
            source: None,
            span: None,
        });
    }

    if loaded.contains(&canonical) {
        return fs::read_to_string(&canonical).map_err(|err| LoadError {
            file: path.to_path_buf(),
            phase: "io",
            message: format!("Error leyendo '{}': {}", path.display(), err),
            source: None,
            span: None,
        });
    }

    in_progress.insert(canonical.clone());

    let source = if let Some(view) = overlay.as_ref().filter(|_| is_root) {
        view.entry.to_owned()
    } else {
        let text = fs::read_to_string(&canonical).map_err(|err| LoadError {
            file: path.to_path_buf(),
            phase: "io",
            message: err.to_string(),
            source: None,
            span: None,
        })?;
        if let Some(view) = overlay.as_mut() {
            let previous = view
                .dependencies
                .entry(canonical.clone())
                .or_insert_with(|| text.clone());
            if *previous != text {
                return Err(LoadError {
                    file: canonical,
                    phase: "stale",
                    message: "Dependency changed during repair".into(),
                    source: None,
                    span: None,
                });
            }
        }
        text
    };
    // Imported type errors must never index the entry's source buffer.
    let base = overlay
        .as_ref()
        .filter(|_| !is_root)
        .map_or(0, |v| v.entry.len() + 1);
    let tokens = lexer::tokenize(&source).map_err(|(msg, span)| LoadError {
        file: path.to_path_buf(),
        phase: "lex",
        message: msg,
        source: Some(source.clone()),
        span: Some(span),
    })?;

    let ast = parser::Parser::new(offset_tokens(tokens, base))
        .parse_program()
        .map_err(|err| LoadError {
            file: path.to_path_buf(),
            phase: "parse",
            message: err.message,
            source: Some(source.clone()),
            span: Some(err.span),
        })?;

    let base_dir = canonical.parent().unwrap_or_else(|| Path::new("."));

    let snapshot = origins
        .as_ref()
        .map(|_| std::sync::Arc::<str>::from(source.as_str()));
    for decl in ast.declarations {
        match decl.node {
            TopLevelDecl::Import(raw_import) => {
                let (rel_path, alias_opt) = match raw_import.split_once(" as ") {
                    Some((p, a)) => (p.trim(), Some(a.trim())),
                    None => (raw_import.as_str(), None),
                };
                let normalized_std = if rel_path.ends_with(".nk") {
                    rel_path.to_string()
                } else {
                    format!("{}.nk", rel_path)
                };
                let embedded_fallback = normalized_std.strip_prefix("std/").and_then(|sub| {
                    if std_roots.iter().any(|r| r.join(sub).exists()) {
                        None
                    } else {
                        embedded_std_module(sub).map(|src| (sub.to_string(), src))
                    }
                });

                if let Some((std_sub, src)) = embedded_fallback {
                    let virt_key = PathBuf::from(format!("__embedded_std__/{}", std_sub));
                    if alias_opt.is_none() && loaded.contains(&virt_key) {
                        continue;
                    }
                    let emb_tokens = lexer::tokenize(src).map_err(|(msg, span)| LoadError {
                        file: virt_key.clone(),
                        phase: "lex",
                        message: msg,
                        source: Some(src.to_string()),
                        span: Some(span),
                    })?;
                    let emb_ast = parser::Parser::new(offset_tokens(
                        emb_tokens,
                        overlay.as_ref().map_or(0, |v| v.entry.len() + 1),
                    ))
                    .parse_program()
                    .map_err(|err| LoadError {
                        file: virt_key.clone(),
                        phase: "parse",
                        message: err.message,
                        source: Some(src.to_string()),
                        span: Some(err.span),
                    })?;
                    let embedded = origins.as_ref().map(|_| std::sync::Arc::<str>::from(src));
                    for mut sd in emb_ast.declarations {
                        if matches!(sd.node, TopLevelDecl::Test(_)) {
                            continue;
                        }
                        if let Some(alias) = alias_opt {
                            match &mut sd.node {
                                TopLevelDecl::Fn(f) => {
                                    f.name =
                                        crate::semantic::typecheck::interfaces::mangle_method_name(
                                            alias, &f.name,
                                        );
                                }
                                TopLevelDecl::Task(t) => {
                                    t.name =
                                        crate::semantic::typecheck::interfaces::mangle_method_name(
                                            alias, &t.name,
                                        );
                                }
                                _ => {}
                            }
                        }
                        if let (Some(map), Some(text)) = (&mut origins, &embedded) {
                            map.push((virt_key.clone(), text.clone()));
                        }
                        merged_decls.push(sd);
                    }
                    if alias_opt.is_none() {
                        loaded.insert(virt_key);
                    }
                    continue;
                }

                let target =
                    resolve_import_target(base_dir, rel_path, project_root, std_roots, policy)?;
                if let Some(alias) = alias_opt {
                    let mut sub_decls = Vec::new();
                    let mut sub_loaded = HashSet::new();
                    let _ = load_recursive(
                        &target,
                        project_root,
                        std_roots,
                        policy,
                        false,
                        &mut sub_loaded,
                        in_progress,
                        &mut sub_decls,
                        overlay.as_deref_mut(),
                        origins.as_deref_mut(),
                    )?;
                    for mut sd in sub_decls {
                        match &mut sd.node {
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
                        merged_decls.push(sd);
                    }
                } else {
                    let _ = load_recursive(
                        &target,
                        project_root,
                        std_roots,
                        policy,
                        false,
                        loaded,
                        in_progress,
                        merged_decls,
                        overlay.as_deref_mut(),
                        origins.as_deref_mut(),
                    )?;
                }
            }
            TopLevelDecl::Test(_) if !is_root => {
                // Phase 15.1: Never re-run `test "..."` blocks from imported library modules.
            }
            other => {
                if let (Some(map), Some(text)) = (&mut origins, &snapshot) {
                    map.push((canonical.clone(), text.clone()));
                }
                merged_decls.push(Spanned {
                    node: other,
                    span: decl.span,
                });
            }
        }
    }

    in_progress.remove(&canonical);
    loaded.insert(canonical);
    Ok(source)
}

fn is_allowed_import_path(
    canonical: &Path,
    project_root: &Path,
    std_roots: &[PathBuf],
    policy: Option<&ProjectPolicy>,
) -> bool {
    if canonical.starts_with(project_root) {
        return true;
    }
    if std_roots.iter().any(|r| canonical.starts_with(r)) {
        return true;
    }
    if let Some(pol) = policy
        && pol
            .dependencies
            .keys()
            .any(|dep_dir| canonical.starts_with(dep_dir))
    {
        return true;
    }
    false
}

fn resolve_import_target(
    base_dir: &Path,
    rel_path: &str,
    project_root: &Path,
    std_roots: &[PathBuf],
    policy: Option<&ProjectPolicy>,
) -> Result<PathBuf, LoadError> {
    if rel_path.is_empty()
        || rel_path.contains('\0')
        || rel_path.starts_with('/')
        || rel_path.starts_with('\\')
        || Path::new(rel_path).is_absolute()
    {
        return Err(LoadError {
            file: PathBuf::from(rel_path),
            phase: "module",
            message: format!(
                "Absolute or malformed import path '{}' is forbidden",
                rel_path
            ),
            source: None,
            span: None,
        });
    }

    let normalized = if rel_path.ends_with(".nk") {
        rel_path.to_string()
    } else {
        format!("{}.nk", rel_path)
    };

    if let Some(std_sub) = normalized.strip_prefix("std/") {
        if Path::new(std_sub).components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        }) {
            return Err(LoadError {
                file: PathBuf::from(rel_path),
                phase: "module",
                message: format!("Invalid std/ import path '{}'", rel_path),
                source: None,
                span: None,
            });
        }
        for root in std_roots {
            let candidate = root.join(std_sub);
            if candidate.exists() {
                return Ok(candidate);
            }
        }
    }

    let candidate = base_dir.join(rel_path);
    if let Ok(canon) = fs::canonicalize(&candidate) {
        if !is_allowed_import_path(&canon, project_root, std_roots, policy) {
            return Err(LoadError {
                file: PathBuf::from(rel_path),
                phase: "module",
                message: format!(
                    "Import path '{}' escapes project root and is forbidden",
                    rel_path
                ),
                source: None,
                span: None,
            });
        }
    } else if Path::new(rel_path)
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        // Even if the target does not exist, reject traversal escaping project_root / policy deps
        let joined = base_dir.join(rel_path);
        let mut depth_above_root = false;
        let mut norm = PathBuf::new();
        for comp in joined.components() {
            match comp {
                std::path::Component::ParentDir => {
                    if !norm.pop() {
                        depth_above_root = true;
                    }
                }
                std::path::Component::CurDir => {}
                other => norm.push(other),
            }
        }
        if depth_above_root || !is_allowed_import_path(&norm, project_root, std_roots, policy) {
            return Err(LoadError {
                file: PathBuf::from(rel_path),
                phase: "module",
                message: format!(
                    "Import path '{}' escapes project root and is forbidden",
                    rel_path
                ),
                source: None,
                span: None,
            });
        }
    }

    Ok(candidate)
}

fn offset_tokens(mut tokens: Vec<lexer::SpannedToken>, base: usize) -> Vec<lexer::SpannedToken> {
    if base != 0 {
        for t in &mut tokens {
            t.span.start += base;
            t.span.end += base;
        }
    }
    tokens
}
