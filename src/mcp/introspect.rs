use crate::frontend::ast::*;
use crate::stdlib::json::escape_json_str;
use std::collections::BTreeSet;

const CAPABILITY_TYPES: &[&str] = &[
    "FsCap",
    "NetCap",
    "EnvCap",
    "ConfigCap",
    "ClockCap",
    "RandCap",
    "StdioCap",
    "SignCap",
    "QueueCap",
    "QueueMsg",
    "SftpCap",
    "EmailCap",
    "KvStore",
    "KvTx",
    "HttpListener",
    "HttpReply",
    "PgCap",
    "PgTx",
    "MongoCap",
];

#[derive(Debug, Clone)]
pub struct ModuleManifest {
    pub file: String,
    pub pure_computation: bool,
    pub capabilities_required: Vec<String>,
    pub capabilities_minted: Vec<String>,
    pub interfaces: Vec<InterfaceSummary>,
    pub implementations: Vec<ImplSummary>,
    pub types: Vec<TypeSummary>,
    pub functions: Vec<FunctionSummary>,
}

#[derive(Debug, Clone)]
pub struct InterfaceSummary {
    pub docs: Vec<String>,
    pub name: String,
    pub methods: Vec<FunctionSummary>,
}

#[derive(Debug, Clone)]
pub struct ImplSummary {
    pub interface_name: Option<String>,
    pub target_type: String,
    pub methods: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TypeSummary {
    pub docs: Vec<String>,
    pub name: String,
    pub kind: String,
    pub detail: String,
    pub refinement: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FunctionSummary {
    pub docs: Vec<String>,
    pub name: String,
    pub is_task: bool,
    pub params: Vec<String>,
    pub return_type: String,
    pub requires: Vec<String>,
    pub ensures: Vec<String>,
    pub capabilities: Vec<String>,
    pub implicit_drops: Vec<String>,
}

pub fn format_type_expr(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Simple {
            qualifier,
            name,
            generics,
        } => {
            let qual_prefix = match qualifier {
                Some(LinearQualifier::Unique) => "unique ",
                Some(LinearQualifier::Borrow) => "borrow ",
                Some(LinearQualifier::MutableBorrow) => "borrow mut ",
                None => "",
            };
            if generics.is_empty() {
                format!("{}{}", qual_prefix, name)
            } else {
                let g: Vec<String> = generics.iter().map(format_type_expr).collect();
                format!("{}{}[{}]", qual_prefix, name, g.join(", "))
            }
        }
        TypeExpr::Channel(inner) => format!("Channel[{}]", format_type_expr(inner)),
        TypeExpr::Fn { params, ret } => {
            let ps: Vec<String> = params.iter().map(format_type_expr).collect();
            format!("Fn({}) -> {}", ps.join(", "), format_type_expr(ret))
        }
        TypeExpr::Sum(variants) => {
            let vs: Vec<String> = variants
                .iter()
                .map(|v| {
                    if v.parameters.is_empty() {
                        v.name.clone()
                    } else {
                        let ps: Vec<String> = v.parameters.iter().map(format_type_expr).collect();
                        format!("{}({})", v.name, ps.join(", "))
                    }
                })
                .collect();
            vs.join(" | ")
        }
        TypeExpr::Product(fields) => {
            let fs: Vec<String> = fields
                .iter()
                .map(|f| format!("{}: {}", f.name, format_type_expr(&f.type_expr)))
                .collect();
            format!("struct {{ {} }}", fs.join(", "))
        }
    }
}

pub fn format_expr_compact(expr: &Expr) -> String {
    match expr {
        Expr::Literal(Literal::Int(i)) => i.to_string(),
        Expr::Literal(Literal::Float(f)) => f.to_string(),
        Expr::Literal(Literal::Bool(b)) => b.to_string(),
        Expr::Literal(Literal::String(s)) => escape_json_str(s),
        Expr::Variable(v) => v.clone(),
        Expr::FieldAccess { base, field } => format!("{}.{}", format_expr_compact(base), field),
        Expr::Unary { op, operand } => {
            let op_s = match op {
                UnaryOp::Not => "not ",
                UnaryOp::Neg => "-",
            };
            format!("{}{}", op_s, format_expr_compact(operand))
        }
        Expr::Binary { op, left, right } => {
            let op_s = match op {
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
            };
            format!(
                "{} {} {}",
                format_expr_compact(left),
                op_s,
                format_expr_compact(right)
            )
        }
        Expr::Call {
            callee,
            type_args,
            args,
        } => {
            let a: Vec<String> = args.iter().map(format_expr_compact).collect();
            if type_args.is_empty() {
                format!("{}({})", format_expr_compact(callee), a.join(", "))
            } else {
                let ta: Vec<String> = type_args.iter().map(format_type_expr).collect();
                format!(
                    "{}[{}]({})",
                    format_expr_compact(callee),
                    ta.join(", "),
                    a.join(", ")
                )
            }
        }
        _ => "<expr>".into(),
    }
}

fn collect_caps_from_type(ty: &TypeExpr, out: &mut BTreeSet<String>) {
    match ty {
        TypeExpr::Simple { name, generics, .. } => {
            if CAPABILITY_TYPES.contains(&name.as_str()) {
                out.insert(name.clone());
            }
            for g in generics {
                collect_caps_from_type(g, out);
            }
        }
        TypeExpr::Channel(inner) => collect_caps_from_type(inner, out),
        TypeExpr::Fn { params, ret } => {
            for p in params {
                collect_caps_from_type(p, out);
            }
            collect_caps_from_type(ret, out);
        }
        TypeExpr::Sum(variants) => {
            for v in variants {
                for p in &v.parameters {
                    collect_caps_from_type(p, out);
                }
            }
        }
        TypeExpr::Product(fields) => {
            for f in fields {
                collect_caps_from_type(&f.type_expr, out);
            }
        }
    }
}

fn drop_effect_for_type(name: &str) -> Option<&'static str> {
    match name {
        "PgTx" => Some("PgTx:auto_rollback_on_early_exit"),
        "KvTx" => Some("KvTx:auto_rollback_on_early_exit"),
        "HttpReply" => Some("HttpReply:auto_http_500_if_unanswered"),
        "QueueMsg" => Some("QueueMsg:auto_requeue_if_unacked"),
        _ => None,
    }
}

fn collect_drop_effects_from_type(ty: &TypeExpr, out: &mut BTreeSet<String>) {
    match ty {
        TypeExpr::Simple {
            qualifier,
            name,
            generics,
        } => {
            if matches!(qualifier, None | Some(LinearQualifier::Unique))
                && let Some(effect) = drop_effect_for_type(name)
            {
                out.insert(effect.into());
            }
            for g in generics {
                collect_drop_effects_from_type(g, out);
            }
        }
        TypeExpr::Channel(inner) => collect_drop_effects_from_type(inner, out),
        TypeExpr::Fn { params, ret } => {
            for p in params {
                collect_drop_effects_from_type(p, out);
            }
            collect_drop_effects_from_type(ret, out);
        }
        TypeExpr::Sum(variants) => {
            for v in variants {
                for p in &v.parameters {
                    collect_drop_effects_from_type(p, out);
                }
            }
        }
        TypeExpr::Product(fields) => {
            for f in fields {
                collect_drop_effects_from_type(&f.type_expr, out);
            }
        }
    }
}

fn scan_block_drop_effects(block: &Block, drops: &mut BTreeSet<String>) {
    for stmt in &block.statements {
        match &stmt.node {
            Statement::Let {
                type_expr, value, ..
            }
            | Statement::LetTuple {
                type_expr, value, ..
            } => {
                if let Some(ty) = type_expr {
                    collect_drop_effects_from_type(ty, drops);
                }
                scan_expr_drop_effects(value, drops);
            }
            Statement::Assignment { value, .. }
            | Statement::Expr(value)
            | Statement::Spawn(value) => scan_expr_drop_effects(value, drops),
            Statement::IndexAssignment { index, value, .. } => {
                scan_expr_drop_effects(index, drops);
                scan_expr_drop_effects(value, drops);
            }
            Statement::Return(Some(e)) => scan_expr_drop_effects(e, drops),
            Statement::While { condition, body } => {
                scan_expr_drop_effects(condition, drops);
                scan_block_drop_effects(body, drops);
            }
            Statement::For { iter, body, .. } => {
                match iter {
                    ForIter::Expr(e) => scan_expr_drop_effects(e, drops),
                    ForIter::Range { start, end, .. } => {
                        scan_expr_drop_effects(start, drops);
                        scan_expr_drop_effects(end, drops);
                    }
                }
                scan_block_drop_effects(body, drops);
            }
            Statement::Sync(inner) => scan_block_drop_effects(inner, drops),
            Statement::Return(None) | Statement::Break | Statement::Continue => {}
        }
    }
}

fn scan_expr_drop_effects(expr: &Expr, drops: &mut BTreeSet<String>) {
    match expr {
        Expr::Call { callee, args, .. } => {
            if let Expr::Variable(name) = &**callee {
                match name.as_str() {
                    "pg_begin" | "pg_begin_try" => {
                        drops.insert("PgTx:auto_rollback_on_early_exit".into());
                    }
                    "kv_begin" | "kv_begin_try" => {
                        drops.insert("KvTx:auto_rollback_on_early_exit".into());
                    }
                    "http_accept_once" | "http_accept_req" | "http_accept_req_try" => {
                        drops.insert("HttpReply:auto_http_500_if_unanswered".into());
                    }
                    "queue_lease" | "queue_lease_try" => {
                        drops.insert("QueueMsg:auto_requeue_if_unacked".into());
                    }
                    _ => {}
                }
            }
            scan_expr_drop_effects(callee, drops);
            for a in args {
                scan_expr_drop_effects(a, drops);
            }
        }
        Expr::Pipeline { left, right } | Expr::Binary { left, right, .. } => {
            scan_expr_drop_effects(left, drops);
            scan_expr_drop_effects(right, drops);
        }
        Expr::Unary { operand, .. }
        | Expr::FieldAccess { base: operand, .. }
        | Expr::Try(operand) => scan_expr_drop_effects(operand, drops),
        Expr::Index { base, index } => {
            scan_expr_drop_effects(base, drops);
            scan_expr_drop_effects(index, drops);
        }
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr_drop_effects(condition, drops);
            scan_block_drop_effects(then_branch, drops);
            if let Some(eb) = else_branch {
                scan_block_drop_effects(eb, drops);
            }
        }
        Expr::Block(b) => scan_block_drop_effects(b, drops),
        Expr::ListLiteral(items) => {
            for e in items {
                scan_expr_drop_effects(e, drops);
            }
        }
        Expr::StructInit { fields, .. } => {
            for (_, v) in fields {
                scan_expr_drop_effects(v, drops);
            }
        }
        Expr::Path {
            args: Some(list), ..
        } => {
            for a in list {
                scan_expr_drop_effects(a, drops);
            }
        }
        Expr::Match { target, arms } => {
            scan_expr_drop_effects(target, drops);
            for arm in arms {
                scan_expr_drop_effects(&arm.body, drops);
            }
        }
        _ => {}
    }
}

fn summarize_implicit_drops(params: &[Param], body: Option<&Block>) -> Vec<String> {
    let mut drops = BTreeSet::new();
    for p in params {
        let mut effective_ty = p.type_expr.clone();
        if let (Some(q), TypeExpr::Simple { qualifier: tq, .. }) = (&p.qualifier, &mut effective_ty)
            && tq.is_none()
        {
            *tq = Some(q.clone());
        }
        collect_drop_effects_from_type(&effective_ty, &mut drops);
    }
    if let Some(b) = body {
        scan_block_drop_effects(b, &mut drops);
    }
    drops.into_iter().collect()
}

fn summarize_params_and_caps(
    params: &[Param],
    ret: Option<&TypeExpr>,
    global_caps: &mut BTreeSet<String>,
) -> (Vec<String>, String, Vec<String>) {
    let mut fn_caps = BTreeSet::new();
    let mut param_strs = Vec::with_capacity(params.len());

    for p in params {
        let mut effective_ty = p.type_expr.clone();
        if let (Some(q), TypeExpr::Simple { qualifier: tq, .. }) = (&p.qualifier, &mut effective_ty)
            && tq.is_none()
        {
            *tq = Some(q.clone());
        }
        collect_caps_from_type(&effective_ty, &mut fn_caps);
        collect_caps_from_type(&effective_ty, global_caps);
        param_strs.push(format!("{}: {}", p.name, format_type_expr(&effective_ty)));
    }

    let ret_str = match ret {
        Some(rt) => {
            collect_caps_from_type(rt, &mut fn_caps);
            collect_caps_from_type(rt, global_caps);
            format_type_expr(rt)
        }
        None => "Unit".into(),
    };

    (param_strs, ret_str, fn_caps.into_iter().collect())
}

fn extract_contracts(contracts: &[ContractClause]) -> (Vec<String>, Vec<String>) {
    let mut reqs = Vec::new();
    let mut enss = Vec::new();
    for c in contracts {
        match c {
            ContractClause::Requires(e) => reqs.push(format_expr_compact(e)),
            ContractClause::Ensures(e) => enss.push(format_expr_compact(e)),
        }
    }
    (reqs, enss)
}

fn scan_block_minted_caps(block: &Block, minted: &mut BTreeSet<String>) {
    for stmt in &block.statements {
        match &stmt.node {
            Statement::Let { value, .. }
            | Statement::LetTuple { value, .. }
            | Statement::Assignment { value, .. }
            | Statement::Expr(value)
            | Statement::Spawn(value) => scan_expr_minted_caps(value, minted),
            Statement::IndexAssignment { index, value, .. } => {
                scan_expr_minted_caps(index, minted);
                scan_expr_minted_caps(value, minted);
            }
            Statement::Return(Some(e)) => scan_expr_minted_caps(e, minted),
            Statement::While { condition, body } => {
                scan_expr_minted_caps(condition, minted);
                scan_block_minted_caps(body, minted);
            }
            Statement::For { iter, body, .. } => {
                match iter {
                    ForIter::Expr(e) => scan_expr_minted_caps(e, minted),
                    ForIter::Range { start, end, .. } => {
                        scan_expr_minted_caps(start, minted);
                        scan_expr_minted_caps(end, minted);
                    }
                }
                scan_block_minted_caps(body, minted);
            }
            Statement::Sync(inner) => scan_block_minted_caps(inner, minted),
            Statement::Return(None) | Statement::Break | Statement::Continue => {}
        }
    }
}

fn scan_expr_minted_caps(expr: &Expr, minted: &mut BTreeSet<String>) {
    match expr {
        Expr::Call { callee, args, .. } => {
            if let Expr::Variable(name) = &**callee {
                match name.as_str() {
                    "fs_sandbox" => {
                        minted.insert("FsCap".into());
                    }
                    "net_sandbox" => {
                        minted.insert("NetCap".into());
                    }
                    "env_sandbox" => {
                        minted.insert("EnvCap".into());
                    }
                    "config_load" => {
                        minted.insert("ConfigCap".into());
                    }
                    "clock_system" => {
                        minted.insert("ClockCap".into());
                    }
                    "rand_system" => {
                        minted.insert("RandCap".into());
                    }
                    "stdio_cap" => {
                        minted.insert("StdioCap".into());
                    }
                    "kv_open" | "kv_load_snapshot" | "kv_open_try" => {
                        minted.insert("KvStore".into());
                    }
                    "queue_open" | "queue_open_try" => {
                        minted.insert("QueueCap".into());
                    }
                    "sftp_connect" | "sftp_connect_try" => {
                        minted.insert("SftpCap".into());
                    }
                    "email_sandbox" | "email_sandbox_try" => {
                        minted.insert("EmailCap".into());
                    }
                    "pg_connect" | "pg_connect_try" => {
                        minted.insert("PgCap".into());
                    }
                    "mongo_connect" | "mongo_connect_try" => {
                        minted.insert("MongoCap".into());
                    }
                    _ => {}
                }
            }
            scan_expr_minted_caps(callee, minted);
            for a in args {
                scan_expr_minted_caps(a, minted);
            }
        }
        Expr::Pipeline { left, right } | Expr::Binary { left, right, .. } => {
            scan_expr_minted_caps(left, minted);
            scan_expr_minted_caps(right, minted);
        }
        Expr::Unary { operand, .. } | Expr::FieldAccess { base: operand, .. } => {
            scan_expr_minted_caps(operand, minted);
        }
        Expr::Index { base, index } => {
            scan_expr_minted_caps(base, minted);
            scan_expr_minted_caps(index, minted);
        }
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr_minted_caps(condition, minted);
            scan_block_minted_caps(then_branch, minted);
            if let Some(eb) = else_branch {
                scan_block_minted_caps(eb, minted);
            }
        }
        Expr::Block(b) => scan_block_minted_caps(b, minted),
        Expr::ListLiteral(items) => {
            for e in items {
                scan_expr_minted_caps(e, minted);
            }
        }
        Expr::StructInit { fields, .. } => {
            for (_, v) in fields {
                scan_expr_minted_caps(v, minted);
            }
        }
        Expr::Path {
            args: Some(list), ..
        } => {
            for a in list {
                scan_expr_minted_caps(a, minted);
            }
        }
        Expr::Match { target, arms } => {
            scan_expr_minted_caps(target, minted);
            for arm in arms {
                scan_expr_minted_caps(&arm.body, minted);
            }
        }
        Expr::Try(inner) => scan_expr_minted_caps(inner, minted),
        _ => {}
    }
}

fn scan_block_callees(block: &Block, callees: &mut BTreeSet<String>) {
    for stmt in &block.statements {
        match &stmt.node {
            Statement::Let { value, .. }
            | Statement::LetTuple { value, .. }
            | Statement::Assignment { value, .. }
            | Statement::Expr(value)
            | Statement::Spawn(value) => scan_expr_callees(value, callees),
            Statement::IndexAssignment { index, value, .. } => {
                scan_expr_callees(index, callees);
                scan_expr_callees(value, callees);
            }
            Statement::While { condition, body } => {
                scan_expr_callees(condition, callees);
                scan_block_callees(body, callees);
            }
            Statement::For { iter, body, .. } => {
                match iter {
                    ForIter::Range { start, end, .. } => {
                        scan_expr_callees(start, callees);
                        scan_expr_callees(end, callees);
                    }
                    ForIter::Expr(e) => scan_expr_callees(e, callees),
                }
                scan_block_callees(body, callees);
            }
            Statement::Sync(b) => scan_block_callees(b, callees),
            Statement::Return(Some(e)) => scan_expr_callees(e, callees),
            Statement::Return(None) | Statement::Break | Statement::Continue => {}
        }
    }
}

fn scan_expr_callees(expr: &Expr, callees: &mut BTreeSet<String>) {
    match expr {
        Expr::Call { callee, args, .. } => {
            if let Expr::Variable(name) = &**callee {
                callees.insert(name.clone());
            }
            scan_expr_callees(callee, callees);
            for a in args {
                scan_expr_callees(a, callees);
            }
        }
        Expr::Pipeline { left, right } | Expr::Binary { left, right, .. } => {
            scan_expr_callees(left, callees);
            scan_expr_callees(right, callees);
        }
        Expr::Unary { operand, .. } | Expr::FieldAccess { base: operand, .. } => {
            scan_expr_callees(operand, callees);
        }
        Expr::Index { base, index } => {
            scan_expr_callees(base, callees);
            scan_expr_callees(index, callees);
        }
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr_callees(condition, callees);
            scan_block_callees(then_branch, callees);
            if let Some(eb) = else_branch {
                scan_block_callees(eb, callees);
            }
        }
        Expr::Block(b) => scan_block_callees(b, callees),
        Expr::ListLiteral(items) => {
            for e in items {
                scan_expr_callees(e, callees);
            }
        }
        Expr::StructInit { fields, .. } => {
            for (_, v) in fields {
                scan_expr_callees(v, callees);
            }
        }
        Expr::Path {
            args: Some(list), ..
        } => {
            for a in list {
                scan_expr_callees(a, callees);
            }
        }
        Expr::Match { target, arms } => {
            scan_expr_callees(target, callees);
            for arm in arms {
                scan_expr_callees(&arm.body, callees);
            }
        }
        Expr::Try(inner) => scan_expr_callees(inner, callees),
        _ => {}
    }
}

/// Genera el Manifiesto AI-First de un programa `.nk` eliminando cuerpos e implementación interna
/// (ahorro de tokens e inmunidad ante prompt-injection en comentarios de terceros).
pub fn inspect_program(file: &str, prog: &Program) -> ModuleManifest {
    let mut all_caps = BTreeSet::new();
    let mut minted_caps = BTreeSet::new();
    let mut interfaces = Vec::new();
    let mut implementations = Vec::new();
    let mut types = Vec::new();
    let mut functions = Vec::new();

    for decl in &prog.declarations {
        match &decl.node {
            TopLevelDecl::Import(_) => {}
            TopLevelDecl::Struct(s) => {
                for f in &s.fields {
                    collect_caps_from_type(&f.type_expr, &mut all_caps);
                }
                let fs: Vec<String> = s
                    .fields
                    .iter()
                    .map(|f| format!("{}: {}", f.name, format_type_expr(&f.type_expr)))
                    .collect();
                types.push(TypeSummary {
                    docs: s.docs.clone(),
                    name: s.name.clone(),
                    kind: "struct".into(),
                    detail: format!("{{ {} }}", fs.join(", ")),
                    refinement: None,
                });
            }
            TopLevelDecl::Type(t) => {
                collect_caps_from_type(&t.type_expr, &mut all_caps);
                let kind = match &t.type_expr {
                    TypeExpr::Sum(_) => "adt",
                    _ if t.refinement.is_some() => "refined",
                    _ => "alias",
                };
                types.push(TypeSummary {
                    docs: t.docs.clone(),
                    name: t.name.clone(),
                    kind: kind.into(),
                    detail: format_type_expr(&t.type_expr),
                    refinement: t.refinement.as_ref().map(format_expr_compact),
                });
            }
            TopLevelDecl::Interface(iface) => {
                let mut m_summaries = Vec::with_capacity(iface.methods.len());
                for m in &iface.methods {
                    let (params, return_type, capabilities) =
                        summarize_params_and_caps(&m.params, m.return_type.as_ref(), &mut all_caps);
                    let (requires, ensures) = extract_contracts(&m.contracts);
                    let implicit_drops = summarize_implicit_drops(&m.params, None);
                    m_summaries.push(FunctionSummary {
                        docs: m.docs.clone(),
                        name: m.name.clone(),
                        is_task: false,
                        params,
                        return_type,
                        requires,
                        ensures,
                        capabilities,
                        implicit_drops,
                    });
                }
                interfaces.push(InterfaceSummary {
                    docs: iface.docs.clone(),
                    name: iface.name.clone(),
                    methods: m_summaries,
                });
            }
            TopLevelDecl::Impl(imp) => {
                for m in &imp.methods {
                    let _ =
                        summarize_params_and_caps(&m.params, m.return_type.as_ref(), &mut all_caps);
                    scan_block_minted_caps(&m.body, &mut minted_caps);
                }
                implementations.push(ImplSummary {
                    interface_name: imp.interface_name.clone(),
                    target_type: imp.target_type.clone(),
                    methods: imp.methods.iter().map(|m| m.name.clone()).collect(),
                });
            }
            TopLevelDecl::Fn(f) => {
                let (params, return_type, mut capabilities) =
                    summarize_params_and_caps(&f.params, f.return_type.as_ref(), &mut all_caps);
                let mut fn_minted = BTreeSet::new();
                scan_block_minted_caps(&f.body, &mut fn_minted);
                for cap in &fn_minted {
                    minted_caps.insert(cap.clone());
                    if !capabilities.contains(cap) {
                        capabilities.push(cap.clone());
                    }
                }
                capabilities.sort();
                capabilities.dedup();
                let (requires, ensures) = extract_contracts(&f.contracts);
                let implicit_drops = summarize_implicit_drops(&f.params, Some(&f.body));
                functions.push(FunctionSummary {
                    docs: f.docs.clone(),
                    name: f.name.clone(),
                    is_task: false,
                    params,
                    return_type,
                    requires,
                    ensures,
                    capabilities,
                    implicit_drops,
                });
            }
            TopLevelDecl::Task(t) => {
                let (params, return_type, mut capabilities) =
                    summarize_params_and_caps(&t.params, None, &mut all_caps);
                let mut task_minted = BTreeSet::new();
                scan_block_minted_caps(&t.body, &mut task_minted);
                for cap in &task_minted {
                    minted_caps.insert(cap.clone());
                    if !capabilities.contains(cap) {
                        capabilities.push(cap.clone());
                    }
                }
                capabilities.sort();
                capabilities.dedup();
                let implicit_drops = summarize_implicit_drops(&t.params, Some(&t.body));
                functions.push(FunctionSummary {
                    docs: t.docs.clone(),
                    name: t.name.clone(),
                    is_task: true,
                    params,
                    return_type,
                    requires: vec![],
                    ensures: vec![],
                    capabilities,
                    implicit_drops,
                });
            }
            TopLevelDecl::Test(t) => {
                scan_block_minted_caps(&t.body, &mut minted_caps);
            }
        }
    }

    // Propagate capabilities transitively across the call graph so `inspect` never reports
    // `capabilities: []` on a function that calls another function requiring/minting capabilities.
    let mut call_edges: std::collections::HashMap<String, BTreeSet<String>> =
        std::collections::HashMap::new();
    for decl in &prog.declarations {
        match &decl.node {
            TopLevelDecl::Fn(f) => {
                let mut callees = BTreeSet::new();
                scan_block_callees(&f.body, &mut callees);
                call_edges.insert(f.name.clone(), callees);
            }
            TopLevelDecl::Task(t) => {
                let mut callees = BTreeSet::new();
                scan_block_callees(&t.body, &mut callees);
                call_edges.insert(t.name.clone(), callees);
            }
            _ => {}
        }
    }
    let mut fn_caps_map: std::collections::HashMap<String, BTreeSet<String>> = functions
        .iter()
        .map(|f| {
            (
                f.name.clone(),
                f.capabilities.iter().cloned().collect::<BTreeSet<String>>(),
            )
        })
        .collect();
    loop {
        let mut changed = false;
        let snapshot = fn_caps_map.clone();
        for (caller, callees) in &call_edges {
            if let Some(caller_caps) = fn_caps_map.get_mut(caller) {
                for callee in callees {
                    if let Some(callee_caps) = snapshot.get(callee) {
                        for cap in callee_caps {
                            if caller_caps.insert(cap.clone()) {
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    for f in &mut functions {
        if let Some(caps) = fn_caps_map.get(&f.name) {
            f.capabilities = caps.iter().cloned().collect();
        }
    }

    let capabilities_required: Vec<String> = all_caps.into_iter().collect();
    let capabilities_minted: Vec<String> = minted_caps.into_iter().collect();
    let pure_computation = capabilities_required.is_empty() && capabilities_minted.is_empty();

    ModuleManifest {
        file: file.to_string(),
        pure_computation,
        capabilities_required,
        capabilities_minted,
        interfaces,
        implementations,
        types,
        functions,
    }
}

impl ModuleManifest {
    /// Salida por defecto blindada contra *prompt-injection* (omite texto libre y comentarios).
    pub fn to_compact_text(&self) -> String {
        self.render_compact_text(false)
    }

    /// Salida extendida con comentarios de documentación `///` para librerías auditadas.
    pub fn to_compact_text_with_docs(&self) -> String {
        self.render_compact_text(true)
    }

    fn render_compact_text(&self, include_docs: bool) -> String {
        let mut out = String::new();
        out.push_str(&format!("# Nokyma AI Contract Header: {}\n", self.file));
        if self.pure_computation {
            out.push_str("security_profile: PURE_COMPUTATION (zero I/O capabilities)\n");
        } else {
            out.push_str(&format!(
                "security_profile: CAPABILITY_GATED (required=[{}], minted=[{}])\n",
                self.capabilities_required.join(", "),
                self.capabilities_minted.join(", ")
            ));
        }

        for t in &self.types {
            if include_docs {
                for d in &t.docs {
                    out.push_str(&format!("/// {}\n", d));
                }
            }
            match &t.refinement {
                Some(r) => out.push_str(&format!("type {} = {} where {}\n", t.name, t.detail, r)),
                None => out.push_str(&format!("{} {} = {}\n", t.kind, t.name, t.detail)),
            }
        }
        for iface in &self.interfaces {
            if include_docs {
                for d in &iface.docs {
                    out.push_str(&format!("/// {}\n", d));
                }
            }
            out.push_str(&format!("interface {} {{\n", iface.name));
            for m in &iface.methods {
                if include_docs {
                    for d in &m.docs {
                        out.push_str(&format!("  /// {}\n", d));
                    }
                }
                out.push_str(&format!(
                    "  fn {}({}) -> {}\n",
                    m.name,
                    m.params.join(", "),
                    m.return_type
                ));
                for r in &m.requires {
                    out.push_str(&format!("    requires {}\n", r));
                }
                for e in &m.ensures {
                    out.push_str(&format!("    ensures {}\n", e));
                }
            }
            out.push_str("}\n");
        }
        for imp in &self.implementations {
            match &imp.interface_name {
                Some(iname) => out.push_str(&format!(
                    "impl {} for {} [{}]\n",
                    iname,
                    imp.target_type,
                    imp.methods.join(", ")
                )),
                None => out.push_str(&format!(
                    "impl {} [{}]\n",
                    imp.target_type,
                    imp.methods.join(", ")
                )),
            }
        }
        for f in &self.functions {
            if include_docs {
                for d in &f.docs {
                    out.push_str(&format!("/// {}\n", d));
                }
            }
            let kw = if f.is_task { "task" } else { "fn" };
            out.push_str(&format!(
                "{} {}({}) -> {}\n",
                kw,
                f.name,
                f.params.join(", "),
                f.return_type
            ));
            for r in &f.requires {
                out.push_str(&format!("  requires {}\n", r));
            }
            for e in &f.ensures {
                out.push_str(&format!("  ensures {}\n", e));
            }
            for d in &f.implicit_drops {
                out.push_str(&format!("  implicit_drop {}\n", d));
            }
        }
        out
    }

    pub fn to_json(&self) -> String {
        self.render_json(false)
    }

    pub fn to_json_with_docs(&self) -> String {
        self.render_json(true)
    }

    /// Compact index listing only symbol names and capability profile to minimize agent Context Overhead.
    pub fn to_index_json(&self) -> String {
        let caps = join_json_strs(&self.capabilities_required);
        let minted = join_json_strs(&self.capabilities_minted);
        let type_names: Vec<String> = self.types.iter().map(|t| t.name.clone()).collect();
        let iface_names: Vec<String> = self.interfaces.iter().map(|i| i.name.clone()).collect();
        let fn_names: Vec<String> = self.functions.iter().map(|f| f.name.clone()).collect();
        let impls_json: Vec<String> = self
            .implementations
            .iter()
            .map(|imp| {
                let iname = match &imp.interface_name {
                    Some(s) => escape_json_str(s),
                    None => "null".into(),
                };
                format!(
                    "{{\"interface\":{},\"target_type\":{}}}",
                    iname,
                    escape_json_str(&imp.target_type)
                )
            })
            .collect();

        format!(
            "{{\"capabilities_minted\":[{}],\"capabilities_required\":[{}],\"file\":{},\"functions\":[{}],\"implementations\":[{}],\"interfaces\":[{}],\"mode\":\"index\",\"pure_computation\":{},\"types\":[{}]}}",
            minted,
            caps,
            escape_json_str(&self.file),
            join_json_strs(&fn_names),
            impls_json.join(","),
            join_json_strs(&iface_names),
            self.pure_computation,
            join_json_strs(&type_names)
        )
    }

    /// Compact index in plain text.
    pub fn to_index_text(&self) -> String {
        let mut out = format!("# Index: {}\n", self.file);
        out.push_str(&format!(
            "profile: {} (required=[{}], minted=[{}])\n",
            if self.pure_computation {
                "PURE_COMPUTATION"
            } else {
                "CAPABILITY_GATED"
            },
            self.capabilities_required.join(", "),
            self.capabilities_minted.join(", ")
        ));
        if !self.types.is_empty() {
            let names: Vec<&str> = self.types.iter().map(|t| t.name.as_str()).collect();
            out.push_str(&format!("types: {}\n", names.join(", ")));
        }
        if !self.interfaces.is_empty() {
            let names: Vec<&str> = self.interfaces.iter().map(|i| i.name.as_str()).collect();
            out.push_str(&format!("interfaces: {}\n", names.join(", ")));
        }
        if !self.functions.is_empty() {
            let names: Vec<&str> = self.functions.iter().map(|f| f.name.as_str()).collect();
            out.push_str(&format!("functions: {}\n", names.join(", ")));
        }
        out
    }

    /// Returns only refined types and functions with `requires`/`ensures` contracts or capability usage.
    pub fn to_contracts_json(&self) -> String {
        let caps = join_json_strs(&self.capabilities_required);
        let minted = join_json_strs(&self.capabilities_minted);
        let refined_types: Vec<String> = self
            .types
            .iter()
            .filter(|t| t.refinement.is_some())
            .map(|t| {
                let ref_j = match &t.refinement {
                    Some(r) => escape_json_str(r),
                    None => "null".into(),
                };
                format!(
                    "{{\"detail\":{},\"kind\":{},\"name\":{},\"refinement\":{}}}",
                    escape_json_str(&t.detail),
                    escape_json_str(&t.kind),
                    escape_json_str(&t.name),
                    ref_j
                )
            })
            .collect();
        let contract_fns: Vec<String> = self
            .functions
            .iter()
            .filter(|f| {
                !f.requires.is_empty()
                    || !f.ensures.is_empty()
                    || !f.capabilities.is_empty()
                    || !f.implicit_drops.is_empty()
            })
            .map(|f| fn_summary_to_json(f, false))
            .collect();

        format!(
            "{{\"capabilities_minted\":[{}],\"capabilities_required\":[{}],\"file\":{},\"functions\":[{}],\"mode\":\"contracts\",\"pure_computation\":{},\"types\":[{}]}}",
            minted,
            caps,
            escape_json_str(&self.file),
            contract_fns.join(","),
            self.pure_computation,
            refined_types.join(",")
        )
    }

    /// Incremental symbol lookup: exact name match first, then case-insensitive substring fallback.
    pub fn query_symbol_json(&self, symbol: &str, with_docs: bool) -> String {
        let q = symbol.trim();
        let ql = q.to_ascii_lowercase();

        let exact_fns: Vec<&FunctionSummary> =
            self.functions.iter().filter(|f| f.name == q).collect();
        let exact_types: Vec<&TypeSummary> = self.types.iter().filter(|t| t.name == q).collect();
        let exact_ifaces: Vec<&InterfaceSummary> =
            self.interfaces.iter().filter(|i| i.name == q).collect();
        let exact_impls: Vec<&ImplSummary> = self
            .implementations
            .iter()
            .filter(|imp| imp.target_type == q || imp.interface_name.as_deref() == Some(q))
            .collect();

        let has_exact = !exact_fns.is_empty()
            || !exact_types.is_empty()
            || !exact_ifaces.is_empty()
            || !exact_impls.is_empty();

        let fns: Vec<String> = if has_exact {
            exact_fns
                .into_iter()
                .map(|f| fn_summary_to_json(f, with_docs))
                .collect()
        } else {
            self.functions
                .iter()
                .filter(|f| f.name.to_ascii_lowercase().contains(&ql))
                .map(|f| fn_summary_to_json(f, with_docs))
                .collect()
        };

        let types: Vec<String> = if has_exact {
            exact_types
                .into_iter()
                .map(|t| type_summary_to_json(t, with_docs))
                .collect()
        } else {
            self.types
                .iter()
                .filter(|t| t.name.to_ascii_lowercase().contains(&ql))
                .map(|t| type_summary_to_json(t, with_docs))
                .collect()
        };

        let ifaces: Vec<String> = if has_exact {
            exact_ifaces
                .into_iter()
                .map(|i| iface_summary_to_json(i, with_docs))
                .collect()
        } else {
            self.interfaces
                .iter()
                .filter(|i| i.name.to_ascii_lowercase().contains(&ql))
                .map(|i| iface_summary_to_json(i, with_docs))
                .collect()
        };

        let impls: Vec<String> = if has_exact {
            exact_impls.into_iter().map(impl_summary_to_json).collect()
        } else {
            self.implementations
                .iter()
                .filter(|imp| {
                    imp.target_type.to_ascii_lowercase().contains(&ql)
                        || imp
                            .interface_name
                            .as_deref()
                            .map(|n| n.to_ascii_lowercase().contains(&ql))
                            .unwrap_or(false)
                })
                .map(impl_summary_to_json)
                .collect()
        };

        format!(
            "{{\"ok\":true,\"file\":{},\"mode\":\"symbol\",\"query\":{},\"matches\":{{\"functions\":[{}],\"implementations\":[{}],\"interfaces\":[{}],\"types\":[{}]}}}}",
            escape_json_str(&self.file),
            escape_json_str(q),
            fns.join(","),
            impls.join(","),
            ifaces.join(","),
            types.join(",")
        )
    }

    fn render_json(&self, include_docs: bool) -> String {
        let caps = join_json_strs(&self.capabilities_required);
        let minted = join_json_strs(&self.capabilities_minted);
        let types_json: Vec<String> = self
            .types
            .iter()
            .map(|t| {
                let ref_j = match &t.refinement {
                    Some(r) => escape_json_str(r),
                    None => "null".into(),
                };
                let docs_field = if include_docs {
                    format!(",\"docs\":[{}]", join_json_strs(&t.docs))
                } else {
                    String::new()
                };
                format!(
                    "{{\"detail\":{}{},\"kind\":{},\"name\":{},\"refinement\":{}}}",
                    escape_json_str(&t.detail),
                    docs_field,
                    escape_json_str(&t.kind),
                    escape_json_str(&t.name),
                    ref_j
                )
            })
            .collect();

        let ifaces_json: Vec<String> = self
            .interfaces
            .iter()
            .map(|i| {
                let ms: Vec<String> = i
                    .methods
                    .iter()
                    .map(|m| fn_summary_to_json(m, include_docs))
                    .collect();
                let docs_field = if include_docs {
                    format!("\"docs\":[{}],", join_json_strs(&i.docs))
                } else {
                    String::new()
                };
                format!(
                    "{{{}\"methods\":[{}],\"name\":{}}}",
                    docs_field,
                    ms.join(","),
                    escape_json_str(&i.name)
                )
            })
            .collect();

        let impls_json: Vec<String> = self
            .implementations
            .iter()
            .map(|imp| {
                let iname = match &imp.interface_name {
                    Some(s) => escape_json_str(s),
                    None => "null".into(),
                };
                format!(
                    "{{\"interface\":{},\"methods\":[{}],\"target_type\":{}}}",
                    iname,
                    join_json_strs(&imp.methods),
                    escape_json_str(&imp.target_type)
                )
            })
            .collect();

        let fns_json: Vec<String> = self
            .functions
            .iter()
            .map(|f| fn_summary_to_json(f, include_docs))
            .collect();

        format!(
            "{{\"capabilities_minted\":[{}],\"capabilities_required\":[{}],\"file\":{},\"functions\":[{}],\"implementations\":[{}],\"interfaces\":[{}],\"pure_computation\":{},\"types\":[{}]}}",
            minted,
            caps,
            escape_json_str(&self.file),
            fns_json.join(","),
            impls_json.join(","),
            ifaces_json.join(","),
            self.pure_computation,
            types_json.join(",")
        )
    }
}

fn fn_summary_to_json(f: &FunctionSummary, include_docs: bool) -> String {
    let kind = if f.is_task { "task" } else { "fn" };
    let docs_field = if include_docs {
        format!(",\"docs\":[{}]", join_json_strs(&f.docs))
    } else {
        String::new()
    };
    let drops_field = if !f.implicit_drops.is_empty() {
        format!(
            ",\"implicit_drops\":[{}]",
            join_json_strs(&f.implicit_drops)
        )
    } else {
        String::new()
    };
    format!(
        "{{\"capabilities\":[{}]{},\"ensures\":[{}]{},\"kind\":{},\"name\":{},\"params\":[{}],\"requires\":[{}],\"return_type\":{}}}",
        join_json_strs(&f.capabilities),
        docs_field,
        join_json_strs(&f.ensures),
        drops_field,
        escape_json_str(kind),
        escape_json_str(&f.name),
        join_json_strs(&f.params),
        join_json_strs(&f.requires),
        escape_json_str(&f.return_type)
    )
}

fn type_summary_to_json(t: &TypeSummary, include_docs: bool) -> String {
    let ref_j = match &t.refinement {
        Some(r) => escape_json_str(r),
        None => "null".into(),
    };
    let docs_field = if include_docs {
        format!(",\"docs\":[{}]", join_json_strs(&t.docs))
    } else {
        String::new()
    };
    format!(
        "{{\"detail\":{}{},\"kind\":{},\"name\":{},\"refinement\":{}}}",
        escape_json_str(&t.detail),
        docs_field,
        escape_json_str(&t.kind),
        escape_json_str(&t.name),
        ref_j
    )
}

fn iface_summary_to_json(i: &InterfaceSummary, include_docs: bool) -> String {
    let ms: Vec<String> = i
        .methods
        .iter()
        .map(|m| fn_summary_to_json(m, include_docs))
        .collect();
    let docs_field = if include_docs {
        format!("\"docs\":[{}],", join_json_strs(&i.docs))
    } else {
        String::new()
    };
    format!(
        "{{{}\"methods\":[{}],\"name\":{}}}",
        docs_field,
        ms.join(","),
        escape_json_str(&i.name)
    )
}

fn impl_summary_to_json(imp: &ImplSummary) -> String {
    let iname = match &imp.interface_name {
        Some(s) => escape_json_str(s),
        None => "null".into(),
    };
    format!(
        "{{\"interface\":{},\"methods\":[{}],\"target_type\":{}}}",
        iname,
        join_json_strs(&imp.methods),
        escape_json_str(&imp.target_type)
    )
}

fn join_json_strs(items: &[String]) -> String {
    items
        .iter()
        .map(|s| escape_json_str(s))
        .collect::<Vec<String>>()
        .join(",")
}
