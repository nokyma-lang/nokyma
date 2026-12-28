//! Canonical AST JSON serialization (`nokymac ast --json`) and zero-syntax-error
//! structural AST patching (`nokymac patch --ops ops.json`, Phase 45 #216).

use crate::fmt;
use crate::frontend::ast::*;
use crate::frontend::{lexer, parser};
use crate::mcp::introspect::format_type_expr;
use crate::pkg::ast_hash::canonical_ast_sha256;
use crate::semantic::typecheck::TypeChecker;
use nokyma_json::{JsonVal, parse_json_str};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Report returned by [`apply_structural_ops_file`].
#[derive(Debug, Clone)]
pub struct StructuralPatchReport {
    pub ok: bool,
    pub ops_applied: usize,
    pub ast_hash_before: String,
    pub ast_hash_after: String,
    pub formatted_source: String,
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
        if let Some(ref e) = self.error {
            obj.insert("error".into(), JsonVal::Str(e.clone()));
        }
        JsonVal::Obj(obj).to_canonical_string()
    }
}

/// Emits a deterministic, span-annotated canonical JSON representation of a `.nk` source file's AST.
pub fn emit_canonical_ast_json_from_source(source: &str) -> Result<String, String> {
    let tokens = lexer::tokenize(source)
        .map_err(|(m, span)| format!("Lex error at {}..{}: {}", span.start, span.end, m))?;
    let prog = parser::Parser::new(tokens).parse_program().map_err(|e| {
        format!(
            "Parse error at {}..{}: {}",
            e.span.start, e.span.end, e.message
        )
    })?;
    Ok(program_to_canonical_json(&prog))
}

/// Emits canonical AST JSON for a `.nk` file on disk.
pub fn emit_canonical_ast_json_file(path: &Path) -> Result<String, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("Could not read '{}': {}", path.display(), e))?;
    emit_canonical_ast_json_from_source(&src)
}

/// Converts a parsed [`Program`] into deterministic canonical JSON with spans and `ast_hash`.
pub fn program_to_canonical_json(prog: &Program) -> String {
    let mut root = BTreeMap::new();
    root.insert("schema".into(), JsonVal::Str("nokyma.ast.v1".into()));
    root.insert("ast_hash".into(), JsonVal::Str(canonical_ast_sha256(prog)));
    let decls: Vec<JsonVal> = prog.declarations.iter().map(spanned_decl_to_json).collect();
    root.insert("declarations".into(), JsonVal::Arr(decls));
    JsonVal::Obj(root).to_canonical_string()
}

fn span_to_json(span: &Span) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert("start".into(), JsonVal::Num(span.start as f64));
    m.insert("end".into(), JsonVal::Num(span.end as f64));
    JsonVal::Obj(m)
}

fn spanned_decl_to_json(d: &Spanned<TopLevelDecl>) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert("span".into(), span_to_json(&d.span));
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
            m.insert(
                "generics".into(),
                JsonVal::Arr(s.generics.iter().cloned().map(JsonVal::Str).collect()),
            );
            let fields: Vec<JsonVal> = s
                .fields
                .iter()
                .map(|f| {
                    let mut fm = BTreeMap::new();
                    fm.insert("name".into(), JsonVal::Str(f.name.clone()));
                    fm.insert("type".into(), JsonVal::Str(format_type_expr(&f.type_expr)));
                    fm.insert("has_where".into(), JsonVal::Bool(f.constraint.is_some()));
                    JsonVal::Obj(fm)
                })
                .collect();
            m.insert("fields".into(), JsonVal::Arr(fields));
        }
        TopLevelDecl::Type(t) => {
            m.insert("kind".into(), JsonVal::Str("type".into()));
            m.insert("name".into(), JsonVal::Str(t.name.clone()));
            m.insert("type".into(), JsonVal::Str(format_type_expr(&t.type_expr)));
            m.insert("has_where".into(), JsonVal::Bool(t.refinement.is_some()));
        }
        TopLevelDecl::Interface(i) => {
            m.insert("kind".into(), JsonVal::Str("interface".into()));
            m.insert("name".into(), JsonVal::Str(i.name.clone()));
            let methods = i
                .methods
                .iter()
                .map(|im| JsonVal::Str(im.name.clone()))
                .collect();
            m.insert("methods".into(), JsonVal::Arr(methods));
        }
        TopLevelDecl::Impl(imp) => {
            m.insert("kind".into(), JsonVal::Str("impl".into()));
            m.insert("target".into(), JsonVal::Str(imp.target_type.clone()));
            if let Some(ref iface) = imp.interface_name {
                m.insert("interface".into(), JsonVal::Str(iface.clone()));
            }
            let methods = imp
                .methods
                .iter()
                .map(|f| JsonVal::Str(f.name.clone()))
                .collect();
            m.insert("methods".into(), JsonVal::Arr(methods));
        }
        TopLevelDecl::Fn(f) => {
            m.insert("kind".into(), JsonVal::Str("fn".into()));
            m.insert("name".into(), JsonVal::Str(f.name.clone()));
            m.insert(
                "generics".into(),
                JsonVal::Arr(f.generics.iter().cloned().map(JsonVal::Str).collect()),
            );
            let params: Vec<JsonVal> = f
                .params
                .iter()
                .map(|p| {
                    let mut pm = BTreeMap::new();
                    pm.insert("name".into(), JsonVal::Str(p.name.clone()));
                    pm.insert("type".into(), JsonVal::Str(format_type_expr(&p.type_expr)));
                    pm.insert(
                        "has_default".into(),
                        JsonVal::Bool(p.default_value.is_some()),
                    );
                    JsonVal::Obj(pm)
                })
                .collect();
            m.insert("params".into(), JsonVal::Arr(params));
            if let Some(ref rt) = f.return_type {
                m.insert("return_type".into(), JsonVal::Str(format_type_expr(rt)));
            }
            m.insert(
                "contracts_count".into(),
                JsonVal::Num(f.contracts.len() as f64),
            );
            m.insert(
                "statements_count".into(),
                JsonVal::Num(f.body.statements.len() as f64),
            );
        }
        TopLevelDecl::Task(t) => {
            m.insert("kind".into(), JsonVal::Str("task".into()));
            m.insert("name".into(), JsonVal::Str(t.name.clone()));
        }
        TopLevelDecl::Test(t) => {
            m.insert("kind".into(), JsonVal::Str("test".into()));
            m.insert("name".into(), JsonVal::Str(t.name.clone()));
        }
    }
    JsonVal::Obj(m)
}

/// Applies typed structural AST patch operations atomically to `path`, formats canonically,
/// and typechecks before writing to disk (fail-closed rollback on any error).
pub fn apply_structural_ops_file(
    path: &Path,
    ops_json: &str,
) -> Result<StructuralPatchReport, String> {
    let original = fs::read_to_string(path)
        .map_err(|e| format!("Could not read '{}': {}", path.display(), e))?;
    let report = apply_structural_ops_source(&original, ops_json)?;
    if report.ok {
        fs::write(path, &report.formatted_source)
            .map_err(|e| format!("Could not write '{}': {}", path.display(), e))?;
    }
    Ok(report)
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
    let ops_arr = match parsed_ops {
        JsonVal::Arr(arr) => arr,
        JsonVal::Obj(ref m) => match m.get("ops") {
            Some(JsonVal::Arr(arr)) => arr.clone(),
            _ => return Err("Expected JSON array of ops or object with 'ops' array".into()),
        },
        _ => return Err("Expected JSON array of ops".into()),
    };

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
        error: None,
    })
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
    Err("Expected a 'fn' declaration".into())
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
    Err("Expected a 'struct' declaration".into())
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

fn rename_var_in_decl(decl: &mut TopLevelDecl, from: &str, to: &str) {
    match decl {
        TopLevelDecl::Fn(f) => rename_var_in_block(&mut f.body, from, to),
        TopLevelDecl::Task(t) => rename_var_in_block(&mut t.body, from, to),
        TopLevelDecl::Test(t) => rename_var_in_block(&mut t.body, from, to),
        TopLevelDecl::Impl(imp) => {
            for m in &mut imp.methods {
                rename_var_in_block(&mut m.body, from, to);
            }
        }
        _ => {}
    }
}

fn rename_var_in_block(block: &mut Block, from: &str, to: &str) {
    for st in &mut block.statements {
        match &mut st.node {
            Statement::Let { value, .. }
            | Statement::Assignment { value, .. }
            | Statement::Expr(value)
            | Statement::Spawn(value) => rename_var_in_expr(value, from, to),
            Statement::Return(Some(e)) => rename_var_in_expr(e, from, to),
            Statement::While { condition, body } => {
                rename_var_in_expr(condition, from, to);
                rename_var_in_block(body, from, to);
            }
            Statement::For { iter, body, .. } => {
                match iter {
                    ForIter::Expr(e) => rename_var_in_expr(e, from, to),
                    ForIter::Range { start, end, .. } => {
                        rename_var_in_expr(start, from, to);
                        rename_var_in_expr(end, from, to);
                    }
                }
                rename_var_in_block(body, from, to);
            }
            Statement::Sync(b) => rename_var_in_block(b, from, to),
            Statement::Return(None) | Statement::Break | Statement::Continue => {}
        }
    }
}

fn rename_var_in_expr(expr: &mut Expr, from: &str, to: &str) {
    match expr {
        Expr::Variable(v) => {
            if v == from {
                *v = to.to_string();
            }
        }
        Expr::Call { callee, args, .. } => {
            rename_var_in_expr(callee, from, to);
            for a in args {
                rename_var_in_expr(a, from, to);
            }
        }
        Expr::NamedArg { value, .. } => rename_var_in_expr(value, from, to),
        Expr::FieldAccess { base, .. } => rename_var_in_expr(base, from, to),
        Expr::Pipeline { left, right } | Expr::Binary { left, right, .. } => {
            rename_var_in_expr(left, from, to);
            rename_var_in_expr(right, from, to);
        }
        Expr::Unary { operand, .. } | Expr::Try(operand) => rename_var_in_expr(operand, from, to),
        Expr::Block(b) => rename_var_in_block(b, from, to),
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            rename_var_in_expr(condition, from, to);
            rename_var_in_block(then_branch, from, to);
            if let Some(eb) = else_branch {
                rename_var_in_block(eb, from, to);
            }
        }
        Expr::Match { target, arms } => {
            rename_var_in_expr(target, from, to);
            for arm in arms {
                rename_var_in_expr(&mut arm.body, from, to);
            }
        }
        Expr::StructInit { fields, .. } => {
            for (_, v) in fields {
                rename_var_in_expr(v, from, to);
            }
        }
        Expr::ListLiteral(elems) => {
            for e in elems {
                rename_var_in_expr(e, from, to);
            }
        }
        Expr::Index { base, index } => {
            rename_var_in_expr(base, from, to);
            rename_var_in_expr(index, from, to);
        }
        Expr::Path { args, .. } => {
            if let Some(arg_list) = args {
                for a in arg_list {
                    rename_var_in_expr(a, from, to);
                }
            }
        }
        Expr::Lambda { body, .. } => rename_var_in_expr(body, from, to),
        Expr::Literal(_) => {}
    }
}
