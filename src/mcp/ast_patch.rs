//! Canonical AST JSON serialization (`nokymac ast --json [--full]`), zero-syntax-error
//! structural AST patching (`nokymac patch --ops ops.json`, Phases 45 & 49 `#216`, `#227`),
//! and single-turn project verification (`nokymac verify --json`, `#228`).

use crate::fmt;
use crate::frontend::ast::*;
use crate::frontend::{lexer, loader, parser};
use crate::mcp::introspect::format_type_expr;
use crate::pkg::ast_hash::canonical_ast_sha256;
use crate::pkg::{ContractDocument, diff_contracts, emit_contract_from_program};
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::{JsonVal, parse_json_str};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Report returned by [`apply_structural_ops_file`].
#[derive(Debug, Clone)]
pub struct StructuralPatchReport {
    pub ok: bool,
    pub ops_applied: usize,
    pub ast_hash_before: String,
    pub ast_hash_after: String,
    pub formatted_source: String,
    pub files_modified: Vec<String>,
    pub error: Option<String>,
}

impl StructuralPatchReport {
    pub fn to_json(&self) -> String {
        let mut obj = BTreeMap::new();
        obj.insert("ok".into(), JsonVal::Bool(self.ok));
        obj.insert("ops_applied".into(), JsonVal::Num(self.ops_applied as f64));
        obj.insert(
            "ast_hash_before".into(),
            JsonVal::Str(self.ast_hash_before.clone()),
        );
        obj.insert(
            "ast_hash_after".into(),
            JsonVal::Str(self.ast_hash_after.clone()),
        );
        if !self.files_modified.is_empty() {
            obj.insert(
                "files_modified".into(),
                JsonVal::Arr(
                    self.files_modified
                        .iter()
                        .cloned()
                        .map(JsonVal::Str)
                        .collect(),
                ),
            );
        }
        if let Some(ref e) = self.error {
            obj.insert("error".into(), JsonVal::Str(e.clone()));
        }
        JsonVal::Obj(obj).to_canonical_string()
    }
}

/// Unified single-turn verification report returned by [`verify_file`] (`nokymac verify --json`).
#[derive(Debug, Clone)]
pub struct VerifyReport {
    pub ok: bool,
    pub path: String,
    pub fmt_checked: bool,
    pub fmt_ok: bool,
    pub check_ok: bool,
    pub tests_passed: usize,
    pub tests_failed: usize,
    pub contract_checked: bool,
    pub contract_ok: bool,
    pub breaking_changes: Vec<String>,
    pub errors: Vec<String>,
}

impl VerifyReport {
    pub fn to_json(&self) -> String {
        let mut obj = BTreeMap::new();
        obj.insert("ok".into(), JsonVal::Bool(self.ok));
        obj.insert("path".into(), JsonVal::Str(self.path.clone()));
        obj.insert("fmt_checked".into(), JsonVal::Bool(self.fmt_checked));
        obj.insert("fmt_ok".into(), JsonVal::Bool(self.fmt_ok));
        obj.insert("check_ok".into(), JsonVal::Bool(self.check_ok));
        obj.insert(
            "tests_passed".into(),
            JsonVal::Num(self.tests_passed as f64),
        );
        obj.insert(
            "tests_failed".into(),
            JsonVal::Num(self.tests_failed as f64),
        );
        obj.insert(
            "contract_checked".into(),
            JsonVal::Bool(self.contract_checked),
        );
        obj.insert("contract_ok".into(), JsonVal::Bool(self.contract_ok));
        obj.insert(
            "breaking_changes".into(),
            JsonVal::Arr(
                self.breaking_changes
                    .iter()
                    .cloned()
                    .map(JsonVal::Str)
                    .collect(),
            ),
        );
        obj.insert(
            "errors".into(),
            JsonVal::Arr(self.errors.iter().cloned().map(JsonVal::Str).collect()),
        );
        JsonVal::Obj(obj).to_canonical_string()
    }
}

/// Executes `fmt --check` + `check` + `test` + optional `contract diff` in 1 atomic turn (`#228`).
pub fn verify_file(path: &Path, contract_baseline: Option<&Path>, check_fmt: bool) -> VerifyReport {
    let path_str = path.display().to_string();
    let mut errors: Vec<String> = Vec::new();
    let mut fmt_ok = true;
    let mut check_ok = false;
    let mut tests_passed = 0usize;
    let mut tests_failed = 0usize;
    let mut contract_checked = false;
    let mut contract_ok = true;
    let mut breaking_changes: Vec<String> = Vec::new();

    // 1. Canonical format check
    if check_fmt {
        match fs::read_to_string(path) {
            Ok(raw) => match fmt::format_source(&raw) {
                Ok(formatted) => {
                    if formatted != raw {
                        fmt_ok = false;
                        errors.push(format!(
                            "fmt: '{}' is not canonically formatted (run `nokymac fmt`)",
                            path_str
                        ));
                    }
                }
                Err(e) => {
                    fmt_ok = false;
                    errors.push(format!("fmt: {}", e));
                }
            },
            Err(e) => {
                fmt_ok = false;
                errors.push(format!("io: could not read '{}': {}", path_str, e));
            }
        }
    }

    // 2. Load + Lex + Parse + Typecheck + Linearity + Contracts
    let loaded_prog = match loader::load_program_from_file(path) {
        Ok((prog, _)) => match TypeChecker::new().check_program(&prog) {
            Ok(()) => {
                check_ok = true;
                Some(prog)
            }
            Err(e) => {
                errors.push(format!("typecheck: {}", e.message));
                None
            }
        },
        Err(e) => {
            errors.push(format!("{}: {}", e.phase, e.message));
            None
        }
    };

    // 3. Optional contract diff against baseline
    if let (Some(prog), Some(base_path)) = (loaded_prog.as_ref(), contract_baseline) {
        contract_checked = true;
        match fs::read_to_string(base_path)
            .map_err(|e| format!("Could not read contract baseline: {}", e))
            .and_then(|raw| {
                ContractDocument::from_json_str(&raw)
                    .map_err(|e| format!("Invalid contract baseline JSON: {}", e))
            }) {
            Ok(old_c) => {
                let mod_name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("module.nk");
                match emit_contract_from_program(mod_name, prog, None) {
                    Ok(new_c) => {
                        let diff = diff_contracts(&old_c, &new_c);
                        if !diff.breaking.is_empty() {
                            contract_ok = false;
                            for c in &diff.breaking {
                                breaking_changes
                                    .push(format!("{}: {} ({})", c.kind, c.symbol, c.detail));
                            }
                            errors.push(format!(
                                "contract_diff: {} breaking change(s) detected",
                                diff.breaking.len()
                            ));
                        }
                    }
                    Err(e) => {
                        contract_ok = false;
                        errors.push(format!("contract_emit: {}", e));
                    }
                }
            }
            Err(e) => {
                contract_ok = false;
                errors.push(format!("contract_baseline: {}", e));
            }
        }
    }

    // 4. Native tests (only if static check passed)
    if check_ok {
        match crate::test_runner::run_tests(&[path.to_path_buf()], None) {
            Ok(rep) => {
                tests_passed = rep.passed;
                tests_failed = rep.failed;
                if rep.failed > 0 {
                    for c in rep.cases.iter().filter(|c| !c.passed) {
                        errors.push(format!(
                            "test '{}': {}",
                            c.name,
                            c.error.as_deref().unwrap_or("failed")
                        ));
                    }
                }
            }
            Err(e) => {
                tests_failed = 1;
                errors.push(format!("test_runner: {}", e));
            }
        }
    }

    let ok = fmt_ok && check_ok && tests_failed == 0 && contract_ok;
    VerifyReport {
        ok,
        path: path_str,
        fmt_checked: check_fmt,
        fmt_ok,
        check_ok,
        tests_passed,
        tests_failed,
        contract_checked,
        contract_ok,
        breaking_changes,
        errors,
    }
}

/// Emits a deterministic, span-annotated canonical JSON representation of a `.nk` source file's AST (`nokyma.ast.v1`).
pub fn emit_canonical_ast_json_from_source(source: &str) -> Result<String, String> {
    emit_canonical_ast_json_with_options(source, false)
}

/// Emits canonical AST JSON (`nokyma.ast.v1` when `full=false`, `nokyma.ast.v2` with bodies/calls/contracts when `full=true`).
pub fn emit_canonical_ast_json_with_options(source: &str, full: bool) -> Result<String, String> {
    let tokens = lexer::tokenize(source)
        .map_err(|(m, span)| format!("Lex error at {}..{}: {}", span.start, span.end, m))?;
    let prog = parser::Parser::new(tokens).parse_program().map_err(|e| {
        format!(
            "Parse error at {}..{}: {}",
            e.span.start, e.span.end, e.message
        )
    })?;
    Ok(program_to_canonical_json_with_options(&prog, full))
}

/// Emits canonical AST JSON for a `.nk` file on disk (`nokyma.ast.v1`).
pub fn emit_canonical_ast_json_file(path: &Path) -> Result<String, String> {
    emit_canonical_ast_json_file_with_options(path, false)
}

/// Emits canonical AST JSON for a `.nk` file on disk with optional `--full` (`nokyma.ast.v2`).
pub fn emit_canonical_ast_json_file_with_options(
    path: &Path,
    full: bool,
) -> Result<String, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("Could not read '{}': {}", path.display(), e))?;
    emit_canonical_ast_json_with_options(&src, full)
}

/// Converts a parsed [`Program`] into deterministic canonical JSON (`nokyma.ast.v1`).
pub fn program_to_canonical_json(prog: &Program) -> String {
    program_to_canonical_json_with_options(prog, false)
}

/// Converts a parsed [`Program`] into deterministic canonical JSON (`v1` summary or `v3` full with deep expression trees & resolved types).
pub fn program_to_canonical_json_with_options(prog: &Program, full: bool) -> String {
    let mut root = BTreeMap::new();
    root.insert(
        "schema".into(),
        JsonVal::Str(if full {
            "nokyma.ast.v3".into()
        } else {
            "nokyma.ast.v1".into()
        }),
    );
    root.insert("ast_hash".into(), JsonVal::Str(canonical_ast_sha256(prog)));
    let type_index = if full {
        Some(crate::mcp::ast_v3::AstTypeIndex::from_program(prog))
    } else {
        None
    };
    if full {
        let imports: Vec<JsonVal> = prog
            .declarations
            .iter()
            .filter_map(|d| match &d.node {
                TopLevelDecl::Import(p) => Some(JsonVal::Str(p.clone())),
                _ => None,
            })
            .collect();
        root.insert("imports".into(), JsonVal::Arr(imports));
    }
    let decls: Vec<JsonVal> = prog
        .declarations
        .iter()
        .map(|d| spanned_decl_to_json(d, full, type_index.as_ref()))
        .collect();
    root.insert("declarations".into(), JsonVal::Arr(decls));
    JsonVal::Obj(root).to_canonical_string()
}

fn span_to_json(span: &Span) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert("start".into(), JsonVal::Num(span.start as f64));
    m.insert("end".into(), JsonVal::Num(span.end as f64));
    JsonVal::Obj(m)
}

fn collect_calls_in_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Call { callee, args, .. } => {
            if let Expr::Variable(n) = &**callee {
                out.insert(n.clone());
            } else if let Expr::FieldAccess { field, .. } = &**callee {
                out.insert(format!(".{}", field));
            }
            collect_calls_in_expr(callee, out);
            for a in args {
                collect_calls_in_expr(a, out);
            }
        }
        Expr::Path {
            type_name,
            member,
            args: Some(arg_list),
        } => {
            out.insert(format!("{}::{}", type_name, member));
            for a in arg_list {
                collect_calls_in_expr(a, out);
            }
        }
        Expr::FieldAccess { base, .. } | Expr::Try(base) | Expr::NamedArg { value: base, .. } => {
            collect_calls_in_expr(base, out);
        }
        Expr::Binary { left, right, .. } | Expr::Pipeline { left, right } => {
            collect_calls_in_expr(left, out);
            collect_calls_in_expr(right, out);
        }
        Expr::Unary { operand, .. } => collect_calls_in_expr(operand, out),
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_calls_in_expr(condition, out);
            collect_calls_in_block(then_branch, out);
            if let Some(eb) = else_branch {
                collect_calls_in_block(eb, out);
            }
        }
        Expr::Block(b) => collect_calls_in_block(b, out),
        Expr::ListLiteral(items) => {
            for it in items {
                collect_calls_in_expr(it, out);
            }
        }
        Expr::Index { base, index } => {
            collect_calls_in_expr(base, out);
            collect_calls_in_expr(index, out);
        }
        Expr::StructInit { fields, .. } => {
            for (_, v) in fields {
                collect_calls_in_expr(v, out);
            }
        }
        Expr::Match { target, arms } => {
            collect_calls_in_expr(target, out);
            for arm in arms {
                collect_calls_in_expr(&arm.body, out);
            }
        }
        Expr::Lambda { body, .. } => collect_calls_in_expr(body, out),
        _ => {}
    }
}

fn collect_calls_in_for_iter(iter: &ForIter, out: &mut BTreeSet<String>) {
    match iter {
        ForIter::Expr(e) => collect_calls_in_expr(e, out),
        ForIter::Range { start, end, .. } => {
            collect_calls_in_expr(start, out);
            collect_calls_in_expr(end, out);
        }
    }
}

fn collect_calls_in_block(block: &Block, out: &mut BTreeSet<String>) {
    for st in &block.statements {
        match &st.node {
            Statement::Let { value, .. }
            | Statement::Assignment { value, .. }
            | Statement::Expr(value)
            | Statement::Spawn(value) => collect_calls_in_expr(value, out),
            Statement::Return(Some(e)) => collect_calls_in_expr(e, out),
            Statement::While { condition, body } => {
                collect_calls_in_expr(condition, out);
                collect_calls_in_block(body, out);
            }
            Statement::For { iter, body, .. } => {
                collect_calls_in_for_iter(iter, out);
                collect_calls_in_block(body, out);
            }
            Statement::Sync(b) => collect_calls_in_block(b, out),
            _ => {}
        }
    }
}

fn stmt_to_json(st: &Spanned<Statement>) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert("span".into(), span_to_json(&st.span));
    let mut calls = BTreeSet::new();
    match &st.node {
        Statement::Let {
            name,
            mutable,
            type_expr,
            value,
        } => {
            m.insert("kind".into(), JsonVal::Str("let".into()));
            m.insert("name".into(), JsonVal::Str(name.clone()));
            m.insert("mutable".into(), JsonVal::Bool(*mutable));
            if let Some(ty) = type_expr {
                m.insert("type".into(), JsonVal::Str(format_type_expr(ty)));
            }
            collect_calls_in_expr(value, &mut calls);
        }
        Statement::LetTuple {
            names,
            mutable,
            type_expr,
            value,
        } => {
            m.insert("kind".into(), JsonVal::Str("let_tuple".into()));
            m.insert(
                "names".into(),
                JsonVal::Arr(names.iter().cloned().map(JsonVal::Str).collect()),
            );
            m.insert("mutable".into(), JsonVal::Bool(*mutable));
            if let Some(ty) = type_expr {
                m.insert("type".into(), JsonVal::Str(format_type_expr(ty)));
            }
            collect_calls_in_expr(value, &mut calls);
        }
        Statement::Assignment { target, value } => {
            m.insert("kind".into(), JsonVal::Str("assign".into()));
            m.insert("target".into(), JsonVal::Str(target.clone()));
            collect_calls_in_expr(value, &mut calls);
        }
        Statement::IndexAssignment {
            target,
            index,
            value,
        } => {
            m.insert("kind".into(), JsonVal::Str("index_assign".into()));
            m.insert("target".into(), JsonVal::Str(target.clone()));
            collect_calls_in_expr(index, &mut calls);
            collect_calls_in_expr(value, &mut calls);
        }
        Statement::While { condition, body } => {
            m.insert("kind".into(), JsonVal::Str("while".into()));
            collect_calls_in_expr(condition, &mut calls);
            collect_calls_in_block(body, &mut calls);
            m.insert(
                "statements".into(),
                JsonVal::Arr(body.statements.iter().map(stmt_to_json).collect()),
            );
        }
        Statement::For { iter, body, .. } => {
            m.insert("kind".into(), JsonVal::Str("for".into()));
            collect_calls_in_for_iter(iter, &mut calls);
            collect_calls_in_block(body, &mut calls);
            m.insert(
                "statements".into(),
                JsonVal::Arr(body.statements.iter().map(stmt_to_json).collect()),
            );
        }
        Statement::Return(opt) => {
            m.insert("kind".into(), JsonVal::Str("return".into()));
            if let Some(e) = opt {
                collect_calls_in_expr(e, &mut calls);
            }
        }
        Statement::Expr(e) => {
            m.insert("kind".into(), JsonVal::Str("expr".into()));
            collect_calls_in_expr(e, &mut calls);
        }
        Statement::Sync(b) => {
            m.insert("kind".into(), JsonVal::Str("sync".into()));
            collect_calls_in_block(b, &mut calls);
        }
        Statement::Spawn(e) => {
            m.insert("kind".into(), JsonVal::Str("spawn".into()));
            collect_calls_in_expr(e, &mut calls);
        }
        Statement::Break => {
            m.insert("kind".into(), JsonVal::Str("break".into()));
        }
        Statement::Continue => {
            m.insert("kind".into(), JsonVal::Str("continue".into()));
        }
    }
    if !calls.is_empty() {
        m.insert(
            "calls".into(),
            JsonVal::Arr(calls.into_iter().map(JsonVal::Str).collect()),
        );
    }
    JsonVal::Obj(m)
}

fn qualifier_str(q: &LinearQualifier) -> &'static str {
    match q {
        LinearQualifier::Unique => "unique",
        LinearQualifier::Borrow => "borrow",
        LinearQualifier::MutableBorrow => "borrow mut",
    }
}

fn fn_decl_to_json(
    f: &FnDecl,
    full: bool,
    type_index: Option<&crate::mcp::ast_v3::AstTypeIndex>,
) -> BTreeMap<String, JsonVal> {
    let mut m = BTreeMap::new();
    m.insert("kind".into(), JsonVal::Str("fn".into()));
    m.insert("name".into(), JsonVal::Str(f.name.clone()));
    if full && !f.docs.is_empty() {
        m.insert(
            "docs".into(),
            JsonVal::Arr(f.docs.iter().cloned().map(JsonVal::Str).collect()),
        );
    }
    m.insert(
        "generics".into(),
        JsonVal::Arr(f.generics.iter().cloned().map(JsonVal::Str).collect()),
    );
    let mut fn_env = BTreeMap::new();
    let params: Vec<JsonVal> = f
        .params
        .iter()
        .map(|p| {
            let tstr = format_type_expr(&p.type_expr);
            fn_env.insert(p.name.clone(), tstr.clone());
            let mut pm = BTreeMap::new();
            pm.insert("name".into(), JsonVal::Str(p.name.clone()));
            pm.insert("type".into(), JsonVal::Str(tstr));
            pm.insert(
                "has_default".into(),
                JsonVal::Bool(p.default_value.is_some()),
            );
            if full {
                if let Some(ref q) = p.qualifier {
                    pm.insert("qualifier".into(), JsonVal::Str(qualifier_str(q).into()));
                }
                if let (Some(def), Some(idx)) = (&p.default_value, type_index) {
                    pm.insert(
                        "default".into(),
                        crate::mcp::ast_v3::expr_to_v3_json(def, &fn_env, idx),
                    );
                }
            }
            JsonVal::Obj(pm)
        })
        .collect();
    m.insert("params".into(), JsonVal::Arr(params));
    m.insert(
        "return_type".into(),
        JsonVal::Str(
            f.return_type
                .as_ref()
                .map(format_type_expr)
                .unwrap_or_else(|| "Unit".into()),
        ),
    );
    if full {
        m.insert(
            "explicit_return_type".into(),
            JsonVal::Bool(f.return_type.is_some()),
        );
    }
    m.insert(
        "contracts_count".into(),
        JsonVal::Num(f.contracts.len() as f64),
    );
    m.insert(
        "statements_count".into(),
        JsonVal::Num(f.body.statements.len() as f64),
    );
    if full {
        let contracts: Vec<JsonVal> = f
            .contracts
            .iter()
            .map(|c| {
                let mut cm = BTreeMap::new();
                let (kind, expr) = match c {
                    ContractClause::Requires(e) => ("requires", e),
                    ContractClause::Ensures(e) => ("ensures", e),
                };
                cm.insert("kind".into(), JsonVal::Str(kind.into()));
                if let Some(idx) = type_index {
                    cm.insert(
                        "expr".into(),
                        crate::mcp::ast_v3::expr_to_v3_json(expr, &fn_env, idx),
                    );
                }
                JsonVal::Obj(cm)
            })
            .collect();
        m.insert("contracts".into(), JsonVal::Arr(contracts));
        let mut calls = BTreeSet::new();
        collect_calls_in_block(&f.body, &mut calls);
        m.insert(
            "calls".into(),
            JsonVal::Arr(calls.into_iter().map(JsonVal::Str).collect()),
        );
        let stmts: Vec<JsonVal> = if let Some(idx) = type_index {
            f.body
                .statements
                .iter()
                .map(|s| crate::mcp::ast_v3::stmt_to_v3_json(s, &mut fn_env, idx))
                .collect()
        } else {
            f.body.statements.iter().map(stmt_to_json).collect()
        };
        m.insert("statements".into(), JsonVal::Arr(stmts));
    }
    m
}

fn spanned_decl_to_json(
    d: &Spanned<TopLevelDecl>,
    full: bool,
    type_index: Option<&crate::mcp::ast_v3::AstTypeIndex>,
) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert("span".into(), span_to_json(&d.span));
    let empty_env = BTreeMap::new();
    match &d.node {
        TopLevelDecl::Import(path) => {
            m.insert("kind".into(), JsonVal::Str("import".into()));
            m.insert("path".into(), JsonVal::Str(path.clone()));
        }
        TopLevelDecl::Struct(s) => {
            m.insert(
                "kind".into(),
                JsonVal::Str(if s.is_newtype { "newtype" } else { "struct" }.into()),
            );
            m.insert("name".into(), JsonVal::Str(s.name.clone()));
            if full && !s.docs.is_empty() {
                m.insert(
                    "docs".into(),
                    JsonVal::Arr(s.docs.iter().cloned().map(JsonVal::Str).collect()),
                );
            }
            m.insert(
                "generics".into(),
                JsonVal::Arr(s.generics.iter().cloned().map(JsonVal::Str).collect()),
            );
            let fields: Vec<JsonVal> = s
                .fields
                .iter()
                .map(|f| {
                    let mut fm = BTreeMap::new();
                    let fty = format_type_expr(&f.type_expr);
                    fm.insert("name".into(), JsonVal::Str(f.name.clone()));
                    fm.insert("type".into(), JsonVal::Str(fty.clone()));
                    fm.insert("has_where".into(), JsonVal::Bool(f.constraint.is_some()));
                    if full && let (Some(c), Some(idx)) = (&f.constraint, type_index) {
                        let mut fenv = BTreeMap::new();
                        fenv.insert("value".into(), fty.clone());
                        fenv.insert(f.name.clone(), fty);
                        fm.insert(
                            "where".into(),
                            crate::mcp::ast_v3::expr_to_v3_json(c, &fenv, idx),
                        );
                    }
                    JsonVal::Obj(fm)
                })
                .collect();
            m.insert("fields".into(), JsonVal::Arr(fields));
        }
        TopLevelDecl::Type(t) => {
            m.insert("kind".into(), JsonVal::Str("type".into()));
            m.insert("name".into(), JsonVal::Str(t.name.clone()));
            if full && !t.docs.is_empty() {
                m.insert(
                    "docs".into(),
                    JsonVal::Arr(t.docs.iter().cloned().map(JsonVal::Str).collect()),
                );
            }
            if full && !t.generics.is_empty() {
                m.insert(
                    "generics".into(),
                    JsonVal::Arr(t.generics.iter().cloned().map(JsonVal::Str).collect()),
                );
            }
            let base_ty = format_type_expr(&t.type_expr);
            m.insert("type".into(), JsonVal::Str(base_ty.clone()));
            m.insert("has_where".into(), JsonVal::Bool(t.refinement.is_some()));
            if full && let (Some(ref_expr), Some(idx)) = (&t.refinement, type_index) {
                let mut tenv = BTreeMap::new();
                tenv.insert("value".into(), base_ty);
                m.insert(
                    "where".into(),
                    crate::mcp::ast_v3::expr_to_v3_json(ref_expr, &tenv, idx),
                );
            }
        }
        TopLevelDecl::Interface(i) => {
            m.insert("kind".into(), JsonVal::Str("interface".into()));
            m.insert("name".into(), JsonVal::Str(i.name.clone()));
            if full && !i.docs.is_empty() {
                m.insert(
                    "docs".into(),
                    JsonVal::Arr(i.docs.iter().cloned().map(JsonVal::Str).collect()),
                );
            }
            let methods: Vec<JsonVal> = i
                .methods
                .iter()
                .map(|meth| JsonVal::Str(meth.name.clone()))
                .collect();
            m.insert("methods".into(), JsonVal::Arr(methods));
            if full {
                let mdefs: Vec<JsonVal> = i
                    .methods
                    .iter()
                    .map(|meth| {
                        let mut mm = BTreeMap::new();
                        mm.insert("name".into(), JsonVal::Str(meth.name.clone()));
                        let ps: Vec<JsonVal> = meth
                            .params
                            .iter()
                            .map(|p| {
                                let mut pm = BTreeMap::new();
                                pm.insert("name".into(), JsonVal::Str(p.name.clone()));
                                pm.insert(
                                    "type".into(),
                                    JsonVal::Str(format_type_expr(&p.type_expr)),
                                );
                                if let Some(ref q) = p.qualifier {
                                    pm.insert(
                                        "qualifier".into(),
                                        JsonVal::Str(qualifier_str(q).into()),
                                    );
                                }
                                JsonVal::Obj(pm)
                            })
                            .collect();
                        mm.insert("params".into(), JsonVal::Arr(ps));
                        mm.insert(
                            "return_type".into(),
                            JsonVal::Str(
                                meth.return_type
                                    .as_ref()
                                    .map(format_type_expr)
                                    .unwrap_or_else(|| "Unit".into()),
                            ),
                        );
                        JsonVal::Obj(mm)
                    })
                    .collect();
                m.insert("method_defs".into(), JsonVal::Arr(mdefs));
            }
        }
        TopLevelDecl::Impl(im) => {
            m.insert("kind".into(), JsonVal::Str("impl".into()));
            m.insert("target".into(), JsonVal::Str(im.target_type.clone()));
            if full && !im.docs.is_empty() {
                m.insert(
                    "docs".into(),
                    JsonVal::Arr(im.docs.iter().cloned().map(JsonVal::Str).collect()),
                );
            }
            if let Some(ref iface) = im.interface_name {
                m.insert("interface".into(), JsonVal::Str(iface.clone()));
            }
            let methods: Vec<JsonVal> = im
                .methods
                .iter()
                .map(|meth| JsonVal::Str(meth.name.clone()))
                .collect();
            m.insert("methods".into(), JsonVal::Arr(methods));
            if full {
                let mdefs: Vec<JsonVal> = im
                    .methods
                    .iter()
                    .map(|meth| JsonVal::Obj(fn_decl_to_json(meth, true, type_index)))
                    .collect();
                m.insert("method_defs".into(), JsonVal::Arr(mdefs));
            }
        }
        TopLevelDecl::Fn(f) => {
            for (k, v) in fn_decl_to_json(f, full, type_index) {
                m.insert(k, v);
            }
        }
        TopLevelDecl::Task(t) => {
            m.insert("kind".into(), JsonVal::Str("task".into()));
            m.insert("name".into(), JsonVal::Str(t.name.clone()));
            if full && !t.docs.is_empty() {
                m.insert(
                    "docs".into(),
                    JsonVal::Arr(t.docs.iter().cloned().map(JsonVal::Str).collect()),
                );
            }
            let mut task_env = BTreeMap::new();
            let params: Vec<JsonVal> = t
                .params
                .iter()
                .map(|p| {
                    let tstr = format_type_expr(&p.type_expr);
                    task_env.insert(p.name.clone(), tstr.clone());
                    let mut pm = BTreeMap::new();
                    pm.insert("name".into(), JsonVal::Str(p.name.clone()));
                    pm.insert("type".into(), JsonVal::Str(tstr));
                    JsonVal::Obj(pm)
                })
                .collect();
            m.insert("params".into(), JsonVal::Arr(params));
            if full {
                let mut calls = BTreeSet::new();
                collect_calls_in_block(&t.body, &mut calls);
                m.insert(
                    "calls".into(),
                    JsonVal::Arr(calls.into_iter().map(JsonVal::Str).collect()),
                );
                let stmts: Vec<JsonVal> = if let Some(idx) = type_index {
                    t.body
                        .statements
                        .iter()
                        .map(|s| crate::mcp::ast_v3::stmt_to_v3_json(s, &mut task_env, idx))
                        .collect()
                } else {
                    t.body.statements.iter().map(stmt_to_json).collect()
                };
                m.insert("statements".into(), JsonVal::Arr(stmts));
            }
        }
        TopLevelDecl::Test(t) => {
            m.insert("kind".into(), JsonVal::Str("test".into()));
            m.insert("name".into(), JsonVal::Str(t.name.clone()));
            if full && !t.docs.is_empty() {
                m.insert(
                    "docs".into(),
                    JsonVal::Arr(t.docs.iter().cloned().map(JsonVal::Str).collect()),
                );
            }
            if full {
                let mut calls = BTreeSet::new();
                collect_calls_in_block(&t.body, &mut calls);
                m.insert(
                    "calls".into(),
                    JsonVal::Arr(calls.into_iter().map(JsonVal::Str).collect()),
                );
                let mut test_env = empty_env;
                let stmts: Vec<JsonVal> = if let Some(idx) = type_index {
                    t.body
                        .statements
                        .iter()
                        .map(|s| crate::mcp::ast_v3::stmt_to_v3_json(s, &mut test_env, idx))
                        .collect()
                } else {
                    t.body.statements.iter().map(stmt_to_json).collect()
                };
                m.insert("statements".into(), JsonVal::Arr(stmts));
            }
        }
    }
    JsonVal::Obj(m)
}

/// Applies typed structural AST patch operations atomically to `path` (and any additional
/// sibling files listed in multi-file `rename_symbol` ops), formats canonically,
/// and typechecks before committing (fail-closed rollback on any error).
pub fn apply_structural_ops_file(
    path: &Path,
    ops_json: &str,
) -> Result<StructuralPatchReport, String> {
    let parsed_ops = parse_json_str(ops_json).map_err(|e| format!("Invalid ops JSON: {}", e))?;
    let ops_arr = extract_ops_array(&parsed_ops)?;

    // Check if any op is a multi-file `rename_symbol` with `"files": [...]`
    if ops_arr.len() == 1
        && let JsonVal::Obj(map) = &ops_arr[0]
        && get_str(map, "op").as_deref() == Some("rename_symbol")
        && let Some(JsonVal::Arr(file_vals)) = map.get("files")
    {
        let from = get_str(map, "from").ok_or("rename_symbol requires 'from'")?;
        let to = get_str(map, "to").ok_or("rename_symbol requires 'to'")?;
        let mut target_paths: Vec<PathBuf> = vec![path.to_path_buf()];
        let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
        for fv in file_vals {
            if let JsonVal::Str(s) = fv {
                let p = PathBuf::from(s);
                let resolved = if p.is_absolute() || p.exists() {
                    p
                } else {
                    base_dir.join(s)
                };
                if !target_paths.contains(&resolved) {
                    target_paths.push(resolved);
                }
            }
        }
        return apply_multifile_rename_symbol(path, &target_paths, &from, &to);
    }

    let original = fs::read_to_string(path)
        .map_err(|e| format!("Could not read '{}': {}", path.display(), e))?;
    let mut report = apply_structural_ops_source(&original, ops_json)?;
    if report.ok {
        fs::write(path, &report.formatted_source)
            .map_err(|e| format!("Could not write '{}': {}", path.display(), e))?;
        report.files_modified = vec![path.display().to_string()];
    }
    Ok(report)
}

fn apply_multifile_rename_symbol(
    entry_path: &Path,
    files: &[PathBuf],
    from: &str,
    to: &str,
) -> Result<StructuralPatchReport, String> {
    let mut originals: Vec<(PathBuf, String)> = Vec::with_capacity(files.len());
    let mut new_contents: Vec<(PathBuf, String)> = Vec::with_capacity(files.len());
    let mut hash_before = String::new();
    let mut hash_after = String::new();
    let mut any_renamed = false;

    for (idx, fpath) in files.iter().enumerate() {
        let orig = fs::read_to_string(fpath)
            .map_err(|e| format!("Could not read '{}': {}", fpath.display(), e))?;
        let toks = lexer::tokenize(&orig).map_err(|(m, sp)| {
            format!(
                "Lex error in '{}' at {}..{}: {}",
                fpath.display(),
                sp.start,
                sp.end,
                m
            )
        })?;
        let mut prog = parser::Parser::new(toks)
            .parse_program()
            .map_err(|e| format!("Parse error in '{}': {}", fpath.display(), e.message))?;
        if idx == 0 {
            hash_before = canonical_ast_sha256(&prog);
        }
        let changed = rename_symbol_in_program(&mut prog, from, to);
        if changed {
            any_renamed = true;
        }
        let formatted = fmt::format_program(&prog);
        if idx == 0 {
            let re_toks = lexer::tokenize(&formatted).map_err(|(m, _)| m)?;
            let re_prog = parser::Parser::new(re_toks)
                .parse_program()
                .map_err(|e| e.message)?;
            hash_after = canonical_ast_sha256(&re_prog);
        }
        originals.push((fpath.clone(), orig));
        new_contents.push((fpath.clone(), formatted));
    }

    if !any_renamed {
        return Err(format!(
            "Symbol '{}' not found in any of the {} target file(s)",
            from,
            files.len()
        ));
    }

    // Write all updated files, then verify full multi-file program; rollback ALL on error
    for (fpath, content) in &new_contents {
        fs::write(fpath, content)
            .map_err(|e| format!("Could not write '{}': {}", fpath.display(), e))?;
    }

    let check_res = loader::load_program_from_file(entry_path)
        .map_err(|e| e.message)
        .and_then(|(prog, _)| {
            TypeChecker::new()
                .check_program(&prog)
                .map_err(|e| e.message)
        });

    if let Err(err_msg) = check_res {
        for (fpath, orig) in &originals {
            let _ = fs::write(fpath, orig);
        }
        return Ok(StructuralPatchReport {
            ok: false,
            ops_applied: 1,
            ast_hash_before: hash_before,
            ast_hash_after: hash_after,
            formatted_source: new_contents[0].1.clone(),
            files_modified: Vec::new(),
            error: Some(format!(
                "Multi-file typecheck failed (rolled back all files): {}",
                err_msg
            )),
        });
    }

    Ok(StructuralPatchReport {
        ok: true,
        ops_applied: 1,
        ast_hash_before: hash_before,
        ast_hash_after: hash_after,
        formatted_source: new_contents[0].1.clone(),
        files_modified: files.iter().map(|p| p.display().to_string()).collect(),
        error: None,
    })
}

fn extract_ops_array(parsed_ops: &JsonVal) -> Result<Vec<JsonVal>, String> {
    match parsed_ops {
        JsonVal::Arr(arr) => Ok(arr.clone()),
        JsonVal::Obj(m) => match m.get("ops") {
            Some(JsonVal::Arr(arr)) => Ok(arr.clone()),
            _ => Err("Expected JSON array of ops or object with 'ops' array".into()),
        },
        _ => Err("Expected JSON array of ops".into()),
    }
}

/// Pure in-memory structural AST patching + canonical formatting + static typecheck.
pub fn apply_structural_ops_source(
    source: &str,
    ops_json: &str,
) -> Result<StructuralPatchReport, String> {
    let tokens = lexer::tokenize(source)
        .map_err(|(m, span)| format!("Lex error at {}..{}: {}", span.start, span.end, m))?;
    let mut prog = parser::Parser::new(tokens).parse_program().map_err(|e| {
        format!(
            "Parse error at {}..{}: {}",
            e.span.start, e.span.end, e.message
        )
    })?;
    let hash_before = canonical_ast_sha256(&prog);

    let parsed_ops = parse_json_str(ops_json).map_err(|e| format!("Invalid ops JSON: {}", e))?;
    let ops_arr = extract_ops_array(&parsed_ops)?;

    let mut applied = 0usize;
    for op_val in &ops_arr {
        let JsonVal::Obj(map) = op_val else {
            return Err("Each structural op must be a JSON object".into());
        };
        let kind =
            get_str(map, "op").ok_or_else(|| "Missing 'op' field in structural op".to_string())?;
        match kind.as_str() {
            "rename_fn" => {
                let from = get_str(map, "from").ok_or("rename_fn requires 'from'")?;
                let to = get_str(map, "to").ok_or("rename_fn requires 'to'")?;
                let mut found = false;
                for d in &mut prog.declarations {
                    if let TopLevelDecl::Fn(f) = &mut d.node
                        && f.name == from
                    {
                        f.name = to.clone();
                        found = true;
                    }
                }
                if !found {
                    return Err(format!("Function '{}' not found for rename_fn", from));
                }
                for d in &mut prog.declarations {
                    rename_var_in_decl(&mut d.node, &from, &to);
                }
            }
            "rename_symbol" => {
                let from = get_str(map, "from").ok_or("rename_symbol requires 'from'")?;
                let to = get_str(map, "to").ok_or("rename_symbol requires 'to'")?;
                if !rename_symbol_in_program(&mut prog, &from, &to) {
                    return Err(format!("Symbol '{}' not found for rename_symbol", from));
                }
            }
            "add_import" => {
                let imp_path = get_str(map, "path").ok_or("add_import requires 'path'")?;
                let already = prog
                    .declarations
                    .iter()
                    .any(|d| matches!(&d.node, TopLevelDecl::Import(p) if p == &imp_path));
                if !already {
                    prog.declarations.insert(
                        0,
                        Spanned {
                            node: TopLevelDecl::Import(imp_path),
                            span: 0..0,
                        },
                    );
                }
            }
            "update_body" => {
                let fn_name = get_str(map, "fn").ok_or("update_body requires 'fn'")?;
                let body_src = get_str(map, "body").ok_or("update_body requires 'body'")?;
                let stub = format!("fn __stub() {{\n{}\n}}", body_src);
                let parsed_stub = parse_single_fn(&stub)?;
                let target_fn = find_fn_mut(&mut prog, &fn_name)?;
                target_fn.body = parsed_stub.body;
            }
            "add_param" => {
                let fn_name = get_str(map, "fn").ok_or("add_param requires 'fn'")?;
                let param_name = get_str(map, "param").ok_or("add_param requires 'param'")?;
                let ty_str = get_str(map, "type").ok_or("add_param requires 'type'")?;
                let default_str = get_str(map, "default");
                let stub = if let Some(def) = default_str {
                    format!("fn __stub({}: {} = {}) {{}}", param_name, ty_str, def)
                } else {
                    format!("fn __stub({}: {}) {{}}", param_name, ty_str)
                };
                let parsed_stub = parse_single_fn(&stub)?;
                let new_param = parsed_stub.params.into_iter().next().unwrap();
                let target_fn = find_fn_mut(&mut prog, &fn_name)?;
                target_fn.params.push(new_param);
            }
            "add_contract" => {
                let fn_name = get_str(map, "fn").ok_or("add_contract requires 'fn'")?;
                let ckind = get_str(map, "kind")
                    .ok_or("add_contract requires 'kind' (requires|ensures)")?;
                let expr_str = get_str(map, "expr").ok_or("add_contract requires 'expr'")?;
                let stub = format!("fn __stub() {} {} {{}}", ckind, expr_str);
                let parsed_stub = parse_single_fn(&stub)?;
                let clause = parsed_stub
                    .contracts
                    .into_iter()
                    .next()
                    .ok_or("Failed to parse contract clause")?;
                let target_fn = find_fn_mut(&mut prog, &fn_name)?;
                target_fn.contracts.push(clause);
            }
            "add_field" => {
                let st_name = get_str(map, "struct").ok_or("add_field requires 'struct'")?;
                let field_name = get_str(map, "field").ok_or("add_field requires 'field'")?;
                let ty_str = get_str(map, "type").ok_or("add_field requires 'type'")?;
                let where_str = get_str(map, "where");
                let stub = if let Some(w) = where_str {
                    format!("struct __Stub {{ {}: {} where {} }}", field_name, ty_str, w)
                } else {
                    format!("struct __Stub {{ {}: {} }}", field_name, ty_str)
                };
                let new_field = parse_single_struct(&stub)?
                    .fields
                    .into_iter()
                    .next()
                    .unwrap();
                let target_st = prog
                    .declarations
                    .iter_mut()
                    .find_map(|d| match &mut d.node {
                        TopLevelDecl::Struct(s) if s.name == st_name => Some(s),
                        _ => None,
                    })
                    .ok_or_else(|| format!("Struct '{}' not found for add_field", st_name))?;
                target_st.fields.push(new_field);
            }
            "replace_fn" => {
                let fn_name = get_str(map, "fn").ok_or("replace_fn requires 'fn'")?;
                let src = get_str(map, "source").ok_or("replace_fn requires 'source'")?;
                let replacement = parse_single_fn(&src)?;
                let target = find_fn_mut(&mut prog, &fn_name)?;
                *target = replacement;
            }
            "add_decl" => {
                let src = get_str(map, "source").ok_or("add_decl requires 'source'")?;
                let toks = lexer::tokenize(&src)
                    .map_err(|(m, _)| format!("Lex error in add_decl: {}", m))?;
                let sub = parser::Parser::new(toks)
                    .parse_program()
                    .map_err(|e| format!("Parse error in add_decl: {}", e.message))?;
                prog.declarations.extend(sub.declarations);
            }
            "remove_decl" => {
                let name = get_str(map, "name").ok_or("remove_decl requires 'name'")?;
                let before = prog.declarations.len();
                prog.declarations.retain(|d| match &d.node {
                    TopLevelDecl::Fn(f) => f.name != name,
                    TopLevelDecl::Struct(s) => s.name != name,
                    TopLevelDecl::Type(t) => t.name != name,
                    TopLevelDecl::Interface(i) => i.name != name,
                    TopLevelDecl::Task(t) => t.name != name,
                    _ => true,
                });
                if prog.declarations.len() == before {
                    return Err(format!("Declaration '{}' not found for remove_decl", name));
                }
            }
            "insert_stmt" => {
                let fn_name = get_str(map, "fn").ok_or("insert_stmt requires 'fn'")?;
                let stmt_src = get_str(map, "stmt").ok_or("insert_stmt requires 'stmt'")?;
                let stub = format!("fn __stub() {{\n{}\n}}", stmt_src);
                let parsed_stub = parse_single_fn(&stub)?;
                let new_stmts = parsed_stub.body.statements;
                if new_stmts.is_empty() {
                    return Err("insert_stmt 'stmt' parsed to zero statements".into());
                }
                let target_fn = find_fn_mut(&mut prog, &fn_name)?;
                let insert_at = match map.get("index") {
                    Some(JsonVal::Num(n)) if *n >= 0.0 => {
                        (*n as usize).min(target_fn.body.statements.len())
                    }
                    _ => {
                        // Default: insert before trailing `return` if present, else at end
                        if matches!(
                            target_fn.body.statements.last().map(|s| &s.node),
                            Some(Statement::Return(_))
                        ) {
                            target_fn.body.statements.len().saturating_sub(1)
                        } else {
                            target_fn.body.statements.len()
                        }
                    }
                };
                for (offset, st) in new_stmts.into_iter().enumerate() {
                    target_fn.body.statements.insert(insert_at + offset, st);
                }
            }
            "replace_expr" => {
                let fn_name = get_str(map, "fn").ok_or("replace_expr requires 'fn'")?;
                let target_src = get_str(map, "target").ok_or("replace_expr requires 'target'")?;
                let repl_src =
                    get_str(map, "replacement").ok_or("replace_expr requires 'replacement'")?;
                let replace_all = matches!(map.get("all"), Some(JsonVal::Bool(true)));
                let target_expr = parse_single_expr(&target_src)?;
                let repl_expr = parse_single_expr(&repl_src)?;
                let target_fn = find_fn_mut(&mut prog, &fn_name)?;
                let count = replace_expr_in_block(
                    &mut target_fn.body,
                    &target_expr,
                    &repl_expr,
                    replace_all,
                );
                if count == 0 {
                    return Err(format!(
                        "Target expression '{}' not found in function '{}' for replace_expr",
                        target_src, fn_name
                    ));
                }
            }
            "wrap_try" => {
                let fn_name = get_str(map, "fn").ok_or("wrap_try requires 'fn'")?;
                let target_fn = find_fn_mut(&mut prog, &fn_name)?;
                if let Some(target_src) = get_str(map, "target") {
                    let target_expr = parse_single_expr(&target_src)?;
                    let wrapped = Expr::Try(Box::new(target_expr.clone()));
                    let count =
                        replace_expr_in_block(&mut target_fn.body, &target_expr, &wrapped, false);
                    if count == 0 {
                        return Err(format!(
                            "Target expression '{}' not found in function '{}' for wrap_try",
                            target_src, fn_name
                        ));
                    }
                } else if let Some(JsonVal::Num(idx_num)) = map.get("stmt_index") {
                    let idx = *idx_num as usize;
                    let st = target_fn.body.statements.get_mut(idx).ok_or_else(|| {
                        format!("stmt_index {} out of bounds in function '{}'", idx, fn_name)
                    })?;
                    let wrap = |e: &mut Expr| {
                        if !matches!(e, Expr::Try(_)) {
                            let inner = std::mem::replace(e, Expr::Literal(Literal::Bool(false)));
                            *e = Expr::Try(Box::new(inner));
                        }
                    };
                    match &mut st.node {
                        Statement::Let { value, .. }
                        | Statement::LetTuple { value, .. }
                        | Statement::Assignment { value, .. }
                        | Statement::IndexAssignment { value, .. }
                        | Statement::Expr(value)
                        | Statement::Return(Some(value)) => wrap(value),
                        _ => {
                            return Err(format!(
                                "Statement at index {} in '{}' has no expression to wrap with '?'",
                                idx, fn_name
                            ));
                        }
                    }
                } else {
                    return Err(
                        "wrap_try requires either 'target' expression or 'stmt_index'".into(),
                    );
                }
            }
            other => return Err(format!("Unknown structural op '{}'", other)),
        }
        applied += 1;
    }

    let formatted = fmt::format_program(&prog);
    let check_tokens = lexer::tokenize(&formatted)
        .map_err(|(m, _)| format!("Formatted output failed lex: {}", m))?;
    let checked_prog = parser::Parser::new(check_tokens)
        .parse_program()
        .map_err(|e| format!("Formatted output failed parse: {}", e.message))?;
    let hash_after = canonical_ast_sha256(&checked_prog);

    if let Err(type_err) = TypeChecker::new().check_program(&checked_prog) {
        return Ok(StructuralPatchReport {
            ok: false,
            ops_applied: applied,
            ast_hash_before: hash_before,
            ast_hash_after: hash_after,
            formatted_source: formatted,
            files_modified: Vec::new(),
            error: Some(format!(
                "Typecheck failed (rolled back): {}",
                type_err.message
            )),
        });
    }

    Ok(StructuralPatchReport {
        ok: true,
        ops_applied: applied,
        ast_hash_before: hash_before,
        ast_hash_after: hash_after,
        formatted_source: formatted,
        files_modified: Vec::new(),
        error: None,
    })
}

fn rename_symbol_in_program(prog: &mut Program, from: &str, to: &str) -> bool {
    let mut changed = false;
    for d in &mut prog.declarations {
        match &mut d.node {
            TopLevelDecl::Fn(f) => {
                if f.name == from {
                    f.name = to.to_string();
                    changed = true;
                }
                for p in &mut f.params {
                    if rename_type_expr(&mut p.type_expr, from, to) {
                        changed = true;
                    }
                }
                if let Some(ref mut rt) = f.return_type
                    && rename_type_expr(rt, from, to)
                {
                    changed = true;
                }
            }
            TopLevelDecl::Task(t) => {
                if t.name == from {
                    t.name = to.to_string();
                    changed = true;
                }
                for p in &mut t.params {
                    if rename_type_expr(&mut p.type_expr, from, to) {
                        changed = true;
                    }
                }
            }
            TopLevelDecl::Struct(s) => {
                if s.name == from {
                    s.name = to.to_string();
                    changed = true;
                }
                for f in &mut s.fields {
                    if rename_type_expr(&mut f.type_expr, from, to) {
                        changed = true;
                    }
                }
            }
            TopLevelDecl::Type(t) => {
                if t.name == from {
                    t.name = to.to_string();
                    changed = true;
                }
                if rename_type_expr(&mut t.type_expr, from, to) {
                    changed = true;
                }
            }
            TopLevelDecl::Interface(i) => {
                if i.name == from {
                    i.name = to.to_string();
                    changed = true;
                }
            }
            TopLevelDecl::Impl(im) => {
                if im.target_type == from {
                    im.target_type = to.to_string();
                    changed = true;
                }
                if im.interface_name.as_deref() == Some(from) {
                    im.interface_name = Some(to.to_string());
                    changed = true;
                }
            }
            _ => {}
        }
        if rename_var_in_decl(&mut d.node, from, to) {
            changed = true;
        }
    }
    changed
}

fn rename_type_expr(ty: &mut TypeExpr, from: &str, to: &str) -> bool {
    let mut changed = false;
    match ty {
        TypeExpr::Simple { name, generics, .. } => {
            if name == from {
                *name = to.to_string();
                changed = true;
            }
            for g in generics {
                if rename_type_expr(g, from, to) {
                    changed = true;
                }
            }
        }
        TypeExpr::Fn { params, ret } => {
            for p in params {
                if rename_type_expr(p, from, to) {
                    changed = true;
                }
            }
            if rename_type_expr(ret, from, to) {
                changed = true;
            }
        }
        TypeExpr::Channel(inner) => {
            if rename_type_expr(inner, from, to) {
                changed = true;
            }
        }
        TypeExpr::Sum(variants) => {
            for v in variants {
                for p in &mut v.parameters {
                    if rename_type_expr(p, from, to) {
                        changed = true;
                    }
                }
            }
        }
        TypeExpr::Product(fields) => {
            for f in fields {
                if rename_type_expr(&mut f.type_expr, from, to) {
                    changed = true;
                }
            }
        }
    }
    changed
}

fn get_str(map: &BTreeMap<String, JsonVal>, key: &str) -> Option<String> {
    match map.get(key) {
        Some(JsonVal::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

fn parse_single_fn(src: &str) -> Result<FnDecl, String> {
    let toks = lexer::tokenize(src).map_err(|(m, _)| format!("Lex error: {}", m))?;
    let prog = parser::Parser::new(toks)
        .parse_program()
        .map_err(|e| format!("Parse error: {}", e.message))?;
    for d in prog.declarations {
        if let TopLevelDecl::Fn(f) = d.node {
            return Ok(f);
        }
    }
    Err("Expected a function declaration".into())
}

fn parse_single_struct(src: &str) -> Result<StructDecl, String> {
    let toks = lexer::tokenize(src).map_err(|(m, _)| format!("Lex error: {}", m))?;
    let prog = parser::Parser::new(toks)
        .parse_program()
        .map_err(|e| format!("Parse error: {}", e.message))?;
    for d in prog.declarations {
        if let TopLevelDecl::Struct(s) = d.node {
            return Ok(s);
        }
    }
    Err("Expected a struct declaration".into())
}

fn find_fn_mut<'a>(prog: &'a mut Program, name: &str) -> Result<&'a mut FnDecl, String> {
    prog.declarations
        .iter_mut()
        .find_map(|d| match &mut d.node {
            TopLevelDecl::Fn(f) if f.name == name => Some(f),
            _ => None,
        })
        .ok_or_else(|| format!("Function '{}' not found", name))
}

fn rename_var_in_decl(decl: &mut TopLevelDecl, from: &str, to: &str) -> bool {
    let mut changed = false;
    match decl {
        TopLevelDecl::Fn(f) => {
            if rename_var_in_block(&mut f.body, from, to) {
                changed = true;
            }
        }
        TopLevelDecl::Task(t) => {
            if rename_var_in_block(&mut t.body, from, to) {
                changed = true;
            }
        }
        TopLevelDecl::Test(t) => {
            if rename_var_in_block(&mut t.body, from, to) {
                changed = true;
            }
        }
        TopLevelDecl::Impl(im) => {
            for m in &mut im.methods {
                if rename_var_in_block(&mut m.body, from, to) {
                    changed = true;
                }
            }
        }
        _ => {}
    }
    changed
}

fn rename_var_in_for_iter(iter: &mut ForIter, from: &str, to: &str) -> bool {
    match iter {
        ForIter::Expr(e) => rename_var_in_expr(e, from, to),
        ForIter::Range { start, end, .. } => {
            let a = rename_var_in_expr(start, from, to);
            let b = rename_var_in_expr(end, from, to);
            a || b
        }
    }
}

fn rename_var_in_block(block: &mut Block, from: &str, to: &str) -> bool {
    let mut changed = false;
    for stmt in &mut block.statements {
        match &mut stmt.node {
            Statement::Let {
                type_expr, value, ..
            } => {
                if let Some(ty) = type_expr
                    && rename_type_expr(ty, from, to)
                {
                    changed = true;
                }
                if rename_var_in_expr(value, from, to) {
                    changed = true;
                }
            }
            Statement::Assignment { value, .. }
            | Statement::Expr(value)
            | Statement::Spawn(value) => {
                if rename_var_in_expr(value, from, to) {
                    changed = true;
                }
            }
            Statement::Return(Some(e)) => {
                if rename_var_in_expr(e, from, to) {
                    changed = true;
                }
            }
            Statement::While { condition, body } => {
                if rename_var_in_expr(condition, from, to) {
                    changed = true;
                }
                if rename_var_in_block(body, from, to) {
                    changed = true;
                }
            }
            Statement::For { iter, body, .. } => {
                if rename_var_in_for_iter(iter, from, to) {
                    changed = true;
                }
                if rename_var_in_block(body, from, to) {
                    changed = true;
                }
            }
            Statement::Sync(b) => {
                if rename_var_in_block(b, from, to) {
                    changed = true;
                }
            }
            _ => {}
        }
    }
    changed
}

fn rename_var_in_expr(expr: &mut Expr, from: &str, to: &str) -> bool {
    let mut changed = false;
    match expr {
        Expr::Variable(n) if n == from => {
            *n = to.to_string();
            changed = true;
        }
        Expr::Call { callee, args, .. } => {
            if rename_var_in_expr(callee, from, to) {
                changed = true;
            }
            for a in args {
                if rename_var_in_expr(a, from, to) {
                    changed = true;
                }
            }
        }
        Expr::FieldAccess { base, .. } | Expr::Try(base) | Expr::NamedArg { value: base, .. } => {
            if rename_var_in_expr(base, from, to) {
                changed = true;
            }
        }
        Expr::Binary { left, right, .. } | Expr::Pipeline { left, right } => {
            if rename_var_in_expr(left, from, to) {
                changed = true;
            }
            if rename_var_in_expr(right, from, to) {
                changed = true;
            }
        }
        Expr::Unary { operand, .. } => {
            if rename_var_in_expr(operand, from, to) {
                changed = true;
            }
        }
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            if rename_var_in_expr(condition, from, to) {
                changed = true;
            }
            if rename_var_in_block(then_branch, from, to) {
                changed = true;
            }
            if let Some(eb) = else_branch
                && rename_var_in_block(eb, from, to)
            {
                changed = true;
            }
        }
        Expr::Block(b) => {
            if rename_var_in_block(b, from, to) {
                changed = true;
            }
        }
        Expr::ListLiteral(items) => {
            for it in items {
                if rename_var_in_expr(it, from, to) {
                    changed = true;
                }
            }
        }
        Expr::Index { base, index } => {
            if rename_var_in_expr(base, from, to) {
                changed = true;
            }
            if rename_var_in_expr(index, from, to) {
                changed = true;
            }
        }
        Expr::StructInit { name, fields } => {
            if name == from {
                *name = to.to_string();
                changed = true;
            }
            for (_, v) in fields {
                if rename_var_in_expr(v, from, to) {
                    changed = true;
                }
            }
        }
        Expr::Path {
            type_name, args, ..
        } => {
            if type_name == from {
                *type_name = to.to_string();
                changed = true;
            }
            if let Some(a_list) = args {
                for a in a_list {
                    if rename_var_in_expr(a, from, to) {
                        changed = true;
                    }
                }
            }
        }
        Expr::Match { target, arms } => {
            if rename_var_in_expr(target, from, to) {
                changed = true;
            }
            for arm in arms {
                if rename_var_in_expr(&mut arm.body, from, to) {
                    changed = true;
                }
            }
        }
        Expr::Lambda { body, .. } => {
            if rename_var_in_expr(body, from, to) {
                changed = true;
            }
        }
        _ => {}
    }
    changed
}

fn parse_single_expr(expr_src: &str) -> Result<Expr, String> {
    let stub = format!("fn __stub() {{\n    let __e = {}\n}}", expr_src);
    let f = parse_single_fn(&stub)?;
    for st in f.body.statements {
        if let Statement::Let { value, .. } = st.node {
            return Ok(value);
        }
    }
    Err(format!("Failed to parse expression '{}'", expr_src))
}

fn replace_expr_in_block(
    block: &mut Block,
    target: &Expr,
    replacement: &Expr,
    replace_all: bool,
) -> usize {
    let mut count = 0usize;
    for st in &mut block.statements {
        match &mut st.node {
            Statement::Let { value, .. }
            | Statement::LetTuple { value, .. }
            | Statement::Assignment { value, .. }
            | Statement::Expr(value)
            | Statement::Spawn(value)
            | Statement::Return(Some(value)) => {
                count += replace_expr_in_expr(value, target, replacement, replace_all);
            }
            Statement::IndexAssignment { index, value, .. } => {
                count += replace_expr_in_expr(index, target, replacement, replace_all);
                if replace_all || count == 0 {
                    count += replace_expr_in_expr(value, target, replacement, replace_all);
                }
            }
            Statement::While { condition, body } => {
                count += replace_expr_in_expr(condition, target, replacement, replace_all);
                if replace_all || count == 0 {
                    count += replace_expr_in_block(body, target, replacement, replace_all);
                }
            }
            Statement::For { iter, body, .. } => {
                match iter {
                    ForIter::Expr(e) => {
                        count += replace_expr_in_expr(e, target, replacement, replace_all);
                    }
                    ForIter::Range { start, end, .. } => {
                        count += replace_expr_in_expr(start, target, replacement, replace_all);
                        if replace_all || count == 0 {
                            count += replace_expr_in_expr(end, target, replacement, replace_all);
                        }
                    }
                }
                if replace_all || count == 0 {
                    count += replace_expr_in_block(body, target, replacement, replace_all);
                }
            }
            Statement::Sync(b) => {
                count += replace_expr_in_block(b, target, replacement, replace_all);
            }
            Statement::Break | Statement::Continue | Statement::Return(None) => {}
        }
        if !replace_all && count > 0 {
            return count;
        }
    }
    count
}

fn replace_expr_in_expr(
    expr: &mut Expr,
    target: &Expr,
    replacement: &Expr,
    replace_all: bool,
) -> usize {
    if *expr == *target {
        *expr = replacement.clone();
        return 1;
    }
    let mut count = 0usize;
    match expr {
        Expr::Binary { left, right, .. } | Expr::Pipeline { left, right } => {
            count += replace_expr_in_expr(left, target, replacement, replace_all);
            if replace_all || count == 0 {
                count += replace_expr_in_expr(right, target, replacement, replace_all);
            }
        }
        Expr::Unary { operand, .. }
        | Expr::Try(operand)
        | Expr::NamedArg { value: operand, .. } => {
            count += replace_expr_in_expr(operand, target, replacement, replace_all);
        }
        Expr::FieldAccess { base, .. } => {
            count += replace_expr_in_expr(base, target, replacement, replace_all);
        }
        Expr::Index { base, index } => {
            count += replace_expr_in_expr(base, target, replacement, replace_all);
            if replace_all || count == 0 {
                count += replace_expr_in_expr(index, target, replacement, replace_all);
            }
        }
        Expr::Call { callee, args, .. } => {
            count += replace_expr_in_expr(callee, target, replacement, replace_all);
            for a in args {
                if !replace_all && count > 0 {
                    break;
                }
                count += replace_expr_in_expr(a, target, replacement, replace_all);
            }
        }
        Expr::Tuple(elems) | Expr::ListLiteral(elems) => {
            for e in elems {
                if !replace_all && count > 0 {
                    break;
                }
                count += replace_expr_in_expr(e, target, replacement, replace_all);
            }
        }
        Expr::StructInit { fields, .. } => {
            for (_, v) in fields {
                if !replace_all && count > 0 {
                    break;
                }
                count += replace_expr_in_expr(v, target, replacement, replace_all);
            }
        }
        Expr::Path {
            args: Some(args), ..
        } => {
            for a in args {
                if !replace_all && count > 0 {
                    break;
                }
                count += replace_expr_in_expr(a, target, replacement, replace_all);
            }
        }
        Expr::Block(b) => {
            count += replace_expr_in_block(b, target, replacement, replace_all);
        }
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            count += replace_expr_in_expr(condition, target, replacement, replace_all);
            if replace_all || count == 0 {
                count += replace_expr_in_block(then_branch, target, replacement, replace_all);
            }
            if (replace_all || count == 0)
                && let Some(eb) = else_branch
            {
                count += replace_expr_in_block(eb, target, replacement, replace_all);
            }
        }
        Expr::Match { target: mt, arms } => {
            count += replace_expr_in_expr(mt, target, replacement, replace_all);
            for arm in arms {
                if !replace_all && count > 0 {
                    break;
                }
                count += replace_expr_in_expr(&mut arm.body, target, replacement, replace_all);
            }
        }
        Expr::Lambda { body, .. } => {
            count += replace_expr_in_expr(body, target, replacement, replace_all);
        }
        _ => {}
    }
    count
}
