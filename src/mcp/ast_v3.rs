//! Deep AST v3 (`nokyma.ast.v3`) serialization with full expression trees & resolved static types,
//! plus deterministic `nokymac ast --from-json` reconstruction (`source -> AST v3 -> canonical source`).

use crate::fmt;
use crate::frontend::ast::*;
use crate::frontend::{lexer, parser};
use crate::mcp::introspect::format_type_expr;
use nokyma_json::{JsonVal, parse_json_str};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Type environment collected from a `Program` for static type annotation of AST v3 nodes.
pub struct AstTypeIndex {
    pub fn_returns: BTreeMap<String, String>,
    pub struct_fields: BTreeMap<String, BTreeMap<String, String>>,
    pub type_aliases: BTreeMap<String, String>,
}

impl AstTypeIndex {
    pub fn from_program(prog: &Program) -> Self {
        let mut fn_returns = BTreeMap::new();
        let mut struct_fields = BTreeMap::new();
        let mut type_aliases = BTreeMap::new();

        for decl in &prog.declarations {
            match &decl.node {
                TopLevelDecl::Fn(f) => {
                    let ret = f
                        .return_type
                        .as_ref()
                        .map(format_type_expr)
                        .unwrap_or_else(|| "Unit".into());
                    fn_returns.insert(f.name.clone(), ret);
                }
                TopLevelDecl::Struct(s) => {
                    let mut fm = BTreeMap::new();
                    for f in &s.fields {
                        fm.insert(f.name.clone(), format_type_expr(&f.type_expr));
                    }
                    struct_fields.insert(s.name.clone(), fm);
                }
                TopLevelDecl::Type(t) => {
                    type_aliases.insert(t.name.clone(), format_type_expr(&t.type_expr));
                }
                TopLevelDecl::Impl(im) => {
                    for m in &im.methods {
                        let ret = m
                            .return_type
                            .as_ref()
                            .map(format_type_expr)
                            .unwrap_or_else(|| "Unit".into());
                        fn_returns.insert(format!("{}.{}", im.target_type, m.name), ret);
                    }
                }
                _ => {}
            }
        }

        // Common stdlib return types for richer AST v3 annotations
        for (name, ret) in [
            ("to_string", "String"),
            ("to_int", "Int"),
            ("to_float", "Float"),
            ("str_trim", "String"),
            ("str_to_upper", "String"),
            ("str_to_lower", "String"),
            ("str_replace", "String"),
            ("str_contains", "Bool"),
            ("str_starts_with", "Bool"),
            ("str_ends_with", "Bool"),
            ("json_encode", "String"),
            ("json_valid", "Bool"),
            ("map_new", "Map[String, Unknown]"),
            ("list_push", "List[Unknown]"),
            ("assert", "Unit"),
            ("print", "Unit"),
        ] {
            fn_returns
                .entry(name.to_string())
                .or_insert_with(|| ret.to_string());
        }

        Self {
            fn_returns,
            struct_fields,
            type_aliases,
        }
    }

    pub fn infer_expr_type(&self, expr: &Expr, env: &BTreeMap<String, String>) -> String {
        match expr {
            Expr::Literal(Literal::Int(_)) => "Int".into(),
            Expr::Literal(Literal::Float(_)) => "Float".into(),
            Expr::Literal(Literal::Bool(_)) => "Bool".into(),
            Expr::Literal(Literal::String(_)) => "String".into(),
            Expr::Variable(v) => env.get(v).cloned().unwrap_or_else(|| "Unknown".into()),
            Expr::Tuple(elems) => {
                let parts: Vec<String> =
                    elems.iter().map(|e| self.infer_expr_type(e, env)).collect();
                format!("({})", parts.join(", "))
            }
            Expr::ListLiteral(elems) => {
                let inner = elems
                    .first()
                    .map(|e| self.infer_expr_type(e, env))
                    .unwrap_or_else(|| "Unknown".into());
                format!("List[{}]", inner)
            }
            Expr::StructInit { name, .. } => name.clone(),
            Expr::StructUpdate { base, .. } => self.infer_expr_type(base, env),
            Expr::Unary { op, operand } => match op {
                UnaryOp::Not => "Bool".into(),
                UnaryOp::Neg => self.infer_expr_type(operand, env),
            },
            Expr::Binary { op, left, right } => match op {
                BinaryOp::Eq
                | BinaryOp::Neq
                | BinaryOp::Lt
                | BinaryOp::Lte
                | BinaryOp::Gt
                | BinaryOp::Gte
                | BinaryOp::And
                | BinaryOp::Or => "Bool".into(),
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                    let lt = self.infer_expr_type(left, env);
                    if lt != "Unknown" {
                        lt
                    } else {
                        self.infer_expr_type(right, env)
                    }
                }
            },
            Expr::FieldAccess { base, field } => {
                let bt = self.infer_expr_type(base, env);
                if field == "length" {
                    return "Int".into();
                }
                if bt.starts_with('(')
                    && bt.ends_with(')')
                    && let Ok(idx) = field.parse::<usize>()
                {
                    let inner = &bt[1..bt.len() - 1];
                    let parts: Vec<&str> = inner.split(',').map(|s| s.trim()).collect();
                    if let Some(t) = parts.get(idx) {
                        return (*t).to_string();
                    }
                }
                if let Some(fields) = self.struct_fields.get(&bt)
                    && let Some(ft) = fields.get(field)
                {
                    return ft.clone();
                }
                "Unknown".into()
            }
            Expr::Index { base, .. } => {
                let bt = self.infer_expr_type(base, env);
                if let Some(inner) = bt.strip_prefix("List[").and_then(|s| s.strip_suffix(']')) {
                    return inner.to_string();
                }
                if let Some(inner) = bt.strip_prefix("Map[").and_then(|s| s.strip_suffix(']'))
                    && let Some((_, v)) = inner.split_once(',')
                {
                    return v.trim().to_string();
                }
                "Unknown".into()
            }
            Expr::Call { callee, .. } => match &**callee {
                Expr::Variable(n) => self
                    .fn_returns
                    .get(n)
                    .cloned()
                    .unwrap_or_else(|| "Unknown".into()),
                Expr::FieldAccess { base, field } => {
                    if field == "len" {
                        return "Int".into();
                    }
                    let bt = self.infer_expr_type(base, env);
                    self.fn_returns
                        .get(&format!("{}.{}", bt, field))
                        .cloned()
                        .unwrap_or_else(|| "Unknown".into())
                }
                _ => "Unknown".into(),
            },
            Expr::Path { type_name, .. } => type_name.clone(),
            Expr::If {
                then_branch,
                else_branch,
                ..
            } => {
                let t1 = self.infer_block_type(then_branch, env);
                if t1 != "Unknown" && t1 != "Unit" {
                    t1
                } else if let Some(eb) = else_branch {
                    self.infer_block_type(eb, env)
                } else {
                    "Unit".into()
                }
            }
            Expr::Block(b) => self.infer_block_type(b, env),
            Expr::Match { arms, .. } => arms
                .first()
                .map(|a| self.infer_expr_type(&a.body, env))
                .unwrap_or_else(|| "Unknown".into()),
            Expr::Try(inner) => {
                let it = self.infer_expr_type(inner, env);
                if let Some(rest) = it.strip_prefix("Result[").and_then(|s| s.strip_suffix(']'))
                    && let Some((ok_ty, _)) = rest.split_once(',')
                {
                    return ok_ty.trim().to_string();
                }
                if let Some(rest) = it.strip_prefix("Option[").and_then(|s| s.strip_suffix(']')) {
                    return rest.trim().to_string();
                }
                it
            }
            Expr::Pipeline { right, .. } => self.infer_expr_type(right, env),
            Expr::NamedArg { value, .. } => self.infer_expr_type(value, env),
            Expr::Lambda { .. } => "Fn".into(),
        }
    }

    fn infer_block_type(&self, block: &Block, env: &BTreeMap<String, String>) -> String {
        let mut local = env.clone();
        let mut last = "Unit".to_string();
        for st in &block.statements {
            match &st.node {
                Statement::Let {
                    name,
                    type_expr,
                    value,
                    ..
                } => {
                    let ty = type_expr
                        .as_ref()
                        .map(format_type_expr)
                        .unwrap_or_else(|| self.infer_expr_type(value, &local));
                    local.insert(name.clone(), ty);
                    last = "Unit".into();
                }
                Statement::Expr(e) | Statement::Return(Some(e)) => {
                    last = self.infer_expr_type(e, &local);
                }
                _ => {
                    last = "Unit".into();
                }
            }
        }
        last
    }
}

fn binary_op_str(op: &BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        BinaryOp::Eq => "==",
        BinaryOp::Neq => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Lte => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Gte => ">=",
        BinaryOp::And => "and",
        BinaryOp::Or => "or",
    }
}

fn unary_op_str(op: &UnaryOp) -> &'static str {
    match op {
        UnaryOp::Neg => "-",
        UnaryOp::Not => "not",
    }
}

fn pattern_to_json(pat: &Pattern) -> JsonVal {
    let mut m = BTreeMap::new();
    match pat {
        Pattern::Wildcard => {
            m.insert("kind".into(), JsonVal::Str("wildcard".into()));
        }
        Pattern::Variable(v) => {
            m.insert("kind".into(), JsonVal::Str("var".into()));
            m.insert("name".into(), JsonVal::Str(v.clone()));
        }
        Pattern::Literal(l) => {
            m.insert("kind".into(), JsonVal::Str("literal".into()));
            m.insert("literal".into(), literal_to_json(l));
        }
        Pattern::Variant {
            enum_name,
            name,
            subpatterns,
        } => {
            m.insert("kind".into(), JsonVal::Str("variant".into()));
            if let Some(en) = enum_name {
                m.insert("enum_name".into(), JsonVal::Str(en.clone()));
            }
            m.insert("variant_name".into(), JsonVal::Str(name.clone()));
            m.insert(
                "subpatterns".into(),
                JsonVal::Arr(subpatterns.iter().map(pattern_to_json).collect()),
            );
        }
    }
    JsonVal::Obj(m)
}

fn literal_to_json(lit: &Literal) -> JsonVal {
    let mut m = BTreeMap::new();
    match lit {
        Literal::Int(n) => {
            m.insert("lit_type".into(), JsonVal::Str("Int".into()));
            m.insert("value".into(), JsonVal::Num(*n as f64));
        }
        Literal::Float(f) => {
            m.insert("lit_type".into(), JsonVal::Str("Float".into()));
            m.insert("value".into(), JsonVal::Num(*f));
        }
        Literal::Bool(b) => {
            m.insert("lit_type".into(), JsonVal::Str("Bool".into()));
            m.insert("value".into(), JsonVal::Bool(*b));
        }
        Literal::String(s) => {
            m.insert("lit_type".into(), JsonVal::Str("String".into()));
            m.insert("value".into(), JsonVal::Str(s.clone()));
        }
    }
    JsonVal::Obj(m)
}

/// Serializes an [`Expr`] recursively into a `nokyma.ast.v3` JSON node with `resolved_type`.
pub fn expr_to_v3_json(
    expr: &Expr,
    env: &BTreeMap<String, String>,
    index: &AstTypeIndex,
) -> JsonVal {
    let mut m = BTreeMap::new();
    m.insert(
        "resolved_type".into(),
        JsonVal::Str(index.infer_expr_type(expr, env)),
    );
    match expr {
        Expr::Literal(l) => {
            m.insert("kind".into(), JsonVal::Str("literal".into()));
            m.insert("literal".into(), literal_to_json(l));
        }
        Expr::Variable(v) => {
            m.insert("kind".into(), JsonVal::Str("var".into()));
            m.insert("name".into(), JsonVal::Str(v.clone()));
        }
        Expr::Tuple(elems) => {
            m.insert("kind".into(), JsonVal::Str("tuple".into()));
            m.insert(
                "elements".into(),
                JsonVal::Arr(
                    elems
                        .iter()
                        .map(|e| expr_to_v3_json(e, env, index))
                        .collect(),
                ),
            );
        }
        Expr::ListLiteral(elems) => {
            m.insert("kind".into(), JsonVal::Str("list".into()));
            m.insert(
                "elements".into(),
                JsonVal::Arr(
                    elems
                        .iter()
                        .map(|e| expr_to_v3_json(e, env, index))
                        .collect(),
                ),
            );
        }
        Expr::Binary { op, left, right } => {
            m.insert("kind".into(), JsonVal::Str("binary".into()));
            m.insert("op".into(), JsonVal::Str(binary_op_str(op).into()));
            m.insert("left".into(), expr_to_v3_json(left, env, index));
            m.insert("right".into(), expr_to_v3_json(right, env, index));
        }
        Expr::Unary { op, operand } => {
            m.insert("kind".into(), JsonVal::Str("unary".into()));
            m.insert("op".into(), JsonVal::Str(unary_op_str(op).into()));
            m.insert("operand".into(), expr_to_v3_json(operand, env, index));
        }
        Expr::Call {
            callee,
            type_args,
            args,
        } => {
            m.insert("kind".into(), JsonVal::Str("call".into()));
            m.insert("callee".into(), expr_to_v3_json(callee, env, index));
            if !type_args.is_empty() {
                m.insert(
                    "type_args".into(),
                    JsonVal::Arr(
                        type_args
                            .iter()
                            .map(|t| JsonVal::Str(format_type_expr(t)))
                            .collect(),
                    ),
                );
            }
            m.insert(
                "args".into(),
                JsonVal::Arr(
                    args.iter()
                        .map(|a| expr_to_v3_json(a, env, index))
                        .collect(),
                ),
            );
        }
        Expr::NamedArg { name, value } => {
            m.insert("kind".into(), JsonVal::Str("named_arg".into()));
            m.insert("name".into(), JsonVal::Str(name.clone()));
            m.insert("value".into(), expr_to_v3_json(value, env, index));
        }
        Expr::FieldAccess { base, field } => {
            m.insert("kind".into(), JsonVal::Str("field_access".into()));
            m.insert("base".into(), expr_to_v3_json(base, env, index));
            m.insert("field".into(), JsonVal::Str(field.clone()));
        }
        Expr::Index { base, index: idx } => {
            m.insert("kind".into(), JsonVal::Str("index".into()));
            m.insert("base".into(), expr_to_v3_json(base, env, index));
            m.insert("index".into(), expr_to_v3_json(idx, env, index));
        }
        Expr::Pipeline { left, right } => {
            m.insert("kind".into(), JsonVal::Str("pipeline".into()));
            m.insert("left".into(), expr_to_v3_json(left, env, index));
            m.insert("right".into(), expr_to_v3_json(right, env, index));
        }
        Expr::Try(inner) => {
            m.insert("kind".into(), JsonVal::Str("try".into()));
            m.insert("expr".into(), expr_to_v3_json(inner, env, index));
        }
        Expr::StructInit { name, fields } => {
            m.insert("kind".into(), JsonVal::Str("struct_init".into()));
            m.insert("name".into(), JsonVal::Str(name.clone()));
            let fs: Vec<JsonVal> = fields
                .iter()
                .map(|(fnm, fv)| {
                    let mut fm = BTreeMap::new();
                    fm.insert("name".into(), JsonVal::Str(fnm.clone()));
                    fm.insert("value".into(), expr_to_v3_json(fv, env, index));
                    JsonVal::Obj(fm)
                })
                .collect();
            m.insert("fields".into(), JsonVal::Arr(fs));
        }
        Expr::StructUpdate { base, updates } => {
            m.insert("kind".into(), JsonVal::Str("struct_update".into()));
            m.insert("base".into(), expr_to_v3_json(base, env, index));
            let fs: Vec<JsonVal> = updates
                .iter()
                .map(|(fnm, fv)| {
                    let mut fm = BTreeMap::new();
                    fm.insert("name".into(), JsonVal::Str(fnm.clone()));
                    fm.insert("value".into(), expr_to_v3_json(fv, env, index));
                    JsonVal::Obj(fm)
                })
                .collect();
            m.insert("updates".into(), JsonVal::Arr(fs));
        }
        Expr::Path {
            type_name,
            member,
            args,
        } => {
            m.insert("kind".into(), JsonVal::Str("path".into()));
            m.insert("type_name".into(), JsonVal::Str(type_name.clone()));
            m.insert("member".into(), JsonVal::Str(member.clone()));
            if let Some(arg_list) = args {
                m.insert(
                    "args".into(),
                    JsonVal::Arr(
                        arg_list
                            .iter()
                            .map(|a| expr_to_v3_json(a, env, index))
                            .collect(),
                    ),
                );
            }
        }
        Expr::Block(b) => {
            m.insert("kind".into(), JsonVal::Str("block".into()));
            let mut local = env.clone();
            m.insert(
                "statements".into(),
                JsonVal::Arr(
                    b.statements
                        .iter()
                        .map(|s| stmt_to_v3_json(s, &mut local, index))
                        .collect(),
                ),
            );
        }
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            m.insert("kind".into(), JsonVal::Str("if".into()));
            m.insert("condition".into(), expr_to_v3_json(condition, env, index));
            let mut then_env = env.clone();
            m.insert(
                "then_statements".into(),
                JsonVal::Arr(
                    then_branch
                        .statements
                        .iter()
                        .map(|s| stmt_to_v3_json(s, &mut then_env, index))
                        .collect(),
                ),
            );
            if let Some(eb) = else_branch {
                let mut else_env = env.clone();
                m.insert(
                    "else_statements".into(),
                    JsonVal::Arr(
                        eb.statements
                            .iter()
                            .map(|s| stmt_to_v3_json(s, &mut else_env, index))
                            .collect(),
                    ),
                );
            }
        }
        Expr::Match { target, arms } => {
            m.insert("kind".into(), JsonVal::Str("match".into()));
            m.insert("target".into(), expr_to_v3_json(target, env, index));
            let arm_vals: Vec<JsonVal> = arms
                .iter()
                .map(|arm| {
                    let mut am = BTreeMap::new();
                    am.insert("pattern".into(), pattern_to_json(&arm.pattern));
                    am.insert("body".into(), expr_to_v3_json(&arm.body, env, index));
                    JsonVal::Obj(am)
                })
                .collect();
            m.insert("arms".into(), JsonVal::Arr(arm_vals));
        }
        Expr::Lambda { params, body } => {
            m.insert("kind".into(), JsonVal::Str("lambda".into()));
            let mut lam_env = env.clone();
            let ps: Vec<JsonVal> = params
                .iter()
                .map(|p| {
                    let tstr = format_type_expr(&p.type_expr);
                    lam_env.insert(p.name.clone(), tstr.clone());
                    let mut pm = BTreeMap::new();
                    pm.insert("name".into(), JsonVal::Str(p.name.clone()));
                    pm.insert("type".into(), JsonVal::Str(tstr));
                    JsonVal::Obj(pm)
                })
                .collect();
            m.insert("params".into(), JsonVal::Arr(ps));
            m.insert("body".into(), expr_to_v3_json(body, &lam_env, index));
        }
    }
    JsonVal::Obj(m)
}

/// Serializes a [`Spanned<Statement>`] with full expression trees & resolved static types.
pub fn stmt_to_v3_json(
    st: &Spanned<Statement>,
    env: &mut BTreeMap<String, String>,
    index: &AstTypeIndex,
) -> JsonVal {
    let mut m = BTreeMap::new();
    let mut sp = BTreeMap::new();
    sp.insert("start".into(), JsonVal::Num(st.span.start as f64));
    sp.insert("end".into(), JsonVal::Num(st.span.end as f64));
    m.insert("span".into(), JsonVal::Obj(sp));

    let mut calls = BTreeSet::new();
    match &st.node {
        Statement::Let {
            name,
            mutable,
            type_expr,
            value,
        } => {
            let val_ty = type_expr
                .as_ref()
                .map(format_type_expr)
                .unwrap_or_else(|| index.infer_expr_type(value, env));
            m.insert("kind".into(), JsonVal::Str("let".into()));
            m.insert("name".into(), JsonVal::Str(name.clone()));
            m.insert("mutable".into(), JsonVal::Bool(*mutable));
            if let Some(ty) = type_expr {
                m.insert("type".into(), JsonVal::Str(format_type_expr(ty)));
            }
            m.insert("resolved_type".into(), JsonVal::Str(val_ty.clone()));
            m.insert("value".into(), expr_to_v3_json(value, env, index));
            collect_calls_expr(value, &mut calls);
            if name != "_" {
                env.insert(name.clone(), val_ty);
            }
        }
        Statement::LetTuple {
            names,
            mutable,
            type_expr,
            value,
        } => {
            let val_ty = type_expr
                .as_ref()
                .map(format_type_expr)
                .unwrap_or_else(|| index.infer_expr_type(value, env));
            m.insert("kind".into(), JsonVal::Str("let_tuple".into()));
            m.insert(
                "names".into(),
                JsonVal::Arr(names.iter().cloned().map(JsonVal::Str).collect()),
            );
            m.insert("mutable".into(), JsonVal::Bool(*mutable));
            if let Some(ty) = type_expr {
                m.insert("type".into(), JsonVal::Str(format_type_expr(ty)));
            }
            m.insert("resolved_type".into(), JsonVal::Str(val_ty.clone()));
            m.insert("value".into(), expr_to_v3_json(value, env, index));
            collect_calls_expr(value, &mut calls);
            if val_ty.starts_with('(') && val_ty.ends_with(')') {
                let parts: Vec<&str> = val_ty[1..val_ty.len() - 1]
                    .split(',')
                    .map(|s| s.trim())
                    .collect();
                for (i, n) in names.iter().enumerate() {
                    if n != "_"
                        && let Some(t) = parts.get(i)
                    {
                        env.insert(n.clone(), (*t).to_string());
                    }
                }
            }
        }
        Statement::Assignment { target, value } => {
            m.insert("kind".into(), JsonVal::Str("assign".into()));
            m.insert("target".into(), JsonVal::Str(target.clone()));
            m.insert("value".into(), expr_to_v3_json(value, env, index));
            collect_calls_expr(value, &mut calls);
        }
        Statement::IndexAssignment {
            target,
            index: idx,
            value,
        } => {
            m.insert("kind".into(), JsonVal::Str("index_assign".into()));
            m.insert("target".into(), JsonVal::Str(target.clone()));
            m.insert("index".into(), expr_to_v3_json(idx, env, index));
            m.insert("value".into(), expr_to_v3_json(value, env, index));
            collect_calls_expr(idx, &mut calls);
            collect_calls_expr(value, &mut calls);
        }
        Statement::While { condition, body } => {
            m.insert("kind".into(), JsonVal::Str("while".into()));
            m.insert("condition".into(), expr_to_v3_json(condition, env, index));
            let mut inner_env = env.clone();
            m.insert(
                "statements".into(),
                JsonVal::Arr(
                    body.statements
                        .iter()
                        .map(|s| stmt_to_v3_json(s, &mut inner_env, index))
                        .collect(),
                ),
            );
            collect_calls_expr(condition, &mut calls);
        }
        Statement::For {
            pattern,
            iter,
            body,
        } => {
            m.insert("kind".into(), JsonVal::Str("for".into()));
            match pattern {
                ForPattern::Ident(n) => {
                    m.insert("pattern_kind".into(), JsonVal::Str("ident".into()));
                    m.insert("pattern".into(), JsonVal::Str(n.clone()));
                }
                ForPattern::Tuple(k, v) => {
                    m.insert("pattern_kind".into(), JsonVal::Str("tuple".into()));
                    m.insert(
                        "pattern".into(),
                        JsonVal::Arr(vec![JsonVal::Str(k.clone()), JsonVal::Str(v.clone())]),
                    );
                }
            }
            match iter {
                ForIter::Expr(e) => {
                    m.insert("iter_kind".into(), JsonVal::Str("expr".into()));
                    m.insert("iter".into(), expr_to_v3_json(e, env, index));
                    collect_calls_expr(e, &mut calls);
                }
                ForIter::Range {
                    start,
                    end,
                    inclusive,
                } => {
                    m.insert("iter_kind".into(), JsonVal::Str("range".into()));
                    m.insert("start".into(), expr_to_v3_json(start, env, index));
                    m.insert("end".into(), expr_to_v3_json(end, env, index));
                    m.insert("inclusive".into(), JsonVal::Bool(*inclusive));
                    collect_calls_expr(start, &mut calls);
                    collect_calls_expr(end, &mut calls);
                }
            }
            let mut inner_env = env.clone();
            m.insert(
                "statements".into(),
                JsonVal::Arr(
                    body.statements
                        .iter()
                        .map(|s| stmt_to_v3_json(s, &mut inner_env, index))
                        .collect(),
                ),
            );
        }
        Statement::Return(opt) => {
            m.insert("kind".into(), JsonVal::Str("return".into()));
            if let Some(e) = opt {
                m.insert(
                    "resolved_type".into(),
                    JsonVal::Str(index.infer_expr_type(e, env)),
                );
                m.insert("value".into(), expr_to_v3_json(e, env, index));
                collect_calls_expr(e, &mut calls);
            }
        }
        Statement::Expr(e) => {
            m.insert("kind".into(), JsonVal::Str("expr".into()));
            m.insert(
                "resolved_type".into(),
                JsonVal::Str(index.infer_expr_type(e, env)),
            );
            m.insert("expr".into(), expr_to_v3_json(e, env, index));
            collect_calls_expr(e, &mut calls);
        }
        Statement::Sync(b) => {
            m.insert("kind".into(), JsonVal::Str("sync".into()));
            let mut inner_env = env.clone();
            m.insert(
                "statements".into(),
                JsonVal::Arr(
                    b.statements
                        .iter()
                        .map(|s| stmt_to_v3_json(s, &mut inner_env, index))
                        .collect(),
                ),
            );
        }
        Statement::Spawn(e) => {
            m.insert("kind".into(), JsonVal::Str("spawn".into()));
            m.insert("expr".into(), expr_to_v3_json(e, env, index));
            collect_calls_expr(e, &mut calls);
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

fn collect_calls_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Call { callee, args, .. } => {
            if let Expr::Variable(n) = &**callee {
                out.insert(n.clone());
            } else if let Expr::FieldAccess { field, .. } = &**callee {
                out.insert(format!(".{}", field));
            }
            collect_calls_expr(callee, out);
            for a in args {
                collect_calls_expr(a, out);
            }
        }
        Expr::Binary { left, right, .. } | Expr::Pipeline { left, right } => {
            collect_calls_expr(left, out);
            collect_calls_expr(right, out);
        }
        Expr::Unary { operand, .. }
        | Expr::Try(operand)
        | Expr::NamedArg { value: operand, .. } => {
            collect_calls_expr(operand, out);
        }
        Expr::FieldAccess { base, .. } => collect_calls_expr(base, out),
        Expr::Index { base, index } => {
            collect_calls_expr(base, out);
            collect_calls_expr(index, out);
        }
        Expr::Tuple(elems) | Expr::ListLiteral(elems) => {
            for e in elems {
                collect_calls_expr(e, out);
            }
        }
        Expr::StructInit { fields, .. } => {
            for (_, v) in fields {
                collect_calls_expr(v, out);
            }
        }
        Expr::Path {
            args: Some(arg_list),
            ..
        } => {
            for a in arg_list {
                collect_calls_expr(a, out);
            }
        }
        _ => {}
    }
}

// ============================================================================
// AST v3 JSON -> Canonical `.nk` Source Reconstruction (`nokymac ast --from-json`)
// ============================================================================

fn obj_str<'a>(m: &'a BTreeMap<String, JsonVal>, key: &str) -> Option<&'a str> {
    match m.get(key) {
        Some(JsonVal::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn obj_bool(m: &BTreeMap<String, JsonVal>, key: &str) -> bool {
    matches!(m.get(key), Some(JsonVal::Bool(true)))
}

fn obj_arr<'a>(m: &'a BTreeMap<String, JsonVal>, key: &str) -> Option<&'a [JsonVal]> {
    match m.get(key) {
        Some(JsonVal::Arr(a)) => Some(a.as_slice()),
        _ => None,
    }
}

fn render_string_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn render_literal_json(v: &JsonVal) -> Result<String, String> {
    let JsonVal::Obj(m) = v else {
        return Err("Expected literal object".into());
    };
    let lt = obj_str(m, "lit_type").ok_or("Missing lit_type in literal")?;
    match lt {
        "Int" => match m.get("value") {
            Some(JsonVal::Num(n)) => Ok(format!("{}", *n as i64)),
            _ => Err("Invalid Int literal value".into()),
        },
        "Float" => match m.get("value") {
            Some(JsonVal::Num(n)) => {
                let s = format!("{}", n);
                if s.contains('.') || s.contains('e') || s.contains('E') {
                    Ok(s)
                } else {
                    Ok(format!("{}.0", s))
                }
            }
            _ => Err("Invalid Float literal value".into()),
        },
        "Bool" => match m.get("value") {
            Some(JsonVal::Bool(b)) => Ok(if *b { "true" } else { "false" }.into()),
            _ => Err("Invalid Bool literal value".into()),
        },
        "String" => match m.get("value") {
            Some(JsonVal::Str(s)) => Ok(render_string_lit(s)),
            _ => Err("Invalid String literal value".into()),
        },
        other => Err(format!("Unknown lit_type '{}'", other)),
    }
}

fn render_pattern_json(v: &JsonVal) -> Result<String, String> {
    let JsonVal::Obj(m) = v else {
        return Err("Expected pattern object".into());
    };
    match obj_str(m, "kind").ok_or("Missing pattern kind")? {
        "wildcard" => Ok("_".into()),
        "var" => Ok(obj_str(m, "name").ok_or("Missing var pattern name")?.into()),
        "literal" => render_literal_json(m.get("literal").ok_or("Missing pattern literal")?),
        "variant" => {
            let vname = obj_str(m, "variant_name").ok_or("Missing variant_name")?;
            let prefix = if let Some(en) = obj_str(m, "enum_name") {
                format!("{}::{}", en, vname)
            } else {
                vname.to_string()
            };
            let subs = obj_arr(m, "subpatterns").unwrap_or(&[]);
            if subs.is_empty() {
                Ok(prefix)
            } else {
                let parts: Result<Vec<String>, String> =
                    subs.iter().map(render_pattern_json).collect();
                Ok(format!("{}({})", prefix, parts?.join(", ")))
            }
        }
        other => Err(format!("Unknown pattern kind '{}'", other)),
    }
}

fn render_expr_json(v: &JsonVal) -> Result<String, String> {
    let JsonVal::Obj(m) = v else {
        return Err("Expected expression object".into());
    };
    match obj_str(m, "kind").ok_or("Missing expr kind")? {
        "literal" => render_literal_json(m.get("literal").ok_or("Missing literal field")?),
        "var" => Ok(obj_str(m, "name").ok_or("Missing var name")?.into()),
        "tuple" => {
            let elems = obj_arr(m, "elements").ok_or("Missing tuple elements")?;
            let parts: Result<Vec<String>, String> = elems.iter().map(render_expr_json).collect();
            Ok(format!("({})", parts?.join(", ")))
        }
        "list" => {
            let elems = obj_arr(m, "elements").ok_or("Missing list elements")?;
            let parts: Result<Vec<String>, String> = elems.iter().map(render_expr_json).collect();
            Ok(format!("[{}]", parts?.join(", ")))
        }
        "binary" => {
            let op = obj_str(m, "op").ok_or("Missing binary op")?;
            let l = render_expr_json(m.get("left").ok_or("Missing binary left")?)?;
            let r = render_expr_json(m.get("right").ok_or("Missing binary right")?)?;
            Ok(format!("({} {} {})", l, op, r))
        }
        "unary" => {
            let op = obj_str(m, "op").ok_or("Missing unary op")?;
            let operand = render_expr_json(m.get("operand").ok_or("Missing unary operand")?)?;
            if op == "not" {
                Ok(format!("(not {})", operand))
            } else {
                Ok(format!("({}{})", op, operand))
            }
        }
        "call" => {
            let callee = render_expr_json(m.get("callee").ok_or("Missing call callee")?)?;
            let targs = if let Some(ta) = obj_arr(m, "type_args") {
                let ts: Vec<&str> = ta
                    .iter()
                    .filter_map(|x| match x {
                        JsonVal::Str(s) => Some(s.as_str()),
                        _ => None,
                    })
                    .collect();
                if ts.is_empty() {
                    String::new()
                } else {
                    format!("[{}]", ts.join(", "))
                }
            } else {
                String::new()
            };
            let args = obj_arr(m, "args").unwrap_or(&[]);
            let parts: Result<Vec<String>, String> = args.iter().map(render_expr_json).collect();
            Ok(format!("{}{}({})", callee, targs, parts?.join(", ")))
        }
        "named_arg" => {
            let name = obj_str(m, "name").ok_or("Missing named_arg name")?;
            let val = render_expr_json(m.get("value").ok_or("Missing named_arg value")?)?;
            Ok(format!("{}: {}", name, val))
        }
        "field_access" => {
            let base = render_expr_json(m.get("base").ok_or("Missing field_access base")?)?;
            let field = obj_str(m, "field").ok_or("Missing field_access field")?;
            Ok(format!("{}.{}", base, field))
        }
        "index" => {
            let base = render_expr_json(m.get("base").ok_or("Missing index base")?)?;
            let idx = render_expr_json(m.get("index").ok_or("Missing index expr")?)?;
            Ok(format!("{}[{}]", base, idx))
        }
        "pipeline" => {
            let l = render_expr_json(m.get("left").ok_or("Missing pipeline left")?)?;
            let r = render_expr_json(m.get("right").ok_or("Missing pipeline right")?)?;
            Ok(format!("({} |> {})", l, r))
        }
        "try" => {
            let inner = render_expr_json(m.get("expr").ok_or("Missing try expr")?)?;
            Ok(format!("{}?", inner))
        }
        "struct_init" => {
            let name = obj_str(m, "name").ok_or("Missing struct_init name")?;
            let fields = obj_arr(m, "fields").unwrap_or(&[]);
            let mut parts = Vec::with_capacity(fields.len());
            for f in fields {
                let JsonVal::Obj(fm) = f else {
                    return Err("Expected struct_init field object".into());
                };
                let fnm = obj_str(fm, "name").ok_or("Missing struct_init field name")?;
                let fval = render_expr_json(fm.get("value").ok_or("Missing field value")?)?;
                parts.push(format!("{}: {}", fnm, fval));
            }
            Ok(format!("{} {{ {} }}", name, parts.join(", ")))
        }
        "path" => {
            let tn = obj_str(m, "type_name").ok_or("Missing path type_name")?;
            let mem = obj_str(m, "member").ok_or("Missing path member")?;
            if let Some(args) = obj_arr(m, "args") {
                let parts: Result<Vec<String>, String> =
                    args.iter().map(render_expr_json).collect();
                Ok(format!("{}::{}({})", tn, mem, parts?.join(", ")))
            } else {
                Ok(format!("{}::{}", tn, mem))
            }
        }
        "block" => {
            let stmts = obj_arr(m, "statements").unwrap_or(&[]);
            let rendered = render_block_json(stmts)?;
            Ok(format!("{{\n{}\n}}", rendered))
        }
        "if" => {
            let cond = render_expr_json(m.get("condition").ok_or("Missing if condition")?)?;
            let then_stmts = obj_arr(m, "then_statements").unwrap_or(&[]);
            let mut out = format!("if {} {{\n{}\n}}", cond, render_block_json(then_stmts)?);
            if let Some(else_stmts) = obj_arr(m, "else_statements") {
                out.push_str(&format!(" else {{\n{}\n}}", render_block_json(else_stmts)?));
            }
            Ok(out)
        }
        "match" => {
            let target = render_expr_json(m.get("target").ok_or("Missing match target")?)?;
            let arms = obj_arr(m, "arms").unwrap_or(&[]);
            let mut arm_strs = Vec::with_capacity(arms.len());
            for a in arms {
                let JsonVal::Obj(am) = a else {
                    return Err("Expected match arm object".into());
                };
                let pat = render_pattern_json(am.get("pattern").ok_or("Missing arm pattern")?)?;
                let body = render_expr_json(am.get("body").ok_or("Missing arm body")?)?;
                arm_strs.push(format!("    {} => {}", pat, body));
            }
            Ok(format!("match {} {{\n{}\n}}", target, arm_strs.join(",\n")))
        }
        "lambda" => {
            let params = obj_arr(m, "params").unwrap_or(&[]);
            let mut ps = Vec::with_capacity(params.len());
            for p in params {
                let JsonVal::Obj(pm) = p else {
                    return Err("Expected lambda param object".into());
                };
                let pn = obj_str(pm, "name").ok_or("Missing lambda param name")?;
                let pt = obj_str(pm, "type").ok_or("Missing lambda param type")?;
                ps.push(format!("{}: {}", pn, pt));
            }
            let body = render_expr_json(m.get("body").ok_or("Missing lambda body")?)?;
            Ok(format!("({}) => {}", ps.join(", "), body))
        }
        other => Err(format!("Unknown expr kind '{}'", other)),
    }
}

fn render_stmt_json(v: &JsonVal) -> Result<String, String> {
    let JsonVal::Obj(m) = v else {
        return Err("Expected statement object".into());
    };
    match obj_str(m, "kind").ok_or("Missing stmt kind")? {
        "let" => {
            let mut_kw = if obj_bool(m, "mutable") { "mut " } else { "" };
            let name = obj_str(m, "name").ok_or("Missing let name")?;
            let ty_ann = obj_str(m, "type")
                .map(|t| format!(": {}", t))
                .unwrap_or_default();
            let val = render_expr_json(m.get("value").ok_or("Missing let value")?)?;
            Ok(format!("let {}{}{} = {}", mut_kw, name, ty_ann, val))
        }
        "let_tuple" => {
            let mut_kw = if obj_bool(m, "mutable") { "mut " } else { "" };
            let names: Vec<&str> = obj_arr(m, "names")
                .ok_or("Missing let_tuple names")?
                .iter()
                .filter_map(|x| match x {
                    JsonVal::Str(s) => Some(s.as_str()),
                    _ => None,
                })
                .collect();
            let ty_ann = obj_str(m, "type")
                .map(|t| format!(": {}", t))
                .unwrap_or_default();
            let val = render_expr_json(m.get("value").ok_or("Missing let_tuple value")?)?;
            Ok(format!(
                "let {}({}){} = {}",
                mut_kw,
                names.join(", "),
                ty_ann,
                val
            ))
        }
        "assign" => {
            let target = obj_str(m, "target").ok_or("Missing assign target")?;
            let val = render_expr_json(m.get("value").ok_or("Missing assign value")?)?;
            Ok(format!("{} = {}", target, val))
        }
        "index_assign" => {
            let target = obj_str(m, "target").ok_or("Missing index_assign target")?;
            let idx = render_expr_json(m.get("index").ok_or("Missing index_assign index")?)?;
            let val = render_expr_json(m.get("value").ok_or("Missing index_assign value")?)?;
            Ok(format!("{}[{}] = {}", target, idx, val))
        }
        "while" => {
            let cond = render_expr_json(m.get("condition").ok_or("Missing while condition")?)?;
            let stmts = obj_arr(m, "statements").unwrap_or(&[]);
            Ok(format!(
                "while {} {{\n{}\n}}",
                cond,
                render_block_json(stmts)?
            ))
        }
        "for" => {
            let pat = match obj_str(m, "pattern_kind").unwrap_or("ident") {
                "tuple" => {
                    let arr = obj_arr(m, "pattern").ok_or("Missing for tuple pattern")?;
                    let names: Vec<&str> = arr
                        .iter()
                        .filter_map(|x| match x {
                            JsonVal::Str(s) => Some(s.as_str()),
                            _ => None,
                        })
                        .collect();
                    format!("({})", names.join(", "))
                }
                _ => obj_str(m, "pattern").ok_or("Missing for pattern")?.into(),
            };
            let iter_str = match obj_str(m, "iter_kind").unwrap_or("expr") {
                "range" => {
                    let s = render_expr_json(m.get("start").ok_or("Missing range start")?)?;
                    let e = render_expr_json(m.get("end").ok_or("Missing range end")?)?;
                    let op = if obj_bool(m, "inclusive") {
                        "..="
                    } else {
                        ".."
                    };
                    format!("{}{}{}", s, op, e)
                }
                _ => render_expr_json(m.get("iter").ok_or("Missing for iter")?)?,
            };
            let stmts = obj_arr(m, "statements").unwrap_or(&[]);
            Ok(format!(
                "for {} in {} {{\n{}\n}}",
                pat,
                iter_str,
                render_block_json(stmts)?
            ))
        }
        "return" => {
            if let Some(val) = m.get("value") {
                Ok(format!("return {}", render_expr_json(val)?))
            } else {
                Ok("return".into())
            }
        }
        "expr" => render_expr_json(m.get("expr").ok_or("Missing expr stmt")?),
        "sync" => {
            let stmts = obj_arr(m, "statements").unwrap_or(&[]);
            Ok(format!("sync {{\n{}\n}}", render_block_json(stmts)?))
        }
        "spawn" => {
            let e = render_expr_json(m.get("expr").ok_or("Missing spawn expr")?)?;
            Ok(format!("spawn {}", e))
        }
        "break" => Ok("break".into()),
        "continue" => Ok("continue".into()),
        other => Err(format!("Unknown stmt kind '{}'", other)),
    }
}

fn render_block_json(stmts: &[JsonVal]) -> Result<String, String> {
    let mut lines = Vec::with_capacity(stmts.len());
    for s in stmts {
        lines.push(render_stmt_json(s)?);
    }
    Ok(lines.join("\n"))
}

fn render_docs_json(m: &BTreeMap<String, JsonVal>) -> String {
    let mut out = String::new();
    if let Some(docs) = obj_arr(m, "docs") {
        for d in docs {
            if let JsonVal::Str(line) = d {
                out.push_str("/// ");
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

fn render_params_json(params: &[JsonVal]) -> Result<String, String> {
    let mut parts = Vec::with_capacity(params.len());
    for p in params {
        let JsonVal::Obj(pm) = p else {
            return Err("Expected param object".into());
        };
        let name = obj_str(pm, "name").ok_or("Missing param name")?;
        let ty = obj_str(pm, "type").ok_or("Missing param type")?;
        let qual = obj_str(pm, "qualifier")
            .map(|q| format!("{} ", q))
            .unwrap_or_default();
        let def = if let Some(d) = pm.get("default") {
            format!(" = {}", render_expr_json(d)?)
        } else {
            String::new()
        };
        parts.push(format!("{}: {}{}{}", name, qual, ty, def));
    }
    Ok(parts.join(", "))
}

fn render_fn_json(m: &BTreeMap<String, JsonVal>) -> Result<String, String> {
    let mut out = render_docs_json(m);
    let name = obj_str(m, "name").ok_or("Missing fn name")?;
    let generics: Vec<&str> = obj_arr(m, "generics")
        .unwrap_or(&[])
        .iter()
        .filter_map(|x| match x {
            JsonVal::Str(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    let gen_str = if generics.is_empty() {
        String::new()
    } else {
        format!("[{}]", generics.join(", "))
    };
    let params = render_params_json(obj_arr(m, "params").unwrap_or(&[]))?;
    let ret = obj_str(m, "return_type").unwrap_or("Unit");
    let ret_str = if ret == "Unit" && !obj_bool(m, "explicit_return_type") {
        String::new()
    } else {
        format!(" -> {}", ret)
    };
    out.push_str(&format!("fn {}{}({}){}", name, gen_str, params, ret_str));
    if let Some(contracts) = obj_arr(m, "contracts") {
        for c in contracts {
            let JsonVal::Obj(cm) = c else {
                continue;
            };
            let ck = obj_str(cm, "kind").ok_or("Missing contract kind")?;
            let ce = render_expr_json(cm.get("expr").ok_or("Missing contract expr")?)?;
            out.push_str(&format!("\n    {} {}", ck, ce));
        }
    }
    let stmts = obj_arr(m, "statements").ok_or("Missing fn statements in AST v3 JSON")?;
    out.push_str(&format!(" {{\n{}\n}}", render_block_json(stmts)?));
    Ok(out)
}

fn render_decl_json(v: &JsonVal) -> Result<String, String> {
    let JsonVal::Obj(m) = v else {
        return Err("Expected declaration object".into());
    };
    match obj_str(m, "kind").ok_or("Missing declaration kind")? {
        "import" => {
            let path = obj_str(m, "path").ok_or("Missing import path")?;
            Ok(format!("import {}", render_string_lit(path)))
        }
        "newtype" => {
            let mut out = render_docs_json(m);
            let name = obj_str(m, "name").ok_or("Missing newtype name")?;
            let fields = obj_arr(m, "fields").ok_or("Missing newtype fields")?;
            let base_ty = fields
                .first()
                .and_then(|f| match f {
                    JsonVal::Obj(fm) => obj_str(fm, "type"),
                    _ => None,
                })
                .ok_or("Missing newtype base type")?;
            out.push_str(&format!("newtype {} = {}", name, base_ty));
            Ok(out)
        }
        "struct" => {
            let mut out = render_docs_json(m);
            let name = obj_str(m, "name").ok_or("Missing struct name")?;
            let generics: Vec<&str> = obj_arr(m, "generics")
                .unwrap_or(&[])
                .iter()
                .filter_map(|x| match x {
                    JsonVal::Str(s) => Some(s.as_str()),
                    _ => None,
                })
                .collect();
            let gen_str = if generics.is_empty() {
                String::new()
            } else {
                format!("[{}]", generics.join(", "))
            };
            let fields = obj_arr(m, "fields").unwrap_or(&[]);
            let mut flines = Vec::with_capacity(fields.len());
            for f in fields {
                let JsonVal::Obj(fm) = f else {
                    return Err("Expected struct field object".into());
                };
                let fnm = obj_str(fm, "name").ok_or("Missing field name")?;
                let fty = obj_str(fm, "type").ok_or("Missing field type")?;
                let where_part = if let Some(w) = fm.get("where") {
                    format!(" where {}", render_expr_json(w)?)
                } else {
                    String::new()
                };
                flines.push(format!("    {}: {}{}", fnm, fty, where_part));
            }
            out.push_str(&format!(
                "struct {}{} {{\n{}\n}}",
                name,
                gen_str,
                flines.join(",\n")
            ));
            Ok(out)
        }
        "type" => {
            let mut out = render_docs_json(m);
            let name = obj_str(m, "name").ok_or("Missing type name")?;
            let generics: Vec<&str> = obj_arr(m, "generics")
                .unwrap_or(&[])
                .iter()
                .filter_map(|x| match x {
                    JsonVal::Str(s) => Some(s.as_str()),
                    _ => None,
                })
                .collect();
            let gen_str = if generics.is_empty() {
                String::new()
            } else {
                format!("[{}]", generics.join(", "))
            };
            let ty = obj_str(m, "type").ok_or("Missing type expr")?;
            let where_part = if let Some(w) = m.get("where") {
                format!(" where {}", render_expr_json(w)?)
            } else {
                String::new()
            };
            out.push_str(&format!("type {}{} = {}{}", name, gen_str, ty, where_part));
            Ok(out)
        }
        "fn" => render_fn_json(m),
        "task" => {
            let mut out = render_docs_json(m);
            let name = obj_str(m, "name").ok_or("Missing task name")?;
            let params = render_params_json(obj_arr(m, "params").unwrap_or(&[]))?;
            let stmts = obj_arr(m, "statements").unwrap_or(&[]);
            out.push_str(&format!(
                "task {}({}) {{\n{}\n}}",
                name,
                params,
                render_block_json(stmts)?
            ));
            Ok(out)
        }
        "test" => {
            let mut out = render_docs_json(m);
            let name = obj_str(m, "name").ok_or("Missing test name")?;
            let stmts = obj_arr(m, "statements").unwrap_or(&[]);
            out.push_str(&format!(
                "test {} {{\n{}\n}}",
                render_string_lit(name),
                render_block_json(stmts)?
            ));
            Ok(out)
        }
        "interface" => {
            let mut out = render_docs_json(m);
            let name = obj_str(m, "name").ok_or("Missing interface name")?;
            let mut mlines = Vec::new();
            if let Some(mdefs) = obj_arr(m, "method_defs") {
                for md in mdefs {
                    let JsonVal::Obj(mm) = md else {
                        continue;
                    };
                    let mn = obj_str(mm, "name").ok_or("Missing interface method name")?;
                    let params = render_params_json(obj_arr(mm, "params").unwrap_or(&[]))?;
                    let ret = obj_str(mm, "return_type").unwrap_or("Unit");
                    mlines.push(format!("    fn {}({}) -> {}", mn, params, ret));
                }
            }
            out.push_str(&format!("interface {} {{\n{}\n}}", name, mlines.join("\n")));
            Ok(out)
        }
        "impl" => {
            let mut out = render_docs_json(m);
            let target = obj_str(m, "target").ok_or("Missing impl target")?;
            let header = if let Some(iface) = obj_str(m, "interface") {
                format!("impl {} for {}", iface, target)
            } else {
                format!("impl {}", target)
            };
            let mut mlines = Vec::new();
            if let Some(mdefs) = obj_arr(m, "method_defs") {
                for md in mdefs {
                    let JsonVal::Obj(mm) = md else {
                        continue;
                    };
                    mlines.push(render_fn_json(mm)?);
                }
            }
            out.push_str(&format!("{} {{\n{}\n}}", header, mlines.join("\n\n")));
            Ok(out)
        }
        other => Err(format!("Unsupported declaration kind '{}'", other)),
    }
}

/// Reconstructs canonical `.nk` source directly from a `nokyma.ast.v3` JSON document
/// and formats it via [`fmt::format_program`] (`nokymac ast --from-json`).
pub fn reconstruct_source_from_ast_json(json_str: &str) -> Result<String, String> {
    let parsed = parse_json_str(json_str).map_err(|e| format!("Invalid AST JSON: {}", e))?;
    let JsonVal::Obj(root) = parsed else {
        return Err("Expected root JSON object for nokyma.ast.v3".into());
    };
    let schema = obj_str(&root, "schema").ok_or("Missing 'schema' field in AST JSON")?;
    if schema != "nokyma.ast.v3" {
        return Err(format!(
            "Unsupported AST schema '{}' for --from-json (expected 'nokyma.ast.v3'; emit with `nokymac ast --json --full`)",
            schema
        ));
    }
    let decls = obj_arr(&root, "declarations").ok_or("Missing 'declarations' array in AST JSON")?;
    let mut rendered_decls = Vec::with_capacity(decls.len());
    for d in decls {
        rendered_decls.push(render_decl_json(d)?);
    }
    let raw_source = rendered_decls.join("\n\n");
    let tokens = lexer::tokenize(&raw_source).map_err(|(m, sp)| {
        format!(
            "Reconstructed source lex error at {}..{}: {}",
            sp.start, sp.end, m
        )
    })?;
    let prog = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|e| format!("Reconstructed source parse error: {}", e.message))?;
    Ok(fmt::format_program(&prog))
}

/// Reads a `nokyma.ast.v3` JSON file from disk and reconstructs canonical `.nk` source.
pub fn reconstruct_source_from_ast_json_file(path: &Path) -> Result<String, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Could not read AST JSON '{}': {}", path.display(), e))?;
    reconstruct_source_from_ast_json(&raw)
}
