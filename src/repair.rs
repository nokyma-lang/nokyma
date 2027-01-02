//! Single-file repairs shared by check, MCP and LSP. Edits always address
//! the original UTF-8 snapshot, even after several compiler passes.
use crate::codegen::{BackendTarget, check_backend_compatibility};
use crate::diagnostics::{Diagnostic, SuggestedFix, apply_suggested_fix};
use crate::frontend::{ast::Program, loader};
use crate::i18n::{self, Lang};
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::escape_json_str as quote;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

type Failure = Box<Diagnostic>;
type Outcome<T> = Result<T, Failure>;

fn error(file: &str, msg: impl ToString) -> Failure {
    Box::new(Diagnostic::error(
        "repair",
        file,
        msg.to_string(),
        None,
        None,
    ))
}

fn digest(source: &str) -> String {
    use std::fmt::Write;
    let mut hash = String::with_capacity(64);
    for b in nokyma_sec::crypto::sha256_bytes(source.as_bytes()) {
        write!(hash, "{b:02x}").unwrap();
    }
    hash
}

#[derive(Debug)]
pub struct Plan {
    file: String,
    sha256: String,
    pub(crate) patched: String,
    pub(crate) edits: Vec<SuggestedFix>,
    pub(crate) first: Option<Diagnostic>,
}

pub(crate) fn edit_json(e: &SuggestedFix) -> String {
    format!(
        r#"{{"span":[{},{}],"replacement":{},"title":{},"applicability":{}}}"#,
        e.span.start,
        e.span.end,
        quote(&e.replacement),
        quote(&e.title),
        quote(e.applicability)
    )
}

impl Plan {
    pub fn edits(&self) -> &[SuggestedFix] {
        &self.edits
    }

    pub(crate) fn matches_request(
        &self,
        explicit: Option<&(std::ops::Range<usize>, &String)>,
    ) -> bool {
        explicit.is_none_or(|(span, replacement)| {
            matches!(self.edits.as_slice(), [e] if &e.span == span && &e.replacement == *replacement)
        })
    }

    pub fn json(&self, written: bool) -> String {
        let edits = self.edits.iter().map(edit_json).collect::<Vec<_>>();
        format!(
            r#"{{"ok":true,"file":{},"source_sha256":"{}","result_sha256":"{}","written":{},"edits":[{}]}}"#,
            quote(&self.file),
            self.sha256,
            digest(&self.patched),
            written,
            edits.join(",")
        )
    }
    pub fn summary(&self, written: bool) -> String {
        let mut lines = vec![format!(
            "{} · {} edit(s) · written={written} · source_sha256={}",
            self.file,
            self.edits.len(),
            self.sha256
        )];
        for e in &self.edits {
            lines.push(format!(
                "  {:?} -> {:?} ({})",
                e.span, e.replacement, e.title
            ));
        }
        lines.join("\n")
    }

    // Undo earlier coordinate shifts. A fix touching text introduced by a
    // previous pass cannot be safely expressed as an independent edit.
    fn push(&mut self, mut fix: SuggestedFix) -> Outcome<()> {
        if fix.applicability != "machine_applicable" {
            return Err(error(&self.file, "Unsafe suggestion"));
        }
        let patched = apply_suggested_fix(&self.patched, &fix)
            .filter(|s| s != &self.patched)
            .ok_or_else(|| error(&self.file, "Invalid or ineffective repair"))?;
        for prior in &self.edits {
            let start = prior.span.start;
            let end = start + prior.replacement.len();
            if fix.span.end <= start && fix.span.start < start {
                break;
            }
            if fix.span.start < end || (fix.span.start == start && end == start) {
                return Err(error(&self.file, "Overlapping repairs"));
            }
            fix.span =
                (fix.span.start - end + prior.span.end)..(fix.span.end - end + prior.span.end);
        }
        let index = self
            .edits
            .partition_point(|f| f.span.start < fix.span.start);
        self.edits.insert(index, fix);
        self.patched = patched;
        Ok(())
    }
}

pub(crate) fn check_program(
    file: &str,
    src: &str,
    program: &Program,
    lang: Lang,
    target: Option<BackendTarget>,
) -> Outcome<()> {
    // A flat import can silently shadow another declaration in the type environment.
    use crate::frontend::ast::TopLevelDecl::*;
    let mut names = std::collections::BTreeSet::new();
    for decl in &program.declarations {
        let key = match &decl.node {
            Fn(d) => ("callable", &d.name),
            Task(d) => ("callable", &d.name),
            Struct(d) => ("type", &d.name),
            Type(d) => ("type", &d.name),
            Interface(d) => ("type", &d.name),
            _ => continue,
        };
        if !names.insert(key) {
            return Err(error(file, format!("Ambiguous {} '{}'", key.0, key.1)));
        }
    }
    if let Err(e) = TypeChecker::new().check_program(program) {
        if src.get(e.span.clone()).is_none() {
            return Err(error(
                file,
                format!("Error outside editable source: {}", e.message),
            ));
        }
        let (code, args) = i18n::classify_static_error("typecheck", &e.message)
            .map(|(c, a)| (Some(c), a))
            .unwrap_or_default();
        return Err(Box::new(Diagnostic::error_localized(
            "typecheck",
            file,
            code,
            &args,
            e.message,
            None,
            lang,
            Some(src),
            Some(&e.span),
        )));
    }
    if let Some(target) = target {
        let mut ir = crate::ir::lower::LoweringContext::new().lower_program(program);
        crate::ir::perceus::PerceusPass::transform_module(&mut ir);
        if let Err(e) = check_backend_compatibility(target, &ir) {
            return Err(Box::new(Diagnostic::error_localized(
                "backend",
                file,
                Some(e.code),
                &[e.backend.to_string(), e.item],
                e.message,
                None,
                lang,
                None,
                None,
            )));
        }
    }
    Ok(())
}

pub(crate) fn preview(
    file: &str,
    source: &str,
    expected: Option<&str>,
    mut check: impl FnMut(&str) -> Outcome<()>,
) -> Outcome<Plan> {
    let sha256 = digest(source);
    if expected.is_some_and(|s| s != sha256) {
        return Err(error(file, "Stale source hash"));
    }
    let mut plan = Plan {
        file: file.into(),
        sha256,
        patched: source.into(),
        edits: vec![],
        first: None,
    };
    while let Err(diag) = check(&plan.patched) {
        let Some(fix) = diag
            .suggested_fix
            .as_ref()
            .filter(|f| f.applicability == "machine_applicable" && diag.file == file)
        else {
            return Err(diag);
        };
        if plan.edits.len() >= 16 {
            return Err(error(file, "Repair iteration limit exceeded"));
        }
        plan.push(fix.clone())?;
        if plan.first.is_none() {
            plan.first = Some(*diag);
        }
    }
    let mut replay = source.to_owned();
    for edit in plan.edits.iter().rev() {
        replay = apply_suggested_fix(&replay, edit)
            .ok_or_else(|| error(file, "Invalid original range"))?;
    }
    if replay != plan.patched {
        return Err(error(file, "Ambiguous repair coordinates"));
    }
    Ok(plan)
}

fn load_error(e: loader::LoadError, file: &str, src: &str, lang: Lang) -> Failure {
    if !matches!(e.phase, "lex" | "parse")
        || e.file != Path::new(file)
        || e.source.as_deref() != Some(src)
    {
        return error(&e.file.to_string_lossy(), e.message);
    }
    let (code, args) = i18n::classify_static_error(e.phase, &e.message)
        .map(|(c, a)| (Some(c), a))
        .unwrap_or_default();
    Box::new(Diagnostic::error_localized(
        e.phase,
        file,
        code,
        &args,
        e.message,
        None,
        lang,
        Some(src),
        e.span.as_ref(),
    ))
}

pub(crate) fn inline(source: &str, expected: Option<&str>, lang: Lang) -> Outcome<Plan> {
    let file = "<inline.nk>";
    let mut dependencies = BTreeMap::new();
    preview(file, source, expected, |src| {
        let mut view = loader::Overlay {
            entry: src,
            dependencies: &mut dependencies,
        };
        let program = loader::inline_with_overlay(src, file, Some(&mut view))
            .map_err(|e| load_error(e, file, src, lang))?;
        check_program(file, src, &program, lang, None)
    })
}

/// The normal loader still checks imports and package policy. Only source
/// bytes for the entry are overlaid, never a temporary project on disk.
pub fn file_plan(
    path: &Path,
    expected: Option<&str>,
    lang: Lang,
    target: Option<BackendTarget>,
    write: bool,
) -> Outcome<(Plan, bool)> {
    file_plan_checked(path, expected, lang, target, write, None)
}
pub(crate) fn file_plan_checked(
    path: &Path,
    expected: Option<&str>,
    lang: Lang,
    target: Option<BackendTarget>,
    write: bool,
    explicit: Option<&(std::ops::Range<usize>, &String)>,
) -> Outcome<(Plan, bool)> {
    let label = path.to_string_lossy();
    let io = |e: std::io::Error| error(&label, e);
    let meta = fs::symlink_metadata(path).map_err(io)?;
    if !meta.is_file() {
        return Err(error(&label, "Expected a regular file, not a symlink"));
    }
    let canonical = path.canonicalize().map_err(io)?;
    let file = canonical
        .to_str()
        .ok_or_else(|| error(&label, "Non-UTF8 file path"))?;
    let original = fs::read_to_string(&canonical).map_err(io)?;
    let mut deps = BTreeMap::new();
    let mut check = |src: &str| {
        let mut view = loader::Overlay {
            entry: src,
            dependencies: &mut deps,
        };
        let (program, _) = loader::load_with_overlay(&canonical, Some(&mut view))
            .map_err(|e| load_error(e, file, src, lang))?;
        check_program(file, src, &program, lang, target)
    };
    let plan = preview(file, &original, expected, &mut check)?;
    if !plan.matches_request(explicit) {
        return Err(error(
            file,
            "Explicit edit does not match the current machine-applicable fix",
        ));
    }
    let written = write && !plan.edits.is_empty();
    if written {
        replace(&canonical, &original, &plan.patched, || {
            check(&plan.patched)
        })?;
    }
    Ok((plan, written))
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Serialize cooperating writers and compare the current file immediately
/// before the same-directory rename. Never truncate the original.
pub(crate) fn replace(
    path: &Path,
    original: &str,
    patched: &str,
    validate: impl FnOnce() -> Outcome<()>,
) -> Outcome<()> {
    let file = path.to_string_lossy();
    let io = |e: std::io::Error| error(&file, e);
    let meta = fs::symlink_metadata(path).map_err(io)?;
    if !meta.is_file() || meta.permissions().readonly() {
        return Err(error(&file, "Refusing non-regular or read-only file"));
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(io)?;
    lock.try_lock().map_err(|e| error(&file, e))?;
    let tmp = path.with_file_name(format!(
        ".nokyma-{}-{}.tmp",
        std::process::id(),
        &digest(&file)[..16]
    ));
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut stage = options.open(&tmp).map_err(io)?;
    let guard = Temp(tmp);
    stage.write_all(patched.as_bytes()).map_err(io)?;
    stage.set_permissions(meta.permissions()).map_err(io)?;
    stage.sync_all().map_err(io)?;
    drop(stage);
    validate()?;
    let current = fs::symlink_metadata(path).map_err(io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if current.ino() != meta.ino() || current.dev() != meta.dev() {
            return Err(error(&file, "File replaced during repair"));
        }
    }
    if !current.is_file()
        || current.permissions() != meta.permissions()
        || fs::read(path).map_err(io)? != original.as_bytes()
    {
        return Err(error(&file, "Stale source during repair"));
    }
    fs::rename(&guard.0, path).map_err(io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_unsafe_and_overlapping_edits() {
        let mut plan = preview("a", "🚀a", None, |_| Ok(())).unwrap();
        let mut fix = SuggestedFix {
            title: "edit".into(),
            applicability: "machine_applicable",
            span: 1..2,
            replacement: "abc".into(),
        };
        assert!(plan.push(fix.clone()).is_err());
        fix.span = 4..5;
        fix.applicability = "maybe_incorrect";
        assert!(plan.push(fix.clone()).is_err());
        fix.applicability = "machine_applicable";
        plan.push(fix.clone()).unwrap();
        assert!(plan.push(fix).is_err());
        assert_eq!(plan.patched, "🚀abc");
    }

    #[test]
    fn concurrent_change_and_stage_failure_never_overwrite_input() {
        let dir = std::env::temp_dir().join(format!("nk-repair-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("main.nk");
        fs::write(&path, "original").unwrap();
        let tmp = dir.join(format!(
            ".nokyma-{}-{}.tmp",
            std::process::id(),
            &digest(&path.to_string_lossy())[..16]
        ));
        fs::write(&tmp, "occupied").unwrap();
        assert!(replace(&path, "original", "fixed", || Ok(())).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read(&tmp).unwrap(), b"occupied");
        fs::remove_file(&tmp).unwrap();
        assert!(
            replace(&path, "original", "fixed", || {
                fs::write(&path, "new edit").unwrap();
                Ok(())
            })
            .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), b"new edit");
        assert!(!tmp.exists());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
