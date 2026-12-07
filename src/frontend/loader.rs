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
    let policy = ProjectPolicy::load_for_entry(entry_path).map_err(|msg| LoadError {
        file: entry_path.to_path_buf(),
        phase: "pkg_policy",
        message: msg,
        source: None,
        span: None,
    })?;

    load_with_optional_policy(entry_path, policy.as_ref())
}

/// Carga un archivo `.nk` y sus imports internos sin evaluar una política externa (usado por `pkg sign`/`verify`).
pub fn load_program_raw_no_policy(entry_path: &Path) -> Result<(Program, String), LoadError> {
    load_with_optional_policy(entry_path, None)
}

fn load_with_optional_policy(
    entry_path: &Path,
    policy: Option<&ProjectPolicy>,
) -> Result<(Program, String), LoadError> {
    let mut loaded = HashSet::new();
    let mut in_progress = HashSet::new();
    let mut merged_decls: Vec<Spanned<TopLevelDecl>> = Vec::new();

    let entry_source = load_recursive(
        entry_path,
        policy,
        true,
        &mut loaded,
        &mut in_progress,
        &mut merged_decls,
    )?;

    Ok((
        Program {
            declarations: merged_decls,
        },
        entry_source,
    ))
}

fn load_recursive(
    path: &Path,
    policy: Option<&ProjectPolicy>,
    is_root: bool,
    loaded: &mut HashSet<PathBuf>,
    in_progress: &mut HashSet<PathBuf>,
    merged_decls: &mut Vec<Spanned<TopLevelDecl>>,
) -> Result<String, LoadError> {
    let canonical = fs::canonicalize(path).map_err(|err| LoadError {
        file: path.to_path_buf(),
        phase: "io",
        message: format!("No se pudo abrir '{}': {}", path.display(), err),
        source: None,
        span: None,
    })?;

    if !is_root {
        if let Some(pol) = policy {
            pol.audit_imported_file(&canonical).map_err(|msg| LoadError {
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

    let source = fs::read_to_string(&canonical).map_err(|err| LoadError {
        file: path.to_path_buf(),
        phase: "io",
        message: format!("Error leyendo '{}': {}", path.display(), err),
        source: None,
        span: None,
    })?;

    let tokens = lexer::tokenize(&source).map_err(|(msg, span)| LoadError {
        file: path.to_path_buf(),
        phase: "lex",
        message: msg,
        source: Some(source.clone()),
        span: Some(span),
    })?;

    let ast = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|err| LoadError {
            file: path.to_path_buf(),
            phase: "parse",
            message: err.message,
            source: Some(source.clone()),
            span: Some(err.span),
        })?;

    let base_dir = canonical.parent().unwrap_or_else(|| Path::new("."));

    for decl in ast.declarations {
        match decl.node {
            TopLevelDecl::Import(rel_path) => {
                let target = resolve_import_target(base_dir, &rel_path);
                let _ = load_recursive(&target, policy, false, loaded, in_progress, merged_decls)?;
            }
            other => {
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

fn resolve_import_target(base_dir: &Path, rel_path: &str) -> PathBuf {
    let normalized = if rel_path.ends_with(".nk") {
        rel_path.to_string()
    } else {
        format!("{}.nk", rel_path)
    };
    if normalized.starts_with("std/") {
        if let Ok(cwd) = std::env::current_dir() {
            let p = cwd.join(&normalized);
            if p.exists() {
                return p;
            }
        }
        let manifest_p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(&normalized);
        if manifest_p.exists() {
            return manifest_p;
        }
    }
    base_dir.join(rel_path)
}
