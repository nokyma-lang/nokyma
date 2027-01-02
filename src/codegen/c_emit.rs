//! Emisor Ahead-of-Time (AOT) desde `Nokyma IR` (post-Perceus) hacia ISO C11 optimizado (`-O3` SIMD).
//!
//! Incluye dos niveles complementarios:
//! 1. **Especialización Escalar Directa (`nk_raw_*`):** las funciones puramente numéricas/booleanas (`Int`, `Float`, `Bool`,
//!    bucles `while`, `if`, recursión y contratos `requires`/`ensures`/`where`) se emiten directamente sobre registros
//!    nativos `int64_t` / `double` / `bool` sin etiquetado ni *boxing* (velocidad 1:1 con C/Rust).
//! 2. **Motor General Perceus (`nk_fn_*`):** soporta `String`, `List[T]`, `Struct`, `Enum` + `match` anidado y
//!    `Matrix` 2D contigua con reutilización *in-place* cero-copia (`rc == 1`) y kernels SIMD por bloques.

use super::c_runtime::{C11_PERCEUS_RUNTIME, C11_RT_CABI_BRIDGE};
use crate::frontend::ast::{BinaryOp, Literal, UnaryOp};
use crate::ir::{IrExpr, IrFunction, IrModule, IrPattern, IrStmt, IrType};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write;

const AOT_STDLIB_MAP: &[(&str, &str)] = &[
    ("assert", "nk_std_assert"),
    ("print", "nk_std_print"),
    ("to_string", "nk_std_to_string"),
    ("to_int", "nk_std_to_int"),
    ("to_float", "nk_std_to_float"),
    ("channel", "nk_std_channel"),
    ("channel_bounded", "nk_std_channel_bounded"),
    ("channel_waiter_count", "nk_std_channel_waiter_count"),
    ("send", "nk_std_send"),
    ("recv", "nk_std_recv"),
    ("recv_timeout_or", "nk_std_recv_timeout_or"),
    ("current_cancel_token", "nk_std_current_cancel_token"),
    ("is_cancelled", "nk_std_is_cancelled"),
    ("cancel_token", "nk_std_cancel_token"),
    ("send_cancelable", "nk_std_send_cancelable"),
    ("recv_cancelable", "nk_std_recv_cancelable"),
    ("recv_timeout_cancelable", "nk_std_recv_timeout_cancelable"),
    ("sleep_ms", "nk_std_sleep_ms"),
    ("str_starts_with", "nk_std_str_starts_with"),
    ("str_slice", "nk_std_str_slice"),
    ("map_new", "nk_std_map_new"),
    ("map_set", "nk_std_map_set"),
    ("map_get", "nk_std_map_get"),
    ("map_get_or", "nk_std_map_get"),
    ("map_has", "nk_std_map_has"),
    ("map_remove", "nk_std_map_remove"),
    ("map_keys", "nk_std_map_keys"),
    ("map_values", "nk_std_map_values"),
    ("map_len", "nk_std_map_len"),
    ("json_parse", "nk_std_json_parse"),
    ("jdoc_str", "nk_std_jdoc_str"),
    ("jdoc_int", "nk_std_jdoc_int"),
    ("money_from_minor", "nk_std_money_from_minor"),
    ("money_format", "nk_std_money_format"),
    ("i18n_format_iso8601", "nk_std_i18n_format_iso8601"),
    ("clock_fixed", "nk_std_clock_fixed"),
    ("clock_now_ms", "nk_std_clock_now_ms"),
    ("http_aot_bind", "nk_std_http_aot_bind"),
    ("http_aot_addr", "nk_std_http_aot_addr"),
    ("http_aot_serve_once", "nk_std_http_aot_serve_once"),
    ("http_aot_close", "nk_std_http_aot_close"),
    ("json_valid", "nk_std_json_valid"),
    ("sha256", "nk_std_sha256_hex"),
    ("hmac_sha256", "nk_std_hmac_sha256_hex"),
    ("base64_encode", "nk_std_base64_encode"),
    ("fs_sandbox", "nk_std_fs_sandbox"),
    ("fs_write_text", "nk_std_fs_write_text"),
    ("fs_read_text", "nk_std_fs_read_text"),
    ("fs_exists", "nk_std_fs_exists"),
    ("net_sandbox", "nk_std_net_sandbox"),
    ("net_narrow", "nk_std_net_narrow"),
    ("http_listen", "nk_std_http_listen"),
    ("http_listener_addr", "nk_std_http_listener_addr"),
    ("http_accept_once", "nk_std_http_accept_once"),
    ("http_accept_req", "nk_std_http_accept_req"),
    ("http_respond", "nk_std_http_respond"),
    ("http_json", "nk_std_http_json"),
    ("pg_connect", "nk_std_pg_connect"),
    ("pg_exec", "nk_std_pg_exec"),
    ("pg_query_json", "nk_std_pg_query_json"),
    ("matrix_zeros", "nk_std_matrix_zeros"),
    ("matrix_fill", "nk_std_matrix_fill"),
    ("matrix_identity", "nk_std_matrix_identity"),
    ("matrix_from_list", "nk_std_matrix_from_list"),
    ("matrix_rows", "nk_std_matrix_rows"),
    ("matrix_cols", "nk_std_matrix_cols"),
    ("matrix_get", "nk_std_matrix_get"),
    ("matrix_set", "nk_std_matrix_set"),
    ("matrix_scale", "nk_std_matrix_scale"),
    ("matrix_relu", "nk_std_matrix_relu"),
    ("matrix_add", "nk_std_matrix_add"),
    ("matrix_sub", "nk_std_matrix_sub"),
    ("matrix_hadamard", "nk_std_matrix_hadamard"),
    ("matrix_matmul", "nk_std_matrix_matmul"),
    ("matrix_transpose", "nk_std_matrix_transpose"),
    ("matrix_sum", "nk_std_matrix_sum"),
    ("matrix_dot", "nk_std_matrix_dot"),
];

/// Canonical list of stdlib primitives supported by the ISO C11 AOT backend.
pub(crate) fn supported_aot_primitives() -> Vec<&'static str> {
    AOT_STDLIB_MAP.iter().map(|(name, _)| *name).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawScalar {
    Int,
    Float,
    Bool,
}

impl RawScalar {
    fn c_type(self) -> &'static str {
        match self {
            RawScalar::Int => "int64_t",
            RawScalar::Float => "double",
            RawScalar::Bool => "bool",
        }
    }

    fn zero_lit(self) -> &'static str {
        match self {
            RawScalar::Int => "0LL",
            RawScalar::Float => "0.0",
            RawScalar::Bool => "false",
        }
    }

    fn wrap_fn(self) -> &'static str {
        match self {
            RawScalar::Int => "nk_int",
            RawScalar::Float => "nk_float",
            RawScalar::Bool => "nk_bool",
        }
    }

    fn unwrap_field(self) -> &'static str {
        match self {
            RawScalar::Int => ".u.i",
            RawScalar::Float => ".u.f",
            RawScalar::Bool => ".u.b",
        }
    }
}

fn mangle_ident(prefix: &str, raw: &str) -> String {
    let mut out = format!("{}_", prefix);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else {
            let _ = write!(out, "_{:02x}", ch as u32);
        }
    }
    out
}

fn escape_c_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            c if (0x20..=0x7e).contains(&c) => out.push(c as char),
            c => {
                let _ = write!(out, "\\{:03o}", c);
            }
        }
    }
    out.push('"');
    out
}

fn resolve_scalar_type(ty: &IrType, aliases: &HashMap<String, IrType>) -> Option<RawScalar> {
    match ty {
        IrType::Named(n) => match n.as_str() {
            "Int" => Some(RawScalar::Int),
            "Float" => Some(RawScalar::Float),
            "Bool" => Some(RawScalar::Bool),
            other => aliases
                .get(other)
                .and_then(|base| resolve_scalar_type(base, aliases)),
        },
        IrType::Unique(inner) | IrType::Borrow(inner) | IrType::BorrowMut(inner) => {
            resolve_scalar_type(inner, aliases)
        }
        IrType::Unit => None,
    }
}

fn infer_scalar_expr(
    expr: &IrExpr,
    vars: &BTreeMap<String, RawScalar>,
    fn_sigs: &HashMap<String, (Vec<RawScalar>, RawScalar)>,
) -> Option<RawScalar> {
    match expr {
        IrExpr::Literal(Literal::Int(_)) => Some(RawScalar::Int),
        IrExpr::Literal(Literal::Float(_)) => Some(RawScalar::Float),
        IrExpr::Literal(Literal::Bool(_)) => Some(RawScalar::Bool),
        IrExpr::Var(v) | IrExpr::Move(v) => vars.get(v).copied(),
        IrExpr::Unary { op, operand } => {
            let sub = infer_scalar_expr(operand, vars, fn_sigs)?;
            match op {
                UnaryOp::Neg if matches!(sub, RawScalar::Int | RawScalar::Float) => Some(sub),
                UnaryOp::Not if sub == RawScalar::Bool => Some(RawScalar::Bool),
                _ => None,
            }
        }
        IrExpr::Binary { op, left, right } => {
            let l = infer_scalar_expr(left, vars, fn_sigs)?;
            let r = infer_scalar_expr(right, vars, fn_sigs)?;
            if l != r {
                return None;
            }
            match op {
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div
                    if matches!(l, RawScalar::Int | RawScalar::Float) =>
                {
                    Some(l)
                }
                BinaryOp::Mod if l == RawScalar::Int => Some(RawScalar::Int),
                BinaryOp::Eq
                | BinaryOp::Neq
                | BinaryOp::Gt
                | BinaryOp::Lt
                | BinaryOp::Gte
                | BinaryOp::Lte => Some(RawScalar::Bool),
                BinaryOp::And | BinaryOp::Or if l == RawScalar::Bool => Some(RawScalar::Bool),
                _ => None,
            }
        }
        IrExpr::Call { callee, args } => {
            let IrExpr::Var(fname) = &**callee else {
                return None;
            };
            let (param_tys, ret_ty) = fn_sigs.get(fname)?;
            if param_tys.len() != args.len() {
                return None;
            }
            for (arg, expected) in args.iter().zip(param_tys) {
                if infer_scalar_expr(arg, vars, fn_sigs)? != *expected {
                    return None;
                }
            }
            Some(*ret_ty)
        }
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            if infer_scalar_expr(condition, vars, fn_sigs)? != RawScalar::Bool {
                return None;
            }
            let else_b = else_branch.as_ref()?;
            let mut tv = vars.clone();
            let mut ev = vars.clone();
            let t_ty = check_scalar_block_expr(then_branch, &mut tv, fn_sigs)?;
            let e_ty = check_scalar_block_expr(else_b, &mut ev, fn_sigs)?;
            if t_ty == e_ty { Some(t_ty) } else { None }
        }
        _ => None,
    }
}

fn check_scalar_block_stmts(
    stmts: &[IrStmt],
    vars: &mut BTreeMap<String, RawScalar>,
    fn_sigs: &HashMap<String, (Vec<RawScalar>, RawScalar)>,
    ret_ty: RawScalar,
    must_yield_ret: bool,
) -> bool {
    for (idx, st) in stmts.iter().enumerate() {
        let need_ret = must_yield_ret && (idx + 1 == stmts.len());
        match st {
            IrStmt::Dup(_) | IrStmt::Drop(_) | IrStmt::Break | IrStmt::Continue => {}
            IrStmt::Let { name, value } => {
                let Some(v_ty) = infer_scalar_expr(value, vars, fn_sigs) else {
                    return false;
                };
                if let Some(prev) = vars.get(name) {
                    if *prev != v_ty {
                        return false;
                    }
                } else {
                    vars.insert(name.clone(), v_ty);
                }
            }
            IrStmt::Assign { target, value } => {
                let Some(v_ty) = infer_scalar_expr(value, vars, fn_sigs) else {
                    return false;
                };
                if vars.get(target) != Some(&v_ty) {
                    return false;
                }
            }
            IrStmt::Assert { condition, .. } => {
                if infer_scalar_expr(condition, vars, fn_sigs) != Some(RawScalar::Bool) {
                    return false;
                }
            }
            IrStmt::While { condition, body } => {
                if infer_scalar_expr(condition, vars, fn_sigs) != Some(RawScalar::Bool) {
                    return false;
                }
                if !check_scalar_block_stmts(body, vars, fn_sigs, ret_ty, false) {
                    return false;
                }
            }
            IrStmt::Return(Some(expr)) => {
                if infer_scalar_expr(expr, vars, fn_sigs) != Some(ret_ty) {
                    return false;
                }
            }
            IrStmt::Expr(IrExpr::If {
                condition,
                then_branch,
                else_branch,
            }) if !need_ret => {
                if infer_scalar_expr(condition, vars, fn_sigs) != Some(RawScalar::Bool) {
                    return false;
                }
                if !check_scalar_block_stmts(then_branch, vars, fn_sigs, ret_ty, false) {
                    return false;
                }
                if let Some(eb) = else_branch
                    && !check_scalar_block_stmts(eb, vars, fn_sigs, ret_ty, false)
                {
                    return false;
                }
            }
            IrStmt::Expr(e) => {
                let Some(ety) = infer_scalar_expr(e, vars, fn_sigs) else {
                    return false;
                };
                if need_ret && ety != ret_ty {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn check_scalar_block_expr(
    stmts: &[IrStmt],
    vars: &mut BTreeMap<String, RawScalar>,
    fn_sigs: &HashMap<String, (Vec<RawScalar>, RawScalar)>,
) -> Option<RawScalar> {
    if stmts.is_empty() {
        return None;
    }
    for st in &stmts[..stmts.len() - 1] {
        match st {
            IrStmt::Dup(_) | IrStmt::Drop(_) => {}
            IrStmt::Let { name, value } => {
                let t = infer_scalar_expr(value, vars, fn_sigs)?;
                if let Some(prev) = vars.get(name) {
                    if *prev != t {
                        return None;
                    }
                } else {
                    vars.insert(name.clone(), t);
                }
            }
            IrStmt::Assign { target, value } => {
                let t = infer_scalar_expr(value, vars, fn_sigs)?;
                if vars.get(target) != Some(&t) {
                    return None;
                }
            }
            IrStmt::Assert { condition, .. } => {
                if infer_scalar_expr(condition, vars, fn_sigs)? != RawScalar::Bool {
                    return None;
                }
            }
            _ => return None,
        }
    }
    match stmts.last()? {
        IrStmt::Expr(e) => infer_scalar_expr(e, vars, fn_sigs),
        _ => None,
    }
}

type ScalarFnMap = HashMap<String, (Vec<RawScalar>, RawScalar, BTreeMap<String, RawScalar>)>;

fn discover_scalar_functions(module: &IrModule) -> ScalarFnMap {
    let mut aliases = HashMap::new();
    for td in &module.types {
        aliases.insert(td.name.clone(), td.base_type.clone());
    }

    let mut candidate_sigs: HashMap<String, (Vec<RawScalar>, RawScalar)> = HashMap::new();
    for f in &module.functions {
        if f.is_task {
            continue;
        }
        let Some(ret) = resolve_scalar_type(&f.return_type, &aliases) else {
            continue;
        };
        let mut p_tys = Vec::with_capacity(f.params.len());
        let mut all_ok = true;
        for p in &f.params {
            if let Some(pt) = resolve_scalar_type(&p.ty, &aliases) {
                p_tys.push(pt);
            } else {
                all_ok = false;
                break;
            }
        }
        if all_ok {
            candidate_sigs.insert(f.name.clone(), (p_tys, ret));
        }
    }

    let mut verified_vars: HashMap<String, BTreeMap<String, RawScalar>> = HashMap::new();
    loop {
        let mut removed = Vec::new();
        verified_vars.clear();
        for f in &module.functions {
            let Some((p_tys, ret_ty)) = candidate_sigs.get(&f.name) else {
                continue;
            };
            let mut vars = BTreeMap::new();
            for (p, pt) in f.params.iter().zip(p_tys) {
                vars.insert(p.name.clone(), *pt);
            }
            if check_scalar_block_stmts(&f.body, &mut vars, &candidate_sigs, *ret_ty, true) {
                verified_vars.insert(f.name.clone(), vars);
            } else {
                removed.push(f.name.clone());
            }
        }
        if removed.is_empty() {
            break;
        }
        for r in removed {
            candidate_sigs.remove(&r);
        }
    }

    let mut out = HashMap::new();
    for (name, (ps, ret)) in candidate_sigs {
        if let Some(vars) = verified_vars.remove(&name) {
            out.insert(name, (ps, ret, vars));
        }
    }
    out
}

struct ScalarEmitter<'a> {
    out: &'a mut String,
    tmp_seq: usize,
    non_neg_vars: HashSet<String>,
    bounded_inc_vars: HashSet<String>,
    emit_cancel: bool,
}

fn expr_preserves_non_neg(expr: &IrExpr, var: &str) -> bool {
    match expr {
        IrExpr::Literal(Literal::Int(k)) => *k >= 0,
        IrExpr::Var(v) | IrExpr::Move(v) => v == var,
        IrExpr::Binary { op, left, right } => match op {
            BinaryOp::Div => {
                expr_preserves_non_neg(left, var)
                    && matches!(&**right, IrExpr::Literal(Literal::Int(k)) if *k > 0)
            }
            BinaryOp::Add | BinaryOp::Mul => {
                expr_preserves_non_neg(left, var) && expr_preserves_non_neg(right, var)
            }
            _ => false,
        },
        _ => false,
    }
}

fn stmts_preserve_non_neg(stmts: &[IrStmt], var: &str) -> bool {
    for st in stmts {
        match st {
            IrStmt::Assign { target, value } if target == var => {
                if !expr_preserves_non_neg(value, var) {
                    return false;
                }
            }
            IrStmt::While { body, .. } => {
                if !stmts_preserve_non_neg(body, var) {
                    return false;
                }
            }
            IrStmt::Expr(IrExpr::If {
                then_branch,
                else_branch,
                ..
            }) => {
                if !stmts_preserve_non_neg(then_branch, var) {
                    return false;
                }
                if let Some(eb) = else_branch
                    && !stmts_preserve_non_neg(eb, var)
                {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

fn count_unit_increments(stmts: &[IrStmt], var: &str) -> Option<usize> {
    let mut count = 0usize;
    for st in stmts {
        match st {
            IrStmt::Assign { target, value } if target == var => {
                if let IrExpr::Binary {
                    op: BinaryOp::Add,
                    left,
                    right,
                } = value
                    && matches!(&**left, IrExpr::Var(v) | IrExpr::Move(v) if v == var)
                    && matches!(&**right, IrExpr::Literal(Literal::Int(1)))
                {
                    count += 1;
                    continue;
                }
                return None;
            }
            IrStmt::While { body, .. } => {
                count += count_unit_increments(body, var)?;
            }
            IrStmt::Expr(IrExpr::If {
                then_branch,
                else_branch,
                ..
            }) => {
                count += count_unit_increments(then_branch, var)?;
                if let Some(eb) = else_branch {
                    count += count_unit_increments(eb, var)?;
                }
            }
            _ => {}
        }
    }
    Some(count)
}

impl<'a> ScalarEmitter<'a> {
    fn fresh_tmp(&mut self, ty: RawScalar) -> String {
        let n = format!("_stmp_{}", self.tmp_seq);
        self.tmp_seq += 1;
        let _ = writeln!(self.out, "    {} {} = {};", ty.c_type(), n, ty.zero_lit());
        n
    }

    fn is_non_neg_expr(&self, expr: &IrExpr) -> bool {
        match expr {
            IrExpr::Literal(Literal::Int(k)) => *k >= 0,
            IrExpr::Var(v) | IrExpr::Move(v) => self.non_neg_vars.contains(v),
            _ => false,
        }
    }

    fn is_known_int_expr(&self, expr: &IrExpr, vars: &BTreeMap<String, RawScalar>) -> bool {
        match expr {
            IrExpr::Literal(Literal::Int(_)) => true,
            IrExpr::Var(v) | IrExpr::Move(v) => vars.get(v) == Some(&RawScalar::Int),
            _ => false,
        }
    }

    fn emit_expr(&mut self, expr: &IrExpr, vars: &BTreeMap<String, RawScalar>) -> String {
        match expr {
            IrExpr::Literal(Literal::Int(v)) => format!("{}LL", v),
            IrExpr::Literal(Literal::Float(v)) => format!("{:.17e}", v),
            IrExpr::Literal(Literal::Bool(b)) => if *b { "true" } else { "false" }.into(),
            IrExpr::Var(v) | IrExpr::Move(v) => mangle_ident("sv", v),
            IrExpr::Unary { op, operand } => {
                let sub = self.emit_expr(operand, vars);
                match op {
                    UnaryOp::Neg => format!("(-({}))", sub),
                    UnaryOp::Not => format!("(!({}))", sub),
                }
            }
            IrExpr::Binary { op, left, right } => {
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    let res = self.fresh_tmp(RawScalar::Bool);
                    let l = self.emit_expr(left, vars);
                    if *op == BinaryOp::And {
                        let _ = writeln!(self.out, "    if ({}) {{", l);
                        let r = self.emit_expr(right, vars);
                        let _ = writeln!(self.out, "        {} = {};", res, r);
                        let _ = writeln!(self.out, "    }} else {{ {} = false; }}", res);
                    } else {
                        let _ = writeln!(self.out, "    if ({}) {{ {} = true; }} else {{", l, res);
                        let r = self.emit_expr(right, vars);
                        let _ = writeln!(self.out, "        {} = {};", res, r);
                        let _ = writeln!(self.out, "    }}");
                    }
                    return res;
                }
                let l = self.emit_expr(left, vars);
                let r = self.emit_expr(right, vars);
                match op {
                    BinaryOp::Add => {
                        if let (IrExpr::Var(v) | IrExpr::Move(v), IrExpr::Literal(Literal::Int(1))) =
                            (&**left, &**right)
                            && self.bounded_inc_vars.contains(v)
                        {
                            return format!("(({}) + 1LL)", l);
                        }
                        if self.is_known_int_expr(left, vars) || self.is_known_int_expr(right, vars)
                        {
                            return format!("nk_i64_add(({}), ({}))", l, r);
                        }
                        return format!(
                            "_Generic(({}), double: nk_f64_add, default: nk_i64_add)(({}), ({}))",
                            l, l, r
                        );
                    }
                    BinaryOp::Sub => {
                        if self.is_known_int_expr(left, vars) || self.is_known_int_expr(right, vars)
                        {
                            return format!("nk_i64_sub(({}), ({}))", l, r);
                        }
                        return format!(
                            "_Generic(({}), double: nk_f64_sub, default: nk_i64_sub)(({}), ({}))",
                            l, l, r
                        );
                    }
                    BinaryOp::Mul => {
                        if self.is_known_int_expr(left, vars) || self.is_known_int_expr(right, vars)
                        {
                            return format!("nk_i64_mul(({}), ({}))", l, r);
                        }
                        return format!(
                            "_Generic(({}), double: nk_f64_mul, default: nk_i64_mul)(({}), ({}))",
                            l, l, r
                        );
                    }
                    BinaryOp::Div => {
                        if let IrExpr::Literal(Literal::Int(k)) = &**right
                            && *k > 0
                            && self.is_known_int_expr(left, vars)
                        {
                            if *k == 2 && self.is_non_neg_expr(left) {
                                return format!("(({}) >> 1)", l);
                            }
                            return format!("(({}) / {}LL)", l, k);
                        }
                        return format!(
                            "_Generic(({}), double: nk_f64_div, default: nk_i64_div)(({}), ({}))",
                            l, l, r
                        );
                    }
                    BinaryOp::Mod => {
                        if let IrExpr::Literal(Literal::Int(k)) = &**right
                            && *k > 0
                        {
                            if *k == 2 && self.is_non_neg_expr(left) {
                                return format!("(({}) & 1LL)", l);
                            }
                            return format!("(({}) % {}LL)", l, k);
                        }
                        return format!("nk_i64_mod(({}), ({}))", l, r);
                    }
                    _ => {}
                }
                let c_op = match op {
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    BinaryOp::Div => "/",
                    BinaryOp::Mod => "%",
                    BinaryOp::Eq => "==",
                    BinaryOp::Neq => "!=",
                    BinaryOp::Gt => ">",
                    BinaryOp::Lt => "<",
                    BinaryOp::Gte => ">=",
                    BinaryOp::Lte => "<=",
                    _ => unreachable!(),
                };
                format!("(({}) {} ({}))", l, c_op, r)
            }
            IrExpr::Call { callee, args } => {
                let IrExpr::Var(fname) = &**callee else {
                    unreachable!()
                };
                let evaled: Vec<String> = args.iter().map(|a| self.emit_expr(a, vars)).collect();
                format!("{}({})", mangle_ident("nk_raw", fname), evaled.join(", "))
            }
            IrExpr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let ty = self.expr_type(then_branch, vars);
                let res = self.fresh_tmp(ty);
                let c = self.emit_expr(condition, vars);
                let _ = writeln!(self.out, "    if ({}) {{", c);
                let tv = self.emit_block_expr(then_branch, vars);
                let _ = writeln!(self.out, "        {} = {};", res, tv);
                let _ = writeln!(self.out, "    }} else {{");
                let ev = self.emit_block_expr(else_branch.as_ref().unwrap(), vars);
                let _ = writeln!(self.out, "        {} = {};", res, ev);
                let _ = writeln!(self.out, "    }}");
                res
            }
            _ => unreachable!(),
        }
    }

    fn expr_type(&self, stmts: &[IrStmt], vars: &BTreeMap<String, RawScalar>) -> RawScalar {
        match stmts.last().unwrap() {
            IrStmt::Expr(IrExpr::Literal(Literal::Int(_))) => RawScalar::Int,
            IrStmt::Expr(IrExpr::Literal(Literal::Float(_))) => RawScalar::Float,
            IrStmt::Expr(IrExpr::Literal(Literal::Bool(_))) => RawScalar::Bool,
            IrStmt::Expr(IrExpr::Var(v) | IrExpr::Move(v)) => vars[v],
            IrStmt::Expr(IrExpr::Binary { op, left, .. }) => match op {
                BinaryOp::Eq
                | BinaryOp::Neq
                | BinaryOp::Gt
                | BinaryOp::Lt
                | BinaryOp::Gte
                | BinaryOp::Lte
                | BinaryOp::And
                | BinaryOp::Or => RawScalar::Bool,
                _ => match &**left {
                    IrExpr::Literal(Literal::Float(_)) => RawScalar::Float,
                    IrExpr::Var(v) | IrExpr::Move(v) if vars.get(v) == Some(&RawScalar::Float) => {
                        RawScalar::Float
                    }
                    _ => RawScalar::Int,
                },
            },
            _ => RawScalar::Int,
        }
    }

    fn emit_block_expr(&mut self, stmts: &[IrStmt], vars: &BTreeMap<String, RawScalar>) -> String {
        for st in &stmts[..stmts.len() - 1] {
            self.emit_stmt(st, vars, false);
        }
        match stmts.last().unwrap() {
            IrStmt::Expr(e) => self.emit_expr(e, vars),
            _ => unreachable!(),
        }
    }

    fn emit_stmt(&mut self, st: &IrStmt, vars: &BTreeMap<String, RawScalar>, ret_last: bool) {
        match st {
            IrStmt::Dup(_) | IrStmt::Drop(_) => {}
            IrStmt::Let { name, value } => {
                let rhs = self.emit_expr(value, vars);
                let _ = writeln!(self.out, "    {} = {};", mangle_ident("sv", name), rhs);
            }
            IrStmt::Assign { target, value } => {
                let rhs = self.emit_expr(value, vars);
                let _ = writeln!(self.out, "    {} = {};", mangle_ident("sv", target), rhs);
            }
            IrStmt::Assert { condition, message } => {
                let c = self.emit_expr(condition, vars);
                let _ = writeln!(self.out, "    nk_assert({}, {});", c, escape_c_str(message));
            }
            IrStmt::While { condition, body } => {
                let mut added_non_neg = None;
                let mut added_bounded = None;
                if let IrExpr::Binary { op, left, right } = condition
                    && let (IrExpr::Var(v) | IrExpr::Move(v), IrExpr::Literal(Literal::Int(k))) =
                        (&**left, &**right)
                {
                    if matches!(op, BinaryOp::Gt | BinaryOp::Gte)
                        && *k >= 0
                        && stmts_preserve_non_neg(body, v)
                        && self.non_neg_vars.insert(v.clone())
                    {
                        added_non_neg = Some(v.clone());
                    }
                    if matches!(op, BinaryOp::Lt | BinaryOp::Lte)
                        && *k < i64::MAX
                        && count_unit_increments(body, v) == Some(1)
                        && self.bounded_inc_vars.insert(v.clone())
                    {
                        added_bounded = Some(v.clone());
                    }
                }
                let _ = writeln!(self.out, "    while (1) {{");
                if self.emit_cancel {
                    let _ = writeln!(self.out, "        nk_cancel_checkpoint();");
                }
                let c = self.emit_expr(condition, vars);
                let _ = writeln!(self.out, "        if (!({})) break;", c);
                for b in body {
                    self.emit_stmt(b, vars, false);
                }
                let _ = writeln!(self.out, "    }}");
                if let Some(v) = added_non_neg {
                    self.non_neg_vars.remove(&v);
                }
                if let Some(v) = added_bounded {
                    self.bounded_inc_vars.remove(&v);
                }
            }
            IrStmt::Break => {
                let _ = writeln!(self.out, "    break;");
            }
            IrStmt::Continue => {
                let _ = writeln!(self.out, "    continue;");
            }
            IrStmt::Return(Some(e)) => {
                let v = self.emit_expr(e, vars);
                let _ = writeln!(self.out, "    return {};", v);
            }
            IrStmt::Expr(IrExpr::If {
                condition,
                then_branch,
                else_branch,
            }) if !ret_last => {
                let c = self.emit_expr(condition, vars);
                let _ = writeln!(self.out, "    if ({}) {{", c);
                for s in then_branch {
                    self.emit_stmt(s, vars, false);
                }
                if let Some(eb) = else_branch {
                    let _ = writeln!(self.out, "    }} else {{");
                    for s in eb {
                        self.emit_stmt(s, vars, false);
                    }
                }
                let _ = writeln!(self.out, "    }}");
            }
            IrStmt::Expr(e) => {
                let v = self.emit_expr(e, vars);
                if ret_last {
                    let _ = writeln!(self.out, "    return {};", v);
                } else {
                    let _ = writeln!(self.out, "    (void){};", v);
                }
            }
            _ => unreachable!(),
        }
    }
}

fn collect_all_locals(stmts: &[IrStmt], out: &mut BTreeSet<String>) {
    for st in stmts {
        match st {
            IrStmt::Let { name, value } => {
                if name != "_" {
                    out.insert(name.clone());
                }
                collect_expr_locals(value, out);
            }
            IrStmt::Assign { target, value } => {
                out.insert(target.clone());
                collect_expr_locals(value, out);
            }
            IrStmt::ListPush { target, value } => {
                out.insert(target.clone());
                collect_expr_locals(value, out);
            }
            IrStmt::Assert { condition, .. } => collect_expr_locals(condition, out),
            IrStmt::While { condition, body } => {
                collect_expr_locals(condition, out);
                collect_all_locals(body, out);
            }
            IrStmt::Expr(e) | IrStmt::Return(Some(e)) => collect_expr_locals(e, out),
            IrStmt::Sync(body) => collect_all_locals(body, out),
            _ => {}
        }
    }
}

fn collect_pattern_locals(pat: &IrPattern, out: &mut BTreeSet<String>) {
    match pat {
        IrPattern::Variable(v) => {
            out.insert(v.clone());
        }
        IrPattern::Variant { subpatterns, .. } => {
            for sp in subpatterns {
                collect_pattern_locals(sp, out);
            }
        }
        _ => {}
    }
}

fn collect_expr_locals(expr: &IrExpr, out: &mut BTreeSet<String>) {
    match expr {
        IrExpr::FieldAccess { base, .. } | IrExpr::Unary { operand: base, .. } => {
            collect_expr_locals(base, out);
        }
        IrExpr::Binary { left, right, .. }
        | IrExpr::Index {
            base: left,
            index: right,
        } => {
            collect_expr_locals(left, out);
            collect_expr_locals(right, out);
        }
        IrExpr::Call { callee, args } => {
            collect_expr_locals(callee, out);
            for a in args {
                collect_expr_locals(a, out);
            }
        }
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expr_locals(condition, out);
            collect_all_locals(then_branch, out);
            if let Some(eb) = else_branch {
                collect_all_locals(eb, out);
            }
        }
        IrExpr::StructInit { fields, .. } => {
            for (_, v) in fields {
                collect_expr_locals(v, out);
            }
        }
        IrExpr::ListLiteral(items) | IrExpr::EnumInit { args: items, .. } => {
            for it in items {
                collect_expr_locals(it, out);
            }
        }
        IrExpr::Block(stmts) => collect_all_locals(stmts, out),
        IrExpr::Match { target, arms } => {
            collect_expr_locals(target, out);
            for arm in arms {
                collect_pattern_locals(&arm.pattern, out);
                collect_all_locals(&arm.body, out);
            }
        }
        _ => {}
    }
}

struct GeneralEmitter<'a> {
    out: &'a mut String,
    trampolines: &'a mut String,
    tramp_seq: &'a mut usize,
    str_lits: &'a mut Vec<(String, String)>,
    str_lit_map: &'a mut HashMap<String, String>,
    sync_stack: Vec<String>,
    loop_sync_depths: Vec<usize>,
    user_fns: &'a HashSet<String>,
    stdlib_map: &'a HashMap<&'static str, &'static str>,
    all_locals: &'a BTreeSet<String>,
    return_slot: Option<String>,
    tmp_seq: usize,
    tmp_decls: &'a mut String,
    tmp_tracks: &'a mut String,
    tmp_names: HashSet<String>,
    emit_cancel: bool,
}

impl<'a> GeneralEmitter<'a> {
    fn intern_str_lit(&mut self, s: &str) -> String {
        if let Some(sym) = self.str_lit_map.get(s) {
            return format!("nk_str_immortal((NkStr*)&{})", sym);
        }
        let sym = format!("_nk_slit_{}", self.str_lits.len());
        self.str_lits.push((sym.clone(), s.to_string()));
        self.str_lit_map.insert(s.to_string(), sym.clone());
        format!("nk_str_immortal((NkStr*)&{})", sym)
    }

    fn cleanup_slot_name(name: &str) -> String {
        format!("_nk_cleanup_tmp_{}", name.trim_start_matches("_tmp_"))
    }

    fn fresh_tmp(&mut self) -> String {
        let name = format!("_tmp_{}", self.tmp_seq);
        self.tmp_seq += 1;
        let slot = Self::cleanup_slot_name(&name);
        let _ = writeln!(self.tmp_decls, "    NkVal {} = nk_unit();", name);
        let _ = writeln!(
            self.tmp_decls,
            "    NkCleanupSlot {} = {{ NULL, NULL }};",
            slot
        );
        let _ = writeln!(
            self.tmp_tracks,
            "    nk_cleanup_track(&{}, &{});",
            slot, name
        );
        self.tmp_names.insert(name.clone());
        name
    }

    fn fresh_cleanup_tmp(&mut self) -> String {
        self.fresh_tmp()
    }

    fn take_expr(&self, value: &str) -> String {
        if self.tmp_names.contains(value) {
            format!("nk_cleanup_take(&{})", Self::cleanup_slot_name(value))
        } else {
            value.to_string()
        }
    }

    fn release_expr(&self, value: &str) -> String {
        if self.tmp_names.contains(value) {
            format!("nk_cleanup_release(&{})", Self::cleanup_slot_name(value))
        } else {
            format!("nk_release({})", value)
        }
    }

    fn emit_join_scopes_from(&mut self, depth: usize) {
        for scope in self.sync_stack[depth..].iter().rev() {
            let _ = writeln!(self.out, "    nk_sync_join_all(&{});", scope);
        }
    }

    fn emit_join_active_scopes(&mut self) {
        self.emit_join_scopes_from(0);
    }

    fn emit_cleanup_locals(&mut self, except: Option<&str>) {
        for loc in self.all_locals {
            let slot = mangle_ident("lv", loc);
            if Some(slot.as_str()) != except {
                let _ = writeln!(self.out, "    nk_release({}); {} = nk_unit();", slot, slot);
            }
        }
    }

    fn emit_block(&mut self, stmts: &[IrStmt], dst: Option<&str>) -> Result<(), String> {
        if stmts.is_empty() {
            if let Some(d) = dst {
                let _ = writeln!(self.out, "    nk_assign(&{}, nk_unit());", d);
            }
            return Ok(());
        }
        let last = stmts.len() - 1;
        for (i, st) in stmts.iter().enumerate() {
            let target = if i == last { dst } else { None };
            self.emit_stmt(st, target)?;
        }
        Ok(())
    }

    fn emit_stmt(&mut self, st: &IrStmt, dst: Option<&str>) -> Result<(), String> {
        if self.emit_cancel {
            let _ = writeln!(self.out, "    nk_cancel_checkpoint();");
        }
        match st {
            IrStmt::Dup(_) => {
                if let Some(d) = dst {
                    let _ = writeln!(self.out, "    nk_assign(&{}, nk_unit());", d);
                }
            }
            IrStmt::Drop(var) => {
                let slot = mangle_ident("lv", var);
                let _ = writeln!(self.out, "    nk_release({}); {} = nk_unit();", slot, slot);
                if let Some(d) = dst {
                    let _ = writeln!(self.out, "    nk_assign(&{}, nk_unit());", d);
                }
            }
            IrStmt::Let { name, value } => {
                let val_c = self.emit_expr(value)?;
                if name == "_" {
                    let release = self.release_expr(&val_c);
                    let _ = writeln!(self.out, "    {};", release);
                } else {
                    let slot = mangle_ident("lv", name);
                    let owned = self.take_expr(&val_c);
                    let _ = writeln!(self.out, "    nk_assign(&{}, {});", slot, owned);
                }
                if let Some(d) = dst {
                    let _ = writeln!(self.out, "    nk_assign(&{}, nk_unit());", d);
                }
            }
            IrStmt::Assign { target, value } => {
                let val_c = self.emit_expr(value)?;
                let slot = mangle_ident("lv", target);
                let owned = self.take_expr(&val_c);
                let _ = writeln!(self.out, "    nk_assign(&{}, {});", slot, owned);
                if let Some(d) = dst {
                    let _ = writeln!(self.out, "    nk_assign(&{}, nk_unit());", d);
                }
            }
            IrStmt::ListPush { target, value } => {
                let val_c = self.emit_expr(value)?;
                let slot = mangle_ident("lv", target);
                let owned = self.take_expr(&val_c);
                let _ = writeln!(self.out, "    nk_list_push(&{}, {});", slot, owned);
                if let Some(d) = dst {
                    let _ = writeln!(self.out, "    nk_assign(&{}, nk_unit());", d);
                }
            }
            IrStmt::Assert { condition, message } => {
                let cond_c = self.emit_expr(condition)?;
                let owned_cond = self.take_expr(&cond_c);
                let _ = writeln!(
                    self.out,
                    "    nk_assert(({}).u.b, {});",
                    owned_cond,
                    escape_c_str(message)
                );
                if let Some(d) = dst {
                    let _ = writeln!(self.out, "    nk_assign(&{}, nk_unit());", d);
                }
            }
            IrStmt::While { condition, body } => {
                let _ = writeln!(self.out, "    while (1) {{");
                if self.emit_cancel {
                    let _ = writeln!(self.out, "        nk_cancel_checkpoint();");
                }
                self.loop_sync_depths.push(self.sync_stack.len());
                let cond_c = self.emit_expr(condition)?;
                let _ = writeln!(self.out, "        if (!({}).u.b) break;", cond_c);
                self.emit_block(body, None)?;
                self.loop_sync_depths.pop();
                let _ = writeln!(self.out, "    }}");
                if let Some(d) = dst {
                    let _ = writeln!(self.out, "    nk_assign(&{}, nk_unit());", d);
                }
            }
            IrStmt::Break => {
                if let Some(depth) = self.loop_sync_depths.last().copied() {
                    self.emit_join_scopes_from(depth);
                }
                let _ = writeln!(self.out, "    break;");
            }
            IrStmt::Continue => {
                if let Some(depth) = self.loop_sync_depths.last().copied() {
                    self.emit_join_scopes_from(depth);
                }
                let _ = writeln!(self.out, "    continue;");
            }
            IrStmt::Return(opt_e) => {
                let ret_tmp = self
                    .return_slot
                    .clone()
                    .ok_or_else(|| "AOT emitter missing function return slot".to_string())?;
                if let Some(e) = opt_e {
                    let v = self.emit_expr(e)?;
                    let owned = self.take_expr(&v);
                    let _ = writeln!(self.out, "    {} = {};", ret_tmp, owned);
                }
                self.emit_join_active_scopes();
                if self.emit_cancel {
                    let _ = writeln!(self.out, "    nk_cancel_checkpoint();");
                }
                self.emit_cleanup_locals(None);
                let _ = writeln!(
                    self.out,
                    "    nk_cleanup_frame_release_except(&_cleanup_frame, &{});",
                    ret_tmp
                );
                let _ = writeln!(self.out, "    nk_cleanup_frame_pop();");
                let _ = writeln!(self.out, "    nk_trace_pop();");
                let _ = writeln!(self.out, "    return {};", ret_tmp);
            }
            IrStmt::Expr(e) => {
                let v = self.emit_expr(e)?;
                if let Some(d) = dst {
                    let owned = self.take_expr(&v);
                    let _ = writeln!(self.out, "    nk_assign(&{}, {});", d, owned);
                } else {
                    let release = self.release_expr(&v);
                    let _ = writeln!(self.out, "    {};", release);
                }
            }
            IrStmt::Sync(body) => {
                let scope_var = format!("_sync_{}", self.tmp_seq);
                self.tmp_seq += 1;
                let _ = writeln!(
                    self.out,
                    "    NkSyncScope {} = {{ NULL, 0, 0, NULL }};",
                    scope_var
                );
                let _ = writeln!(self.out, "    nk_sync_scope_push(&{});", scope_var);
                self.sync_stack.push(scope_var.clone());
                self.emit_block(body, dst)?;
                self.sync_stack.pop();
                let _ = writeln!(self.out, "    nk_sync_join_all(&{});", scope_var);
            }
            IrStmt::Spawn(expr) => {
                let IrExpr::Call { callee, args } = expr else {
                    return Err(
                        "Backend AOT: 'spawn' requiere una llamada a 'task' o función".into(),
                    );
                };
                let IrExpr::Var(fname) = &**callee else {
                    return Err("Backend AOT: 'spawn' requiere una función directa".into());
                };
                let target_c = if self.user_fns.contains(fname) {
                    mangle_ident("nk_fn", fname)
                } else {
                    return Err(format!(
                        "Backend AOT: task/función '{}' no encontrada en spawn",
                        fname
                    ));
                };

                let mut evaled = Vec::with_capacity(args.len());
                for a in args {
                    let v = self.emit_expr(a)?;
                    let t = self.fresh_tmp();
                    let owned = self.take_expr(&v);
                    let _ = writeln!(self.out, "    {} = {};", t, owned);
                    evaled.push(t);
                }

                let tid = *self.tramp_seq;
                *self.tramp_seq += 1;
                let struct_ty = format!("_nk_sp_args_{}", tid);
                let tramp_fn = format!("_nk_sp_tramp_{}", tid);

                let _ = writeln!(self.trampolines, "typedef struct {{");
                let _ = writeln!(self.trampolines, "    NkCancelContext* parent_cancel;");
                if evaled.is_empty() {
                    let _ = writeln!(self.trampolines, "    int _dummy;");
                } else {
                    for i in 0..evaled.len() {
                        let _ = writeln!(self.trampolines, "    NkVal a{};", i);
                    }
                }
                let _ = writeln!(self.trampolines, "}} {};", struct_ty);
                let _ = writeln!(self.trampolines, "static void* {}(void* raw) {{", tramp_fn);
                let _ = writeln!(
                    self.trampolines,
                    "    {}* p = ({}*)raw;",
                    struct_ty, struct_ty
                );
                let call_args: Vec<String> =
                    (0..evaled.len()).map(|i| format!("p->a{}", i)).collect();
                let _ = writeln!(
                    self.trampolines,
                    "    NkCancelContext* task_cancel = (NkCancelContext*)nk_xmalloc(sizeof(NkCancelContext));"
                );
                let _ = writeln!(
                    self.trampolines,
                    "    nk_cancel_context_init(task_cancel, p->parent_cancel);"
                );
                let _ = writeln!(
                    self.trampolines,
                    "    NkCancelContext* previous_cancel = nk_current_cancel_context;"
                );
                let _ = writeln!(
                    self.trampolines,
                    "    nk_current_cancel_context = task_cancel;"
                );
                let _ = writeln!(self.trampolines, "    nk_task_was_cancelled = false;");
                let _ = writeln!(self.trampolines, "    nk_task_jmp_active = true;");
                let _ = writeln!(self.trampolines, "    nk_task_err = NULL;");
                let _ = writeln!(self.trampolines, "    int task_jump = setjmp(nk_task_jmp);");
                let _ = writeln!(self.trampolines, "    if (task_jump == 0) {{");
                let _ = writeln!(
                    self.trampolines,
                    "        NkVal r = {}({});",
                    target_c,
                    call_args.join(", ")
                );
                let _ = writeln!(self.trampolines, "        nk_release(r);");
                let _ = writeln!(self.trampolines, "    }}");
                let _ = writeln!(self.trampolines, "    nk_task_jmp_active = false;");
                let _ = writeln!(
                    self.trampolines,
                    "    nk_current_cancel_context = previous_cancel;"
                );
                let _ = writeln!(
                    self.trampolines,
                    "    nk_cancel_context_destroy(task_cancel);"
                );
                let _ = writeln!(
                    self.trampolines,
                    "    if (getenv(\"NOKYMA_AOT_STATS\") != NULL) fprintf(stderr, \"[AOT-TASK-CLEANUP] live_mats=%llu\\n\", (unsigned long long)__atomic_load_n(&nk_live_mats, __ATOMIC_RELAXED));"
                );
                let _ = writeln!(self.trampolines, "    NkTaskResult* task_result;");
                let _ = writeln!(
                    self.trampolines,
                    "    if (task_jump == 4 || nk_task_was_cancelled) task_result = nk_task_result_new(NK_TASK_CANCELLED, NULL);"
                );
                let _ = writeln!(
                    self.trampolines,
                    "    else if (nk_task_err != NULL) task_result = nk_task_result_new(NK_TASK_FAILED, nk_task_error_copy(nk_task_err));"
                );
                let _ = writeln!(
                    self.trampolines,
                    "    else task_result = nk_task_result_new(NK_TASK_COMPLETED, NULL);"
                );
                let _ = writeln!(
                    self.trampolines,
                    "    if (getenv(\"NOKYMA_AOT_STATS\") != NULL && task_result->status == NK_TASK_CANCELLED) fprintf(stderr, \"[AOT-TASK-OUTCOME] cancelled\\n\");"
                );
                let _ = writeln!(self.trampolines, "    free(p);");
                let _ = writeln!(self.trampolines, "    return (void*)task_result;\n}}\n");

                let sp_var = format!("_sp_{}", self.tmp_seq);
                let pt_var = format!("_pt_{}", self.tmp_seq);
                self.tmp_seq += 1;
                let _ = writeln!(
                    self.out,
                    "    {}* {} = ({}*)malloc(sizeof({}));",
                    struct_ty, sp_var, struct_ty, struct_ty
                );
                let _ = writeln!(
                    self.out,
                    "    if ({} == NULL) nk_trap_rt(\"Out of memory allocating task arguments\");",
                    sp_var
                );
                let _ = writeln!(
                    self.out,
                    "    {}->parent_cancel = nk_current_cancel_context;",
                    sp_var
                );
                for (i, t) in evaled.iter().enumerate() {
                    let owned = self.take_expr(t);
                    let _ = writeln!(self.out, "    {}->a{} = {};", sp_var, i, owned);
                }
                let _ = writeln!(self.out, "    pthread_t {};", pt_var);
                let _ = writeln!(
                    self.out,
                    "    if (pthread_create(&{}, NULL, {}, {}) != 0) {{",
                    pt_var, tramp_fn, sp_var
                );
                for i in 0..evaled.len() {
                    let _ = writeln!(self.out, "        nk_release({}->a{});", sp_var, i);
                }
                let _ = writeln!(self.out, "        free({});", sp_var);
                let _ = writeln!(self.out, "        nk_trap_rt(\"pthread_create failed\");");
                let _ = writeln!(self.out, "    }}");
                if let Some(scope_var) = self.sync_stack.last() {
                    let _ = writeln!(self.out, "    nk_sync_push(&{}, {});", scope_var, pt_var);
                } else {
                    let _ = writeln!(self.out, "    pthread_detach({});", pt_var);
                }
            }
        }
        Ok(())
    }

    fn emit_pattern_check(
        &mut self,
        scrutinee: &str,
        pat: &IrPattern,
        binds: &mut Vec<(String, String)>,
    ) -> String {
        match pat {
            IrPattern::Wildcard => "true".into(),
            IrPattern::Variable(v) => {
                binds.push((v.clone(), format!("nk_move(&{})", scrutinee)));
                "true".into()
            }
            IrPattern::Literal(lit) => {
                let lit_c = match lit {
                    Literal::Int(i) => format!("nk_int({}LL)", i),
                    Literal::Float(f) => format!("nk_float({:.17e})", f),
                    Literal::Bool(b) => format!("nk_bool({})", b),
                    Literal::String(s) => format!("nk_str_lit({})", escape_c_str(s)),
                };
                if matches!(lit, Literal::String(_)) {
                    let tmp = self.fresh_tmp();
                    let _ = writeln!(self.out, "    {} = {};", tmp, lit_c);
                    let cmp = self.fresh_tmp();
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_bool(nk_val_eq({}, {}));",
                        cmp, scrutinee, tmp
                    );
                    let release = self.release_expr(&tmp);
                    let _ = writeln!(self.out, "    {};", release);
                    format!("({}).u.b", cmp)
                } else {
                    format!("nk_val_eq({}, {})", scrutinee, lit_c)
                }
            }
            IrPattern::Variant {
                variant,
                subpatterns,
                ..
            } => {
                let mut conds = vec![format!(
                    "({s}.tag == NK_ENUM && {s}.u.en->argc == {n} && strcmp({s}.u.en->variant, {v}) == 0)",
                    s = scrutinee,
                    n = subpatterns.len(),
                    v = escape_c_str(variant)
                )];
                for (idx, sp) in subpatterns.iter().enumerate() {
                    let sub_scrut = format!("{}.u.en->args[{}]", scrutinee, idx);
                    let sub_c = self.emit_pattern_check(&sub_scrut, sp, binds);
                    if sub_c != "true" {
                        conds.push(sub_c);
                    }
                }
                conds.join(" && ")
            }
        }
    }

    fn emit_expr(&mut self, expr: &IrExpr) -> Result<String, String> {
        match expr {
            IrExpr::Literal(Literal::Int(i)) => Ok(format!("nk_int({}LL)", i)),
            IrExpr::Literal(Literal::Float(f)) => Ok(format!("nk_float({:.17e})", f)),
            IrExpr::Literal(Literal::Bool(b)) => Ok(format!("nk_bool({})", b)),
            IrExpr::Literal(Literal::String(s)) => Ok(self.intern_str_lit(s)),
            IrExpr::Var(v) => Ok(format!("nk_retain({})", mangle_ident("lv", v))),
            IrExpr::Move(v) => Ok(format!("nk_move(&{})", mangle_ident("lv", v))),
            IrExpr::Unary { op, operand } => {
                let sub = self.emit_expr(operand)?;
                let tmp = self.fresh_tmp();
                let owned = self.take_expr(&sub);
                let _ = writeln!(self.out, "    {} = {};", tmp, owned);
                match op {
                    UnaryOp::Neg => Ok(format!(
                        "(({t}.tag == NK_FLOAT) ? nk_float(-{t}.u.f) : nk_int(-{t}.u.i))",
                        t = tmp
                    )),
                    UnaryOp::Not => Ok(format!("nk_bool(!{}.u.b)", tmp)),
                }
            }
            IrExpr::Binary { op, left, right } => {
                if *op == BinaryOp::Add
                    && let IrExpr::Literal(Literal::String(pfx)) = left.as_ref()
                    && let IrExpr::Call { callee, args } = right.as_ref()
                    && matches!(callee.as_ref(), IrExpr::Var(n) if n == "to_string")
                    && args.len() == 1
                {
                    let arg_expr = self.emit_expr(&args[0])?;
                    let at = self.fresh_tmp();
                    let arg_owned = self.take_expr(&arg_expr);
                    let _ = writeln!(self.out, "    {} = {};", at, arg_owned);
                    return Ok(format!(
                        "nk_str_concat_lit_val({}, {}, nk_cleanup_take(&{}))",
                        escape_c_str(pfx),
                        pfx.len(),
                        Self::cleanup_slot_name(&at)
                    ));
                }
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    let res = self.fresh_tmp();
                    let l = self.emit_expr(left)?;
                    if *op == BinaryOp::And {
                        let _ = writeln!(self.out, "    if (({}).u.b) {{", l);
                        let r = self.emit_expr(right)?;
                        let _ = writeln!(self.out, "        {} = {};", res, r);
                        let _ = writeln!(self.out, "    }} else {{ {} = nk_bool(false); }}", res);
                    } else {
                        let _ = writeln!(
                            self.out,
                            "    if (({}).u.b) {{ {} = nk_bool(true); }} else {{",
                            l, res
                        );
                        let r = self.emit_expr(right)?;
                        let _ = writeln!(self.out, "        {} = {};", res, r);
                        let _ = writeln!(self.out, "    }}");
                    }
                    return Ok(res);
                }
                let l = self.emit_expr(left)?;
                let r = self.emit_expr(right)?;
                let lt = self.fresh_tmp();
                let rt = self.fresh_tmp();
                let left_owned = self.take_expr(&l);
                let right_owned = self.take_expr(&r);
                let _ = writeln!(
                    self.out,
                    "    {} = {}; {} = {};",
                    lt, left_owned, rt, right_owned
                );
                match op {
                    BinaryOp::Add => Ok(format!(
                        "nk_add(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Sub => Ok(format!(
                        "nk_sub(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Mul => Ok(format!(
                        "nk_mul(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Div => Ok(format!(
                        "nk_div(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Mod => Ok(format!(
                        "nk_mod(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Gt => Ok(format!(
                        "nk_cmp_gt(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Lt => Ok(format!(
                        "nk_cmp_lt(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Gte => Ok(format!(
                        "nk_cmp_ge(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Lte => Ok(format!(
                        "nk_cmp_le(nk_cleanup_take(&{}), nk_cleanup_take(&{}))",
                        Self::cleanup_slot_name(&lt),
                        Self::cleanup_slot_name(&rt)
                    )),
                    BinaryOp::Eq | BinaryOp::Neq => {
                        let eq = self.fresh_tmp();
                        let inv = if *op == BinaryOp::Neq { "!" } else { "" };
                        let _ = writeln!(
                            self.out,
                            "    {} = nk_bool({}nk_val_eq({}, {}));",
                            eq, inv, lt, rt
                        );
                        let _ = writeln!(
                            self.out,
                            "    nk_cleanup_release(&{}); nk_cleanup_release(&{});",
                            Self::cleanup_slot_name(&lt),
                            Self::cleanup_slot_name(&rt)
                        );
                        Ok(eq)
                    }
                    _ => unreachable!(),
                }
            }
            IrExpr::FieldAccess { base, field } => {
                let b = self.emit_expr(base)?;
                Ok(format!(
                    "nk_field_get({}, {})",
                    self.take_expr(&b),
                    escape_c_str(field)
                ))
            }
            IrExpr::Index { base, index } => {
                let b = self.emit_expr(base)?;
                let idx = self.emit_expr(index)?;
                Ok(format!(
                    "nk_list_index({}, {})",
                    self.take_expr(&b),
                    self.take_expr(&idx)
                ))
            }
            IrExpr::ListLiteral(items) => {
                let res = self.fresh_tmp();
                if items.is_empty() {
                    let _ = writeln!(self.out, "    {} = nk_list_new(0, NULL);", res);
                } else {
                    let mut evaled = Vec::with_capacity(items.len());
                    for it in items {
                        let v = self.emit_expr(it)?;
                        let t = self.fresh_tmp();
                        let owned = self.take_expr(&v);
                        let _ = writeln!(self.out, "    {} = {};", t, owned);
                        evaled.push(t);
                    }
                    let arr_name = format!("_arr_{}", self.tmp_seq);
                    self.tmp_seq += 1;
                    let _ = writeln!(
                        self.out,
                        "    NkVal {}[{}] = {{ {} }};",
                        arr_name,
                        evaled.len(),
                        evaled
                            .iter()
                            .map(|t| format!("nk_cleanup_take(&{})", Self::cleanup_slot_name(t)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_list_new({}, {});",
                        res,
                        evaled.len(),
                        arr_name
                    );
                }
                Ok(res)
            }
            IrExpr::StructInit { name, fields } => {
                let res = self.fresh_tmp();
                if fields.is_empty() {
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_struct_new({}, 0, NULL);",
                        res,
                        escape_c_str(name)
                    );
                } else {
                    let mut inits = Vec::with_capacity(fields.len());
                    for (fname, fexpr) in fields {
                        let v = self.emit_expr(fexpr)?;
                        let t = self.fresh_tmp();
                        let owned = self.take_expr(&v);
                        let _ = writeln!(self.out, "    {} = {};", t, owned);
                        inits.push(format!(
                            "{{ {}, nk_cleanup_take(&{}) }}",
                            escape_c_str(fname),
                            Self::cleanup_slot_name(&t)
                        ));
                    }
                    let arr = format!("_flds_{}", self.tmp_seq);
                    self.tmp_seq += 1;
                    let _ = writeln!(
                        self.out,
                        "    NkField {}[{}] = {{ {} }};",
                        arr,
                        inits.len(),
                        inits.join(", ")
                    );
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_struct_new({}, {}, {});",
                        res,
                        escape_c_str(name),
                        inits.len(),
                        arr
                    );
                }
                Ok(res)
            }
            IrExpr::EnumInit {
                enum_name,
                variant,
                args,
            } => {
                let res = self.fresh_tmp();
                if args.is_empty() {
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_enum_new({}, {}, 0, NULL);",
                        res,
                        escape_c_str(enum_name),
                        escape_c_str(variant)
                    );
                } else {
                    let mut evaled = Vec::with_capacity(args.len());
                    for a in args {
                        let v = self.emit_expr(a)?;
                        let t = self.fresh_tmp();
                        let owned = self.take_expr(&v);
                        let _ = writeln!(self.out, "    {} = {};", t, owned);
                        evaled.push(t);
                    }
                    let arr = format!("_eargs_{}", self.tmp_seq);
                    self.tmp_seq += 1;
                    let _ = writeln!(
                        self.out,
                        "    NkVal {}[{}] = {{ {} }};",
                        arr,
                        evaled.len(),
                        evaled
                            .iter()
                            .map(|t| format!("nk_cleanup_take(&{})", Self::cleanup_slot_name(t)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_enum_new({}, {}, {}, {});",
                        res,
                        escape_c_str(enum_name),
                        escape_c_str(variant),
                        evaled.len(),
                        arr
                    );
                }
                Ok(res)
            }
            IrExpr::Call { callee, args } => {
                let mut evaled = Vec::with_capacity(args.len());
                for a in args {
                    let v = self.emit_expr(a)?;
                    let t = self.fresh_tmp();
                    let owned = self.take_expr(&v);
                    let _ = writeln!(self.out, "    {} = {};", t, owned);
                    evaled.push(t);
                }
                let direct_target = match &**callee {
                    IrExpr::Var(fname) if self.user_fns.contains(fname) => {
                        Some(mangle_ident("nk_fn", fname))
                    }
                    IrExpr::Var(fname) => self
                        .stdlib_map
                        .get(fname.as_str())
                        .map(|std_c| (*std_c).to_string()),
                    _ => None,
                };
                if let Some(target_c) = direct_target {
                    let res = self.fresh_tmp();
                    let _ = writeln!(
                        self.out,
                        "    {} = {}({});",
                        res,
                        target_c,
                        evaled
                            .iter()
                            .map(|t| format!("nk_cleanup_take(&{})", Self::cleanup_slot_name(t)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    return Ok(res);
                }
                // Indirect call on a first-class closure expression/variable/parameter
                let callee_v = self.emit_expr(callee)?;
                let callee_t = self.fresh_tmp();
                let owned_callee = self.take_expr(&callee_v);
                let _ = writeln!(self.out, "    {} = {};", callee_t, owned_callee);
                let res = self.fresh_tmp();
                if evaled.is_empty() {
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_closure_call(nk_cleanup_take(&{}), 0, NULL);",
                        res,
                        Self::cleanup_slot_name(&callee_t)
                    );
                } else {
                    let arr = format!("nk_clargs_{}", self.tmp_seq);
                    self.tmp_seq += 1;
                    let init_list = evaled
                        .iter()
                        .map(|t| format!("nk_cleanup_take(&{})", Self::cleanup_slot_name(t)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let _ = writeln!(self.out, "    NkVal {}[] = {{ {} }};", arr, init_list);
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_closure_call(nk_cleanup_take(&{}), {}, {});",
                        res,
                        Self::cleanup_slot_name(&callee_t),
                        evaled.len(),
                        arr
                    );
                }
                Ok(res)
            }
            IrExpr::Block(stmts) => {
                let res = self.fresh_tmp();
                self.emit_block(stmts, Some(&res))?;
                Ok(res)
            }
            IrExpr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let res = self.fresh_tmp();
                let c = self.emit_expr(condition)?;
                let _ = writeln!(self.out, "    if (({}).u.b) {{", c);
                self.emit_block(then_branch, Some(&res))?;
                if let Some(eb) = else_branch {
                    let _ = writeln!(self.out, "    }} else {{");
                    self.emit_block(eb, Some(&res))?;
                }
                let _ = writeln!(self.out, "    }}");
                Ok(res)
            }
            IrExpr::Match { target, arms } => {
                let scrut = self.fresh_tmp();
                let tv = self.emit_expr(target)?;
                let owned = self.take_expr(&tv);
                let _ = writeln!(self.out, "    {} = {};", scrut, owned);
                let res = self.fresh_tmp();

                for (idx, arm) in arms.iter().enumerate() {
                    let mut binds = Vec::new();
                    let cond = self.emit_pattern_check(&scrut, &arm.pattern, &mut binds);
                    if idx == 0 {
                        let _ = writeln!(self.out, "    if ({}) {{", cond);
                    } else {
                        let _ = writeln!(self.out, "    }} else if ({}) {{", cond);
                    }
                    for (bname, bexpr) in binds {
                        let slot = mangle_ident("lv", &bname);
                        let _ = writeln!(self.out, "        nk_assign(&{}, {});", slot, bexpr);
                    }
                    self.emit_block(&arm.body, Some(&res))?;
                }
                if !arms.is_empty() {
                    let _ = writeln!(
                        self.out,
                        "    }} else {{ nk_trap_rt(\"Match no exhaustivo\"); }}"
                    );
                }
                let release = self.release_expr(&scrut);
                let _ = writeln!(self.out, "    {};", release);
                Ok(res)
            }
            IrExpr::Closure { fn_name, captures } => {
                let tramp = mangle_ident("nk_cltramp", fn_name);
                let res = self.fresh_tmp();
                if captures.is_empty() {
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_closure_new({}, 0, NULL);",
                        res, tramp
                    );
                } else {
                    let arr = format!("nk_caps_{}", self.tmp_seq);
                    self.tmp_seq += 1;
                    let init_list = captures
                        .iter()
                        .map(|c| format!("nk_retain({})", mangle_ident("lv", c)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let _ = writeln!(self.out, "    NkVal {}[] = {{ {} }};", arr, init_list);
                    let _ = writeln!(
                        self.out,
                        "    {} = nk_closure_new({}, {}, {});",
                        res,
                        tramp,
                        captures.len(),
                        arr
                    );
                }
                Ok(res)
            }
        }
    }
}

fn module_uses_cabi(module: &IrModule) -> bool {
    let dbg = format!("{:?}", module.functions);
    [
        "\"money_from_minor\"",
        "\"money_format\"",
        "\"i18n_format_iso8601\"",
        "\"clock_fixed\"",
        "\"clock_now_ms\"",
        "\"http_aot_bind\"",
        "\"http_aot_addr\"",
        "\"http_aot_serve_once\"",
        "\"http_aot_close\"",
        "\"json_valid\"",
        "\"sha256\"",
        "\"hmac_sha256\"",
        "\"base64_encode\"",
        "\"fs_sandbox\"",
        "\"fs_write_text\"",
        "\"fs_read_text\"",
        "\"fs_exists\"",
        "\"net_sandbox\"",
        "\"net_narrow\"",
        "\"http_listen\"",
        "\"http_listener_addr\"",
        "\"http_accept_once\"",
        "\"http_accept_req\"",
        "\"http_respond\"",
        "\"http_json\"",
        "\"pg_connect\"",
        "\"pg_exec\"",
        "\"pg_query_json\"",
    ]
    .iter()
    .any(|needle| dbg.contains(needle))
}

fn module_is_single_threaded(module: &IrModule) -> bool {
    let dbg = format!("{:?}", module.functions);
    !dbg.contains("Spawn")
        && !dbg.contains("Sync(")
        && !dbg.contains("\"channel\"")
        && !dbg.contains("\"channel_bounded\"")
}

pub fn emit_c11_program(module: &IrModule) -> Result<String, String> {
    if !module.functions.iter().any(|f| f.name == "main") {
        return Err("Error AOT: no se encontró la función de entrada 'main'".into());
    }
    super::compat::check_backend_compatibility(super::compat::BackendTarget::CAot, module)
        .map_err(|e| e.message)?;

    let scalar_fns = discover_scalar_functions(module);
    let user_fns: HashSet<String> = module.functions.iter().map(|f| f.name.clone()).collect();
    let stdlib_map: HashMap<&'static str, &'static str> = AOT_STDLIB_MAP.iter().copied().collect();

    let needs_cabi = module_uses_cabi(module);
    let single_threaded = module_is_single_threaded(module);
    let mut code = String::with_capacity(32768);
    if single_threaded {
        code.push_str("#define NK_SINGLE_THREADED 1\n");
    }
    code.push_str(C11_PERCEUS_RUNTIME);
    if needs_cabi {
        code.push_str(C11_RT_CABI_BRIDGE);
    }
    code.push('\n');

    // 1. Prototipos de funciones escalares directas y envoltorios NkVal (incluyendo tasks pthreads)
    for f in &module.functions {
        if let Some((p_tys, ret_ty, _)) = scalar_fns.get(&f.name) {
            let params_c: Vec<String> = f
                .params
                .iter()
                .zip(p_tys)
                .map(|(p, t)| format!("{} {}", t.c_type(), mangle_ident("sv", &p.name)))
                .collect();
            let sig_params = if params_c.is_empty() {
                "void".into()
            } else {
                params_c.join(", ")
            };
            let _ = writeln!(
                code,
                "static inline {} {}({});",
                ret_ty.c_type(),
                mangle_ident("nk_raw", &f.name),
                sig_params
            );
        }
        let gen_params: Vec<String> = f
            .params
            .iter()
            .map(|p| format!("NkVal {}", mangle_ident("arg", &p.name)))
            .collect();
        let gen_sig = if gen_params.is_empty() {
            "void".into()
        } else {
            gen_params.join(", ")
        };
        let inline_kw = if f.name != "main" && f.body.len() <= 24 {
            "static inline"
        } else {
            "static"
        };
        let _ = writeln!(
            code,
            "{} NkVal {}({});",
            inline_kw,
            mangle_ident("nk_fn", &f.name),
            gen_sig
        );
    }
    code.push('\n');

    // 1b. Trampolines de closures de primera clase (`nk_cltramp_*`) para llamadas indirectas (#190)
    for f in &module.functions {
        if f.name == "main" {
            continue;
        }
        let tramp = mangle_ident("nk_cltramp", &f.name);
        let target = mangle_ident("nk_fn", &f.name);
        let n_params = f.params.len();
        let _ = writeln!(
            code,
            "static NkVal {}(const NkVal* caps, size_t n_caps, const NkVal* args, size_t n_args) {{",
            tramp
        );
        let _ = writeln!(
            code,
            "    (void)caps; (void)n_caps; (void)args; (void)n_args;"
        );
        if n_params == 0 {
            let _ = writeln!(code, "    return {}();", target);
        } else {
            let call_args: Vec<String> = (0..n_params)
                .map(|idx| {
                    format!(
                        "nk_retain((size_t){} < n_caps ? caps[{}] : args[(size_t){} - n_caps])",
                        idx, idx, idx
                    )
                })
                .collect();
            let _ = writeln!(code, "    return {}({});", target, call_args.join(", "));
        }
        let _ = writeln!(code, "}}");
    }
    code.push('\n');

    // 2. Definición de funciones escalares desempacadas + envoltorios NkVal + trampolines pthreads
    let cancel_reachable = compute_cancel_reachable_fns(module, &user_fns);
    let mut fn_bodies = String::new();
    let mut trampolines = String::new();
    let mut tramp_seq = 0usize;
    let mut str_lits: Vec<(String, String)> = Vec::new();
    let mut str_lit_map: HashMap<String, String> = HashMap::new();
    for f in &module.functions {
        let emit_cancel = cancel_reachable.contains(&f.name);
        if let Some((p_tys, ret_ty, vars)) = scalar_fns.get(&f.name) {
            emit_scalar_fn(&mut fn_bodies, f, p_tys, *ret_ty, vars, emit_cancel);
            emit_scalar_wrapper(&mut fn_bodies, f, p_tys, *ret_ty);
        } else {
            emit_general_fn(
                &mut fn_bodies,
                &mut trampolines,
                &mut tramp_seq,
                &mut str_lits,
                &mut str_lit_map,
                f,
                &user_fns,
                &stdlib_map,
                emit_cancel,
            )?;
        }
    }
    for (sym, raw) in &str_lits {
        let len = raw.len();
        let _ = writeln!(
            code,
            "static struct {{ uint32_t rc; size_t len; char data[{}]; }} {} = {{ NK_IMMORTAL_RC, {}, {} }};",
            len + 1,
            sym,
            len,
            escape_c_str(raw)
        );
    }
    if !str_lits.is_empty() {
        code.push('\n');
    }
    code.push_str(&trampolines);
    code.push_str(&fn_bodies);

    // 3. Punto de entrada nativo C11 `int main(void)` (con inyección fail-closed de capacidades raíz)
    let main_params: Vec<String> = module
        .functions
        .iter()
        .find(|f| f.name == "main")
        .map(|f| {
            f.params
                .iter()
                .map(|p| match &p.ty {
                    IrType::Named(n) => n.clone(),
                    _ => String::new(),
                })
                .collect()
        })
        .unwrap_or_default();

    code.push_str(
        r#"int main(void) {
    nk_track_live_mats = getenv("NOKYMA_AOT_STATS") != NULL;
    NkCancelContext* root_cancel = (NkCancelContext*)nk_xmalloc(sizeof(NkCancelContext));
    nk_cancel_context_init(root_cancel, NULL);
    nk_current_cancel_context = root_cancel;
"#,
    );

    let mut main_call_args: Vec<String> = Vec::new();
    for (idx, pty) in main_params.iter().enumerate() {
        let var_name = format!("_host_cap_{}", idx);
        match pty.as_str() {
            "FsCap" => {
                code.push_str(&format!(
                    "    const char* _env_fs_{idx} = getenv(\"NOKYMA_ALLOW_FS\");\n    if (!_env_fs_{idx} || !_env_fs_{idx}[0]) nk_trap_rt(\"Host policy denied FsCap: set NOKYMA_ALLOW_FS\");\n    NkVal {var_name} = nk_int(nk_cabi_fs_sandbox(_env_fs_{idx}));\n    if ({var_name}.u.i < 0) nk_trap_rt(\"Invalid NOKYMA_ALLOW_FS\");\n"
                ));
                main_call_args.push(var_name);
            }
            "NetCap" => {
                code.push_str(&format!(
                    "    const char* _env_net_{idx} = getenv(\"NOKYMA_ALLOW_NET\");\n    if (!_env_net_{idx} || !_env_net_{idx}[0]) nk_trap_rt(\"Host policy denied NetCap: set NOKYMA_ALLOW_NET\");\n    NkVal {var_name} = nk_int(nk_cabi_net_sandbox(_env_net_{idx}));\n    if ({var_name}.u.i < 0) nk_trap_rt(\"Invalid NOKYMA_ALLOW_NET\");\n"
                ));
                main_call_args.push(var_name);
            }
            _ => {
                code.push_str(&format!(
                    "    nk_trap_rt(\"Unsupported host capability parameter in AOT main\");\n    NkVal {var_name} = nk_unit();\n"
                ));
                main_call_args.push(var_name);
            }
        }
    }

    code.push_str(&format!(
        "    NkVal res = nk_fn_main({});\n",
        main_call_args.join(", ")
    ));
    code.push_str(
        r#"    nk_current_cancel_context = NULL;
    nk_cancel_context_destroy(root_cancel);
    if (getenv("NOKYMA_AOT_STATS") != NULL) {
        fprintf(stderr, "[AOT-PERCEUS] in_place_reuses=%llu\n", (unsigned long long)nk_in_place_reuses);
    }
    nk_print_val(res, true);
    nk_release(res);
    return 0;
}
"#,
    );

    Ok(code)
}

/// Static reachability analysis from `spawn`/`sync`/`cancel_token` sites so pure
/// single-threaded functions emit zero cancellation checkpoints.
fn compute_cancel_reachable_fns(module: &IrModule, user_fns: &HashSet<String>) -> HashSet<String> {
    let mut roots: HashSet<String> = HashSet::new();
    let mut call_graph: HashMap<String, Vec<String>> = HashMap::new();

    for f in &module.functions {
        let dbg = format!("{:?}", f.body);
        if dbg.contains("Spawn(")
            || dbg.contains("Sync(")
            || dbg.contains("cancel_token")
            || dbg.contains("with_timeout")
            || dbg.contains("task_")
        {
            roots.insert(f.name.clone());
        }
        let mut callees = Vec::new();
        for uname in user_fns {
            if dbg.contains(&format!("\"{}\"", uname)) {
                callees.push(uname.clone());
            }
        }
        call_graph.insert(f.name.clone(), callees);
    }

    let mut reachable = HashSet::new();
    let mut stack: Vec<String> = roots.into_iter().collect();
    while let Some(cur) = stack.pop() {
        if reachable.insert(cur.clone())
            && let Some(nexts) = call_graph.get(&cur)
        {
            for n in nexts {
                if !reachable.contains(n) {
                    stack.push(n.clone());
                }
            }
        }
    }
    reachable
}

fn emit_scalar_fn(
    code: &mut String,
    f: &IrFunction,
    p_tys: &[RawScalar],
    ret_ty: RawScalar,
    vars: &BTreeMap<String, RawScalar>,
    emit_cancel: bool,
) {
    let params_c: Vec<String> = f
        .params
        .iter()
        .zip(p_tys)
        .map(|(p, t)| format!("{} {}", t.c_type(), mangle_ident("sv", &p.name)))
        .collect();
    let sig = if params_c.is_empty() {
        "void".into()
    } else {
        params_c.join(", ")
    };
    let _ = writeln!(
        code,
        "static inline {} {}({}) {{",
        ret_ty.c_type(),
        mangle_ident("nk_raw", &f.name),
        sig
    );
    let param_names: HashSet<&str> = f.params.iter().map(|p| p.name.as_str()).collect();
    for (vname, vty) in vars {
        if !param_names.contains(vname.as_str()) {
            let _ = writeln!(
                code,
                "    {} {} = {};",
                vty.c_type(),
                mangle_ident("sv", vname),
                vty.zero_lit()
            );
        }
    }
    if emit_cancel {
        let _ = writeln!(code, "    nk_cancel_checkpoint();");
    }
    let mut emitter = ScalarEmitter {
        out: code,
        tmp_seq: 0,
        non_neg_vars: HashSet::new(),
        bounded_inc_vars: HashSet::new(),
        emit_cancel,
    };
    let last_idx = f.body.len().saturating_sub(1);
    for (i, st) in f.body.iter().enumerate() {
        emitter.emit_stmt(st, vars, i == last_idx);
    }
    let _ = writeln!(code, "    return {};\n}}\n", ret_ty.zero_lit());
}

fn emit_scalar_wrapper(code: &mut String, f: &IrFunction, p_tys: &[RawScalar], ret_ty: RawScalar) {
    let gen_params: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("NkVal {}", mangle_ident("arg", &p.name)))
        .collect();
    let gen_sig = if gen_params.is_empty() {
        "void".into()
    } else {
        gen_params.join(", ")
    };
    let unwrapped: Vec<String> = f
        .params
        .iter()
        .zip(p_tys)
        .map(|(p, t)| format!("{}{}", mangle_ident("arg", &p.name), t.unwrap_field()))
        .collect();
    let _ = writeln!(
        code,
        "static NkVal {}({}) {{\n    return {}({}({}));\n}}\n",
        mangle_ident("nk_fn", &f.name),
        gen_sig,
        ret_ty.wrap_fn(),
        mangle_ident("nk_raw", &f.name),
        unwrapped.join(", ")
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_general_fn(
    code: &mut String,
    trampolines: &mut String,
    tramp_seq: &mut usize,
    str_lits: &mut Vec<(String, String)>,
    str_lit_map: &mut HashMap<String, String>,
    f: &IrFunction,
    user_fns: &HashSet<String>,
    stdlib_map: &HashMap<&'static str, &'static str>,
    emit_cancel: bool,
) -> Result<(), String> {
    let gen_params: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("NkVal {}", mangle_ident("arg", &p.name)))
        .collect();
    let gen_sig = if gen_params.is_empty() {
        "void".into()
    } else {
        gen_params.join(", ")
    };
    let inline_kw = if f.name != "main" && f.body.len() <= 24 {
        "static inline"
    } else {
        "static"
    };
    let _ = writeln!(
        code,
        "{} NkVal {}({}) {{",
        inline_kw,
        mangle_ident("nk_fn", &f.name),
        gen_sig
    );
    let _ = writeln!(code, "    nk_trace_push({});", escape_c_str(&f.name));
    let _ = writeln!(code, "    NkSyncScope _root_sync = {{ NULL, 0, 0, NULL }};");
    let _ = writeln!(code, "    nk_sync_scope_push(&_root_sync);");

    let mut all_locals = BTreeSet::new();
    for p in &f.params {
        all_locals.insert(p.name.clone());
    }
    collect_all_locals(&f.body, &mut all_locals);

    for loc in &all_locals {
        let _ = writeln!(code, "    NkVal {} = nk_unit();", mangle_ident("lv", loc));
    }
    for p in &f.params {
        let _ = writeln!(
            code,
            "    {} = {};",
            mangle_ident("lv", &p.name),
            mangle_ident("arg", &p.name)
        );
    }
    let _ = writeln!(
        code,
        "    NkCleanupFrame _cleanup_frame = {{ NULL, NULL }};"
    );
    let _ = writeln!(code, "    nk_cleanup_frame_push(&_cleanup_frame);");
    for loc in &all_locals {
        let slot = mangle_ident("_nk_cleanup_slot", loc);
        let _ = writeln!(code, "    NkCleanupSlot {} = {{ NULL, NULL }};", slot);
        let _ = writeln!(
            code,
            "    nk_cleanup_track(&{}, &{});",
            slot,
            mangle_ident("lv", loc)
        );
    }

    // Generated temporaries must outlive nested C blocks: abort cleanup runs
    // before longjmp while their owning function frame is still active.
    let tmp_insert_pos = code.len();
    let mut tmp_decls = String::new();
    let mut tmp_tracks = String::new();
    let mut emitter = GeneralEmitter {
        out: code,
        trampolines,
        tramp_seq,
        str_lits,
        str_lit_map,
        sync_stack: vec!["_root_sync".into()],
        loop_sync_depths: Vec::new(),
        user_fns,
        stdlib_map,
        all_locals: &all_locals,
        return_slot: None,
        tmp_seq: 0,
        tmp_decls: &mut tmp_decls,
        tmp_tracks: &mut tmp_tracks,
        tmp_names: HashSet::new(),
        emit_cancel,
    };
    let ret_slot = emitter.fresh_cleanup_tmp();
    emitter.return_slot = Some(ret_slot.clone());
    if emit_cancel {
        let _ = writeln!(emitter.out, "    nk_cancel_checkpoint();");
    }
    emitter.emit_block(&f.body, Some(&ret_slot))?;
    emitter.emit_join_active_scopes();
    if emit_cancel {
        let _ = writeln!(emitter.out, "    nk_cancel_checkpoint();");
    }
    emitter.emit_cleanup_locals(None);
    let _ = writeln!(
        emitter.out,
        "    nk_cleanup_frame_release_except(&_cleanup_frame, &{});",
        ret_slot
    );
    drop(emitter);
    tmp_decls.push_str(&tmp_tracks);
    code.insert_str(tmp_insert_pos, &tmp_decls);
    let _ = writeln!(code, "    nk_cleanup_frame_pop();");
    let _ = writeln!(code, "    nk_trace_pop();");
    let _ = writeln!(code, "    return {};\n}}\n", ret_slot);
    Ok(())
}
