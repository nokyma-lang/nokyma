//! Enterprise Escape-Hatch: Readable, Idiomatic Rust Transpilation Backend (`--emit-rust`, Phase 16.5).
//!
//! Translates a type-checked Nokyma [`Program`] into a standalone, zero-dependency Cargo project
//! (`Cargo.toml` + `src/nokyma_rt.rs` + `src/main.rs`) that compiles with `cargo build` and passes
//! `cargo clippy -- -D warnings`.

use crate::frontend::ast::{
    BinaryOp, Block, ContractClause, Expr, FieldDecl, FnDecl, ImplDecl, InterfaceDecl, Literal,
    Param, Pattern, Program, Statement, StructDecl, TaskDecl, TestDecl, TopLevelDecl, TypeDecl,
    TypeExpr, UnaryOp,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct RustEmitReport {
    pub project_dir: PathBuf,
    pub main_rs_path: PathBuf,
    pub rust_bytes: usize,
}

const NOKYMA_RT_RS: &str = r#"//! Minimal zero-dependency runtime helpers for transpiled Nokyma -> Rust projects.
#![allow(dead_code, unused_variables)]

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};

/// Nokyma's stable, closed category for recoverable driver failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    Timeout,
    Unavailable,
    AuthFailed,
    PermissionDenied,
    NotFound,
    InvalidInput,
    Conflict,
    ResourceExhausted,
    Malformed,
    AmbiguousWrite,
    Internal,
}

/// Recoverable driver failure exposed by the predeclared Nokyma ADT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverError {
    Failure(ErrorKind, String),
}

pub trait NkAdd<Rhs = Self> {
    type Output;
    fn nk_add(self, rhs: Rhs) -> Self::Output;
}

impl NkAdd for i64 {
    type Output = i64;
    fn nk_add(self, rhs: i64) -> i64 {
        self.checked_add(rhs).expect("Nokyma i64 overflow in +")
    }
}

impl NkAdd for f64 {
    type Output = f64;
    fn nk_add(self, rhs: f64) -> f64 {
        self + rhs
    }
}

impl NkAdd for String {
    type Output = String;
    fn nk_add(mut self, rhs: String) -> String {
        self.push_str(&rhs);
        self
    }
}

impl NkAdd<&str> for String {
    type Output = String;
    fn nk_add(mut self, rhs: &str) -> String {
        self.push_str(rhs);
        self
    }
}

pub fn nk_add<L: NkAdd<R>, R>(l: L, r: R) -> L::Output {
    l.nk_add(r)
}

pub fn nk_print<T: std::fmt::Display>(v: T) {
    println!("{v}");
}

pub fn nk_assert(cond: bool, msg: String) {
    assert!(cond, "{msg}");
}

pub fn nk_to_string<T: std::fmt::Display>(v: T) -> String {
    v.to_string()
}

pub fn nk_to_int(v: f64) -> i64 {
    v as i64
}

pub fn nk_to_float(v: i64) -> f64 {
    v as f64
}

pub fn nk_str_trim(s: String) -> String {
    s.trim().to_string()
}

pub fn nk_str_split(s: String, sep: String) -> Vec<String> {
    s.split(&sep).map(str::to_string).collect()
}

pub fn nk_str_starts_with(s: String, prefix: String) -> bool {
    s.starts_with(&prefix)
}

pub fn nk_str_contains(s: String, needle: String) -> bool {
    s.contains(&needle)
}

pub fn nk_str_slice(s: String, start: i64, end: i64) -> String {
    let chars: Vec<char> = s.chars().collect();
    let s_idx = start.max(0) as usize;
    let e_idx = (end.max(0) as usize).min(chars.len());
    if s_idx >= e_idx {
        return String::new();
    }
    chars[s_idx..e_idx].iter().collect()
}

pub fn nk_str_is_email(s: String) -> bool {
    let t = s.trim();
    if let Some((local, dom)) = t.split_once('@') {
        !local.is_empty() && dom.contains('.') && !dom.starts_with('.') && !dom.ends_with('.')
    } else {
        false
    }
}

pub fn nk_str_is_uuid(s: String) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, &ch) in b.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if ch != b'-' {
                return false;
            }
        } else if !ch.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

// ==================== Collections (Map[String, V]) ====================

pub fn nk_map_new<V>() -> BTreeMap<String, V> {
    BTreeMap::new()
}

pub fn nk_map_set<V>(mut m: BTreeMap<String, V>, k: String, v: V) -> BTreeMap<String, V> {
    m.insert(k, v);
    m
}

pub fn nk_map_get<V: Clone>(m: BTreeMap<String, V>, k: String, default_val: V) -> V {
    m.get(&k).cloned().unwrap_or(default_val)
}

pub fn nk_map_get_or<V: Clone>(m: BTreeMap<String, V>, k: String, default_val: V) -> V {
    m.get(&k).cloned().unwrap_or(default_val)
}

pub fn nk_map_has<V>(m: BTreeMap<String, V>, k: String) -> bool {
    m.contains_key(&k)
}

pub fn nk_map_remove<V>(mut m: BTreeMap<String, V>, k: String) -> BTreeMap<String, V> {
    m.remove(&k);
    m
}

pub fn nk_map_keys<V>(m: BTreeMap<String, V>) -> Vec<String> {
    m.into_keys().collect()
}

pub fn nk_map_len<V>(m: BTreeMap<String, V>) -> i64 {
    m.len() as i64
}

// ==================== Exact ISO 4217 Money ====================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NkMoney {
    pub minor: i64,
    pub currency: String,
}

pub fn nk_money_from_minor(minor: i64, currency: String) -> NkMoney {
    NkMoney { minor, currency }
}

pub fn nk_money_minor(m: NkMoney) -> i64 {
    m.minor
}

pub fn nk_money_currency(m: NkMoney) -> String {
    m.currency
}

pub fn nk_money_add(a: NkMoney, b: NkMoney) -> NkMoney {
    assert_eq!(a.currency, b.currency, "currency mismatch in money_add");
    NkMoney {
        minor: a.minor.checked_add(b.minor).expect("money overflow"),
        currency: a.currency,
    }
}

pub fn nk_money_sub(a: NkMoney, b: NkMoney) -> NkMoney {
    assert_eq!(a.currency, b.currency, "currency mismatch in money_sub");
    NkMoney {
        minor: a.minor.checked_sub(b.minor).expect("money underflow"),
        currency: a.currency,
    }
}

pub fn nk_money_format(locale: String, m: NkMoney, _style: String) -> String {
    let sym = match m.currency.as_str() {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "JPY" => "¥",
        other => other,
    };
    if m.currency == "JPY" {
        return format!("{sym}{}", m.minor);
    }
    let whole = m.minor / 100;
    let frac = (m.minor % 100).abs();
    if locale.starts_with("es") {
        format!("{whole},{frac:02} {sym}")
    } else {
        format!("{sym}{whole}.{frac:02}")
    }
}

// ==================== Cumulative Validation (std/validation) ====================

pub fn nk_val_new() -> Vec<String> {
    Vec::new()
}

pub fn nk_val_check(mut acc: Vec<String>, field: String, ok: bool, code: String) -> Vec<String> {
    if !ok {
        acc.push(format!("{field}:{code}"));
    }
    acc
}

pub fn nk_val_is_ok(acc: Vec<String>) -> bool {
    acc.is_empty()
}

pub fn nk_val_errors_json_i18n(acc: Vec<String>, lang: String) -> String {
    let mut items = Vec::with_capacity(acc.len());
    for entry in acc {
        let (field, code) = entry.split_once(':').unwrap_or(("field", &entry));
        let msg = match (lang.as_str(), code) {
            ("es", "INVALID_EMAIL") => "debe ser un correo electrónico válido",
            ("ja", "INVALID_EMAIL") => "有効なメールアドレスである必要があります",
            (_, "INVALID_EMAIL") => "must be a valid email address",
            ("es", "REQUIRED") => "es obligatorio",
            ("ja", "REQUIRED") => "必須項目です",
            (_, "REQUIRED") => "is required",
            ("es", "MIN_VALUE") => "está por debajo del mínimo",
            ("ja", "MIN_VALUE") => "最小値を下回っています",
            (_, "MIN_VALUE") => "is below minimum",
            _ => code,
        };
        items.push(format!(
            "{{\"field\":\"{field}\",\"code\":\"{code}\",\"message\":\"{msg}\"}}"
        ));
    }
    format!("{{\"ok\":false,\"lang\":\"{lang}\",\"errors\":[{}]}}", items.join(","))
}

// ==================== Structured Bounded Channels ====================

#[derive(Clone)]
pub struct NkChannel<T> {
    tx: SyncSender<T>,
    rx: Arc<Mutex<Receiver<T>>>,
}

pub fn nk_channel_bounded<T>(cap: i64) -> NkChannel<T> {
    let (tx, rx) = mpsc::sync_channel(cap.max(1) as usize);
    NkChannel {
        tx,
        rx: Arc::new(Mutex::new(rx)),
    }
}

pub fn nk_send<T>(ch: NkChannel<T>, val: T) -> bool {
    ch.tx.send(val).is_ok()
}

pub fn nk_recv<T>(ch: NkChannel<T>) -> T {
    ch.rx
        .lock()
        .expect("channel mutex poisoned")
        .recv()
        .expect("channel closed")
}
pub fn nk_err_context<T>(r: T, _ctx: String) -> T {
    r
}
"#;

struct RustEmitter {
    out: String,
    indent: usize,
    enum_names: HashSet<String>,
    fn_return_type: Option<String>,
    /// Tracks whether we are inside a `sync { ... }` scope so `spawn` emits `__nk_scope.spawn(...)`.
    in_sync_scope: bool,
    /// Map of function name -> param count for clean call emission.
    user_fns: HashSet<String>,
    /// Maps enum name -> (ok_variant, err_variant) for `?` desugaring.
    result_enums: HashMap<String, (String, String)>,
}

impl RustEmitter {
    fn new(program: &Program) -> Self {
        let mut enum_names = HashSet::new();
        let mut user_fns = HashSet::new();
        let mut result_enums = HashMap::new();

        for decl in &program.declarations {
            match &decl.node {
                TopLevelDecl::Type(td) => {
                    enum_names.insert(td.name.clone());
                    if let TypeExpr::Sum(variants) = &td.type_expr {
                        let mut ok_v = None;
                        let mut err_v = None;
                        for v in variants {
                            if v.name == "Ok" || v.name == "JsonOk" {
                                ok_v = Some(v.name.clone());
                            } else if v.name == "Err" || v.name == "JsonInvalid" {
                                err_v = Some(v.name.clone());
                            }
                        }
                        if let (Some(o), Some(e)) = (ok_v, err_v) {
                            result_enums.insert(td.name.clone(), (o, e));
                        }
                    }
                }
                TopLevelDecl::Fn(f) => {
                    user_fns.insert(f.name.clone());
                }
                TopLevelDecl::Task(t) => {
                    user_fns.insert(t.name.clone());
                }
                _ => {}
            }
        }

        Self {
            out: String::new(),
            indent: 0,
            enum_names,
            fn_return_type: None,
            in_sync_scope: false,
            user_fns,
            result_enums,
        }
    }

    fn push_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn line(&mut self, s: &str) {
        self.push_indent();
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn emit_program(&mut self, program: &Program) {
        self.line("// Generated by `nokymac build --emit-rust` (Nokyma Enterprise Escape-Hatch).");
        self.line("#![allow(dead_code, unused_variables, unused_imports, unused_mut, unused_parens, clippy::clone_on_copy, clippy::needless_return, clippy::cmp_owned)]");
        self.line("");
        self.line("mod nokyma_rt;");
        self.line("use nokyma_rt::*;");
        self.line("use std::collections::BTreeMap;");
        self.line("");

        self.emit_required_builtin_types();

        let mut has_main = false;
        let mut main_returns_unit = true;

        for decl in &program.declarations {
            match &decl.node {
                TopLevelDecl::Import(_) => {}
                TopLevelDecl::Struct(s) => self.emit_struct(s),
                TopLevelDecl::Type(t) => self.emit_type(t),
                TopLevelDecl::Interface(i) => self.emit_interface(i),
                TopLevelDecl::Impl(im) => self.emit_impl(im),
                TopLevelDecl::Fn(f) => {
                    if f.name == "main" {
                        has_main = true;
                        main_returns_unit = match &f.return_type {
                            None => true,
                            Some(TypeExpr::Simple { name, .. }) => name == "Unit",
                            _ => false,
                        };
                    }
                    self.emit_fn(f, false);
                }
                TopLevelDecl::Task(t) => self.emit_task(t),
                TopLevelDecl::Test(t) => self.emit_test(t),
            }
        }

        if has_main {
            self.line("fn main() {");
            self.indent += 1;
            if main_returns_unit {
                self.line("nokyma_main();");
            } else {
                self.line("let _ = nokyma_main();");
            }
            self.indent -= 1;
            self.line("}");
        } else {
            self.line("fn main() {}");
        }
    }

    fn emit_type_expr(&self, ty: &TypeExpr) -> String {
        match ty {
            TypeExpr::Simple { name, generics, .. } => {
                let mapped = match name.as_str() {
                    "Int" => "i64".to_string(),
                    "Float" => "f64".to_string(),
                    "Bool" => "bool".to_string(),
                    "String" => "String".to_string(),
                    "Unit" => "()".to_string(),
                    "Money" => "NkMoney".to_string(),
                    "List" => {
                        let inner = generics
                            .first()
                            .map(|g| self.emit_type_expr(g))
                            .unwrap_or_else(|| "i64".into());
                        return format!("Vec<{inner}>");
                    }
                    "Map" => {
                        let k = generics
                            .first()
                            .map(|g| self.emit_type_expr(g))
                            .unwrap_or_else(|| "String".into());
                        let v = generics
                            .get(1)
                            .map(|g| self.emit_type_expr(g))
                            .unwrap_or_else(|| "String".into());
                        return format!("BTreeMap<{k}, {v}>");
                    }
                    other => other.to_string(),
                };
                if generics.is_empty() {
                    mapped
                } else {
                    let gs: Vec<String> = generics.iter().map(|g| self.emit_type_expr(g)).collect();
                    format!("{mapped}<{}>", gs.join(", "))
                }
            }
            TypeExpr::Channel(inner) => format!("NkChannel<{}>", self.emit_type_expr(inner)),
            TypeExpr::Fn { params, ret } => {
                let ps: Vec<String> = params.iter().map(|p| self.emit_type_expr(p)).collect();
                format!("fn({}) -> {}", ps.join(", "), self.emit_type_expr(ret))
            }
            TypeExpr::Sum(_) | TypeExpr::Product(_) => "()".into(),
        }
    }

    fn emit_struct(&mut self, s: &StructDecl) {
        self.line("#[derive(Debug, Clone, PartialEq)]");
        let gens = if s.generics.is_empty() {
            String::new()
        } else {
            format!("<{}>", s.generics.join(", "))
        };
        self.line(&format!("pub struct {}{} {{", s.name, gens));
        self.indent += 1;
        for FieldDecl {
            name, type_expr, ..
        } in &s.fields
        {
            self.line(&format!(
                "pub {}: {},",
                name,
                self.emit_type_expr(type_expr)
            ));
        }
        self.indent -= 1;
        self.line("}");
        self.line("");
    }

    /// Emit predeclared ADTs that must be available to generated Rust programs.
    /// User declarations shadow builtins, matching the semantic environment.
    fn emit_required_builtin_types(&mut self) {
        let generic_params: HashMap<String, Vec<String>> = crate::stdlib::builtin_enum_generics()
            .into_iter()
            .map(|(name, params)| (name.to_string(), params))
            .collect();

        for (name, variants) in crate::stdlib::builtin_enums() {
            if !matches!(
                name,
                "Result"
                    | "Option"
                    | "ErrorKind"
                    | "DriverError"
                    | "ChannelSendOutcome"
                    | "ChannelRecvOutcome"
            ) || self.enum_names.contains(name)
            {
                continue;
            }

            let generics = generic_params
                .get(name)
                .map(|params| format!("<{}>", params.join(", ")))
                .unwrap_or_default();
            self.line("#[derive(Debug, Clone, PartialEq)]");
            self.line(&format!("pub enum {name}{generics} {{"));
            self.indent += 1;
            for variant in variants {
                if variant.parameters.is_empty() {
                    self.line(&format!("{},", variant.name));
                } else {
                    let payloads: Vec<String> = variant
                        .parameters
                        .iter()
                        .map(|ty| self.emit_type_expr(ty))
                        .collect();
                    self.line(&format!("{}({}),", variant.name, payloads.join(", ")));
                }
            }
            self.indent -= 1;
            self.line("}");
            self.line("");
        }
    }

    fn emit_type(&mut self, td: &TypeDecl) {
        match &td.type_expr {
            TypeExpr::Sum(variants) => {
                self.line("#[derive(Debug, Clone, PartialEq)]");
                self.line(&format!("pub enum {} {{", td.name));
                self.indent += 1;
                for v in variants {
                    if v.parameters.is_empty() {
                        self.line(&format!("{},", v.name));
                    } else {
                        let ps: Vec<String> = v
                            .parameters
                            .iter()
                            .map(|p| self.emit_type_expr(p))
                            .collect();
                        self.line(&format!("{}({}),", v.name, ps.join(", ")));
                    }
                }
                self.indent -= 1;
                self.line("}");
                self.line("");
            }
            other => {
                self.line(&format!(
                    "pub type {} = {};",
                    td.name,
                    self.emit_type_expr(other)
                ));
                self.line("");
            }
        }
    }

    fn emit_interface(&mut self, iface: &InterfaceDecl) {
        self.line(&format!("pub trait {} {{", iface.name));
        self.indent += 1;
        for m in &iface.methods {
            let params: Vec<String> = m
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, self.emit_type_expr(&p.type_expr)))
                .collect();
            let ret = m
                .return_type
                .as_ref()
                .map(|r| format!(" -> {}", self.emit_type_expr(r)))
                .unwrap_or_default();
            self.line(&format!("fn {}({}){};", m.name, params.join(", "), ret));
        }
        self.indent -= 1;
        self.line("}");
        self.line("");
    }

    fn emit_impl(&mut self, im: &ImplDecl) {
        if let Some(iface) = &im.interface_name {
            self.line(&format!("impl {} for {} {{", iface, im.target_type));
        } else {
            self.line(&format!("impl {} {{", im.target_type));
        }
        self.indent += 1;
        for m in &im.methods {
            self.emit_fn(m, true);
        }
        self.indent -= 1;
        self.line("}");
        self.line("");
    }

    fn emit_fn(&mut self, f: &FnDecl, in_impl: bool) {
        let rust_name = if !in_impl && f.name == "main" {
            "nokyma_main".to_string()
        } else {
            f.name.clone()
        };
        let gens = if f.generics.is_empty() {
            String::new()
        } else {
            format!("<{}: Clone>", f.generics.join(": Clone, "))
        };
        let params: Vec<String> = f.params.iter().map(|p| self.emit_param(p)).collect();
        let ret_str = f
            .return_type
            .as_ref()
            .map(|r| self.emit_type_expr(r))
            .unwrap_or_else(|| "()".into());
        let vis = if in_impl { "" } else { "pub " };
        let sig_ret = if ret_str == "()" {
            String::new()
        } else {
            format!(" -> {ret_str}")
        };
        self.line(&format!(
            "{}fn {}{}({}){} {{",
            vis,
            rust_name,
            gens,
            params.join(", "),
            sig_ret
        ));
        let prev_ret = self.fn_return_type.replace(ret_str);
        self.indent += 1;
        for c in &f.contracts {
            if let ContractClause::Requires(expr) = c {
                let cond = self.emit_expr(expr);
                self.line(&format!("assert!({cond}, \"contract requires failed\");"));
            }
        }
        self.emit_block_stmts(&f.body);
        self.indent -= 1;
        self.fn_return_type = prev_ret;
        self.line("}");
        self.line("");
    }

    fn emit_task(&mut self, t: &TaskDecl) {
        let params: Vec<String> = t.params.iter().map(|p| self.emit_param(p)).collect();
        self.line(&format!("pub fn {}({}) {{", t.name, params.join(", ")));
        let prev_ret = self.fn_return_type.replace("()".into());
        self.indent += 1;
        self.emit_block_stmts(&t.body);
        self.indent -= 1;
        self.fn_return_type = prev_ret;
        self.line("}");
        self.line("");
    }

    fn emit_test(&mut self, t: &TestDecl) {
        let safe_name: String = t
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.line("#[cfg(test)]");
        self.line("#[test]");
        self.line(&format!("fn test_{safe_name}() {{"));
        let prev_ret = self.fn_return_type.replace("()".into());
        self.indent += 1;
        self.emit_block_stmts(&t.body);
        self.indent -= 1;
        self.fn_return_type = prev_ret;
        self.line("}");
        self.line("");
    }

    fn emit_param(&self, p: &Param) -> String {
        if p.name == "self" {
            "&self".to_string()
        } else {
            format!("{}: {}", p.name, self.emit_type_expr(&p.type_expr))
        }
    }

    fn emit_block_stmts(&mut self, block: &Block) {
        for stmt in &block.statements {
            self.emit_stmt(&stmt.node);
        }
    }

    fn emit_stmt(&mut self, stmt: &Statement) {
        match stmt {
            Statement::Let {
                name,
                mutable,
                type_expr,
                value,
            } => {
                let mut_kw = if *mutable { "mut " } else { "" };
                let ty_ann = type_expr
                    .as_ref()
                    .map(|t| format!(": {}", self.emit_type_expr(t)))
                    .unwrap_or_default();
                let val = self.emit_expr(value);
                self.line(&format!("let {mut_kw}{name}{ty_ann} = {val};"));
            }
            Statement::Assignment { target, value } => {
                let val = self.emit_expr(value);
                self.line(&format!("{target} = {val};"));
            }
            Statement::While { condition, body } => {
                let cond = self.emit_expr(condition);
                self.line(&format!("while {cond} {{"));
                self.indent += 1;
                self.emit_block_stmts(body);
                self.indent -= 1;
                self.line("}");
            }
            Statement::Break => self.line("break;"),
            Statement::Continue => self.line("continue;"),
            Statement::Return(Some(e)) => {
                let v = self.emit_expr(e);
                self.line(&format!("return {v};"));
            }
            Statement::Return(None) => self.line("return;"),
            Statement::Sync(body) => {
                self.line("std::thread::scope(|__nk_scope| {");
                let prev = self.in_sync_scope;
                self.in_sync_scope = true;
                self.indent += 1;
                self.emit_block_stmts(body);
                self.indent -= 1;
                self.in_sync_scope = prev;
                self.line("});");
            }
            Statement::Spawn(expr) => {
                if let Expr::Call { callee, args } = expr {
                    let fn_name = self.emit_expr_no_clone(callee);
                    let mut clone_stmts = Vec::new();
                    let mut arg_names = Vec::new();
                    for (idx, a) in args.iter().enumerate() {
                        let tmp = format!("__sp_arg_{idx}");
                        let emitted = self.emit_expr_no_clone(a);
                        clone_stmts.push(format!("let {tmp} = ({emitted}).clone();"));
                        arg_names.push(tmp);
                    }
                    if self.in_sync_scope {
                        self.line("{");
                        self.indent += 1;
                        for cs in clone_stmts {
                            self.line(&cs);
                        }
                        self.line(&format!(
                            "__nk_scope.spawn(move || {{ {}({}); }});",
                            fn_name,
                            arg_names.join(", ")
                        ));
                        self.indent -= 1;
                        self.line("}");
                    } else {
                        self.line(&format!(
                            "std::thread::spawn(move || {{ {}({}); }});",
                            fn_name,
                            args.iter()
                                .map(|a| self.emit_expr(a))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                } else {
                    let e = self.emit_expr(expr);
                    self.line(&format!("std::thread::spawn(move || {{ let _ = {e}; }});"));
                }
            }
            Statement::Expr(Expr::Match { target, arms }) => {
                let t = self.emit_expr(target);
                self.line(&format!("match {t} {{"));
                self.indent += 1;
                for arm in arms {
                    let pat = self.emit_pattern(&arm.pattern);
                    let body = self.emit_expr(&arm.body);
                    self.line(&format!("{pat} => {{ {body}; }}"));
                }
                self.indent -= 1;
                self.line("}");
            }
            Statement::Expr(e) => {
                let s = self.emit_expr(e);
                self.line(&format!("{s};"));
            }
        }
    }

    fn emit_expr(&self, expr: &Expr) -> String {
        match expr {
            Expr::Literal(lit) => match lit {
                Literal::Int(n) => format!("{n}_i64"),
                Literal::Float(f) => {
                    let s = format!("{f}");
                    if s.contains('.') || s.contains('e') {
                        format!("{s}_f64")
                    } else {
                        format!("{s}.0_f64")
                    }
                }
                Literal::String(s) => format!("{:?}.to_string()", s),
                Literal::Bool(b) => b.to_string(),
            },
            Expr::Variable(v) => format!("{v}.clone()"),
            Expr::FieldAccess { base, field } => {
                let b = self.emit_expr_no_clone(base);
                if field == "length" {
                    format!("({b}.len() as i64)")
                } else {
                    format!("{b}.{field}.clone()")
                }
            }
            Expr::ListLiteral(items) => {
                let xs: Vec<String> = items.iter().map(|e| self.emit_expr(e)).collect();
                format!("vec![{}]", xs.join(", "))
            }
            Expr::Index { base, index } => {
                let b = self.emit_expr_no_clone(base);
                let i = self.emit_expr(index);
                format!("{b}[({i}) as usize].clone()")
            }
            Expr::StructInit { name, fields } => {
                let fs: Vec<String> = fields
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", self.emit_expr(v)))
                    .collect();
                format!("{name} {{ {} }}", fs.join(", "))
            }
            Expr::Path {
                type_name,
                member,
                args,
            } => {
                if let Some(arg_list) = args {
                    let xs: Vec<String> = arg_list.iter().map(|a| self.emit_expr(a)).collect();
                    format!("{type_name}::{member}({})", xs.join(", "))
                } else {
                    format!("{type_name}::{member}")
                }
            }
            Expr::Pipeline { left, right } => match right.as_ref() {
                Expr::Call { callee, args } => {
                    let mut all_args = Vec::with_capacity(args.len() + 1);
                    all_args.push(left.as_ref().clone());
                    all_args.extend(args.iter().cloned());
                    self.emit_call(callee, &all_args)
                }
                Expr::Variable(fn_name) => {
                    let callee = Expr::Variable(fn_name.clone());
                    self.emit_call(&callee, &[left.as_ref().clone()])
                }
                _ => self.emit_expr(right),
            },
            Expr::Call { callee, args } => self.emit_call(callee, args),
            Expr::Binary { op, left, right } => {
                let l = self.emit_expr(left);
                let r = self.emit_expr(right);
                match op {
                    BinaryOp::Add => format!("nk_add({l}, {r})"),
                    BinaryOp::Sub => format!("({l} - {r})"),
                    BinaryOp::Mul => format!("({l} * {r})"),
                    BinaryOp::Div => format!("({l} / {r})"),
                    BinaryOp::Mod => format!("({l} % {r})"),
                    BinaryOp::Eq => format!("({l} == {r})"),
                    BinaryOp::Neq => format!("({l} != {r})"),
                    BinaryOp::Lt => format!("({l} < {r})"),
                    BinaryOp::Lte => format!("({l} <= {r})"),
                    BinaryOp::Gt => format!("({l} > {r})"),
                    BinaryOp::Gte => format!("({l} >= {r})"),
                    BinaryOp::And => format!("({l} && {r})"),
                    BinaryOp::Or => format!("({l} || {r})"),
                }
            }
            Expr::Unary { op, operand } => {
                let o = self.emit_expr(operand);
                match op {
                    UnaryOp::Not => format!("(!{o})"),
                    UnaryOp::Neg => format!("(-{o})"),
                }
            }
            Expr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let cond = self.emit_expr(condition);
                let mut sub = RustEmitter {
                    out: String::new(),
                    indent: self.indent + 1,
                    enum_names: self.enum_names.clone(),
                    fn_return_type: self.fn_return_type.clone(),
                    in_sync_scope: self.in_sync_scope,
                    user_fns: self.user_fns.clone(),
                    result_enums: self.result_enums.clone(),
                };
                sub.emit_block_expr_body(then_branch);
                let then_body = sub.out;
                if let Some(eb) = else_branch {
                    let mut sub_else = RustEmitter {
                        out: String::new(),
                        indent: self.indent + 1,
                        enum_names: self.enum_names.clone(),
                        fn_return_type: self.fn_return_type.clone(),
                        in_sync_scope: self.in_sync_scope,
                        user_fns: self.user_fns.clone(),
                        result_enums: self.result_enums.clone(),
                    };
                    sub_else.emit_block_expr_body(eb);
                    format!("if {cond} {{\n{then_body}}} else {{\n{}}}", sub_else.out)
                } else {
                    format!("if {cond} {{\n{then_body}}}")
                }
            }
            Expr::Match { target, arms } => {
                let t = self.emit_expr(target);
                let mut s = format!("match {t} {{\n");
                for arm in arms {
                    let pat = self.emit_pattern(&arm.pattern);
                    let body = self.emit_expr(&arm.body);
                    s.push_str(&format!("        {pat} => {body},\n"));
                }
                s.push_str("    }");
                s
            }
            Expr::Block(b) => {
                let mut sub = RustEmitter {
                    out: String::new(),
                    indent: self.indent + 1,
                    enum_names: self.enum_names.clone(),
                    fn_return_type: self.fn_return_type.clone(),
                    in_sync_scope: self.in_sync_scope,
                    user_fns: self.user_fns.clone(),
                    result_enums: self.result_enums.clone(),
                };
                sub.emit_block_expr_body(b);
                format!("{{\n{}}}", sub.out)
            }
            Expr::Try(inner) => {
                let e = self.emit_expr(inner);
                let ret_enum = self
                    .fn_return_type
                    .clone()
                    .unwrap_or_else(|| "StdResult".into());
                let (ok_v, err_v) = self
                    .result_enums
                    .get(&ret_enum)
                    .cloned()
                    .unwrap_or_else(|| ("Ok".into(), "Err".into()));
                format!(
                    "match {e} {{ {ret_enum}::{ok_v}(__v) => __v, {ret_enum}::{err_v}(__e) => return {ret_enum}::{err_v}(__e) }}"
                )
            }
            Expr::Lambda { params, body } => {
                let ps: Vec<String> = params
                    .iter()
                    .map(|p| format!("{}: {}", p.name, self.emit_type_expr(&p.type_expr)))
                    .collect();
                format!("|{}| {}", ps.join(", "), self.emit_expr(body))
            }
        }
    }

    fn emit_expr_no_clone(&self, expr: &Expr) -> String {
        match expr {
            Expr::Variable(v) => v.clone(),
            other => self.emit_expr(other),
        }
    }

    fn emit_block_expr_body(&mut self, block: &Block) {
        let len = block.statements.len();
        for (i, stmt) in block.statements.iter().enumerate() {
            let is_last = i + 1 == len;
            if is_last && let Statement::Expr(e) = &stmt.node {
                let s = self.emit_expr(e);
                self.line(&s);
                continue;
            }
            self.emit_stmt(&stmt.node);
        }
    }

    fn emit_pattern(&self, pat: &Pattern) -> String {
        match pat {
            Pattern::Wildcard => "_".into(),
            Pattern::Variable(v) => v.clone(),
            Pattern::Literal(l) => match l {
                Literal::Int(n) => format!("{n}_i64"),
                Literal::Float(f) => format!("{f}_f64"),
                Literal::Bool(b) => b.to_string(),
                Literal::String(s) => format!("{s:?}"),
            },
            Pattern::Variant {
                enum_name,
                name,
                subpatterns,
            } => {
                let prefix = match enum_name {
                    Some(en) => format!("{en}::{name}"),
                    None => name.clone(),
                };
                if subpatterns.is_empty() {
                    prefix
                } else {
                    let subs: Vec<String> =
                        subpatterns.iter().map(|p| self.emit_pattern(p)).collect();
                    format!("{prefix}({})", subs.join(", "))
                }
            }
        }
    }

    fn emit_call(&self, callee: &Expr, args: &[Expr]) -> String {
        // Method call like `xs.push(v)`
        if let Expr::FieldAccess { base, field } = callee {
            let b = self.emit_expr_no_clone(base);
            let xs: Vec<String> = args.iter().map(|a| self.emit_expr(a)).collect();
            return format!("{b}.{field}({})", xs.join(", "));
        }
        if let Expr::Variable(name) = callee {
            let xs: Vec<String> = args.iter().map(|a| self.emit_expr(a)).collect();
            let mapped = match name.as_str() {
                "print" => "nk_print",
                "assert" => "nk_assert",
                "to_string" => "nk_to_string",
                "to_int" => "nk_to_int",
                "to_float" => "nk_to_float",
                "str_trim" => "nk_str_trim",
                "str_split" => "nk_str_split",
                "str_starts_with" => "nk_str_starts_with",
                "str_contains" => "nk_str_contains",
                "str_slice" => "nk_str_slice",
                "str_is_email" => "nk_str_is_email",
                "str_is_uuid" => "nk_str_is_uuid",
                "map_new" => "nk_map_new",
                "map_set" => "nk_map_set",
                "map_get" => "nk_map_get",
                "map_get_or" => "nk_map_get_or",
                "map_has" => "nk_map_has",
                "map_remove" => "nk_map_remove",
                "map_keys" => "nk_map_keys",
                "map_len" => "nk_map_len",
                "money_from_minor" => "nk_money_from_minor",
                "money_minor" => "nk_money_minor",
                "money_currency" => "nk_money_currency",
                "money_add" => "nk_money_add",
                "money_sub" => "nk_money_sub",
                "money_format" => "nk_money_format",
                "val_new" => "nk_val_new",
                "val_check" => "nk_val_check",
                "val_is_ok" => "nk_val_is_ok",
                "val_errors_json_i18n" => "nk_val_errors_json_i18n",
                "channel_bounded" => "nk_channel_bounded",
                "send" => "nk_send",
                "recv" => "nk_recv",
                "err_context" => "nk_err_context",
                other => other,
            };
            return format!("{mapped}({})", xs.join(", "));
        }
        let c = self.emit_expr(callee);
        let xs: Vec<String> = args.iter().map(|a| self.emit_expr(a)).collect();
        format!("{c}({})", xs.join(", "))
    }
}

/// Conservative gate for the AST-to-Rust escape hatch.
///
/// This emitter does not consume the shared ownership plan yet. Until #150 lands,
/// any explicit linear qualifier anywhere in the program makes emission unsafe.
/// Walk the complete AST so nested generic payloads and less-obvious type sites
/// (fields, lambdas, local annotations, contracts and nested blocks) fail closed.
fn type_expr_has_unique(ty: &TypeExpr) -> bool {
    use crate::frontend::ast::LinearQualifier;

    match ty {
        TypeExpr::Simple {
            qualifier,
            generics,
            ..
        } => {
            matches!(
                qualifier,
                Some(LinearQualifier::Unique | LinearQualifier::MutableBorrow)
            )
                || generics.iter().any(type_expr_has_unique)
        }
        TypeExpr::Sum(variants) => variants
            .iter()
            .flat_map(|variant| &variant.parameters)
            .any(type_expr_has_unique),
        TypeExpr::Product(fields) => fields.iter().any(|field| {
            type_expr_has_unique(&field.type_expr)
                || field.constraint.as_ref().is_some_and(expr_has_unique)
        }),
        TypeExpr::Channel(inner) => type_expr_has_unique(inner),
        TypeExpr::Fn { params, ret } => {
            params.iter().any(type_expr_has_unique) || type_expr_has_unique(ret)
        }
    }
}

fn param_has_unique(param: &Param) -> bool {
    use crate::frontend::ast::LinearQualifier;

    matches!(
        param.qualifier.as_ref(),
        Some(LinearQualifier::Unique | LinearQualifier::MutableBorrow)
    )
        || type_expr_has_unique(&param.type_expr)
}

fn block_has_unique(block: &Block) -> bool {
    block.statements.iter().any(|stmt| match &stmt.node {
        Statement::Let {
            type_expr, value, ..
        } => type_expr.as_ref().is_some_and(type_expr_has_unique) || expr_has_unique(value),
        Statement::Assignment { value, .. } | Statement::Expr(value) | Statement::Spawn(value) => {
            expr_has_unique(value)
        }
        Statement::While { condition, body } => {
            expr_has_unique(condition) || block_has_unique(body)
        }
        Statement::Sync(body) => block_has_unique(body),
        Statement::Return(value) => value.as_ref().is_some_and(expr_has_unique),
        Statement::Break | Statement::Continue => false,
    })
}

fn expr_has_unique(expr: &Expr) -> bool {
    match expr {
        Expr::Literal(_) | Expr::Variable(_) => false,
        Expr::Call { callee, args } => expr_has_unique(callee) || args.iter().any(expr_has_unique),
        Expr::FieldAccess { base, .. } => expr_has_unique(base),
        Expr::Pipeline { left, right } | Expr::Binary { left, right, .. } => {
            expr_has_unique(left) || expr_has_unique(right)
        }
        Expr::Match { target, arms } => {
            expr_has_unique(target) || arms.iter().any(|arm| expr_has_unique(&arm.body))
        }
        Expr::Unary { operand, .. } | Expr::Try(operand) => expr_has_unique(operand),
        Expr::Block(block) => block_has_unique(block),
        Expr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            expr_has_unique(condition)
                || block_has_unique(then_branch)
                || else_branch.as_ref().is_some_and(block_has_unique)
        }
        Expr::StructInit { fields, .. } => fields.iter().any(|(_, value)| expr_has_unique(value)),
        Expr::ListLiteral(items) => items.iter().any(expr_has_unique),
        Expr::Index { base, index } => expr_has_unique(base) || expr_has_unique(index),
        Expr::Path { args, .. } => args
            .as_ref()
            .is_some_and(|items| items.iter().any(expr_has_unique)),
        Expr::Lambda { params, body } => {
            params.iter().any(param_has_unique) || expr_has_unique(body)
        }
    }
}

fn fn_decl_has_unique(function: &FnDecl) -> bool {
    function.params.iter().any(param_has_unique)
        || function
            .return_type
            .as_ref()
            .is_some_and(type_expr_has_unique)
        || function.contracts.iter().any(|contract| match contract {
            ContractClause::Requires(expr) | ContractClause::Ensures(expr) => expr_has_unique(expr),
        })
        || block_has_unique(&function.body)
}

fn program_uses_linear_ownership(program: &Program) -> bool {
    program.declarations.iter().any(|decl| match &decl.node {
        TopLevelDecl::Import(_) => false,
        TopLevelDecl::Interface(interface) => interface.methods.iter().any(|method| {
            method.params.iter().any(param_has_unique)
                || method
                    .return_type
                    .as_ref()
                    .is_some_and(type_expr_has_unique)
                || method.contracts.iter().any(|contract| match contract {
                    ContractClause::Requires(expr) | ContractClause::Ensures(expr) => {
                        expr_has_unique(expr)
                    }
                })
        }),
        TopLevelDecl::Impl(implementation) => implementation.methods.iter().any(fn_decl_has_unique),
        TopLevelDecl::Type(declaration) => {
            type_expr_has_unique(&declaration.type_expr)
                || declaration.refinement.as_ref().is_some_and(expr_has_unique)
        }
        TopLevelDecl::Fn(function) => fn_decl_has_unique(function),
        TopLevelDecl::Task(task) => {
            task.params.iter().any(param_has_unique) || block_has_unique(&task.body)
        }
        TopLevelDecl::Struct(structure) => structure.fields.iter().any(|field| {
            type_expr_has_unique(&field.type_expr)
                || field.constraint.as_ref().is_some_and(expr_has_unique)
        }),
        TopLevelDecl::Test(test) => block_has_unique(&test.body),
    })
}

/// Emits clean, readable Rust source code from a type-checked Nokyma [`Program`].
pub fn emit_rust_source(program: &Program) -> Result<String, String> {
    if program_uses_linear_ownership(program) {
        return Err(
            "Rust emission is temporarily unavailable for programs using linear ownership; \
             this backend does not yet consume the shared ownership plan. Use another backend \
             or track the permanent Rust emitter migration in #150."
                .to_string(),
        );
    }

    let mut emitter = RustEmitter::new(program);
    emitter.emit_program(program);
    Ok(emitter.out)
}

/// Emits a complete, zero-dependency Cargo project (`Cargo.toml`, `src/nokyma_rt.rs`, `src/main.rs`)
/// ready for `cargo build`, `cargo test`, and `cargo clippy -- -D warnings`.
pub fn emit_rust_cargo_project(
    program: &Program,
    project_name: &str,
    out_dir: &Path,
) -> Result<RustEmitReport, String> {
    let main_rs = emit_rust_source(program)?;
    let src_dir = out_dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|e| {
        format!(
            "Failed to create Rust output dir '{}': {}",
            src_dir.display(),
            e
        )
    })?;

    let safe_pkg: String = project_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let pkg_name = if safe_pkg.is_empty() {
        "nokyma_app".to_string()
    } else {
        safe_pkg
    };

    let cargo_toml = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n"
    );
    fs::write(out_dir.join("Cargo.toml"), cargo_toml)
        .map_err(|e| format!("Failed to write Cargo.toml: {}", e))?;
    fs::write(src_dir.join("nokyma_rt.rs"), NOKYMA_RT_RS)
        .map_err(|e| format!("Failed to write src/nokyma_rt.rs: {}", e))?;
    let main_rs_path = src_dir.join("main.rs");
    fs::write(&main_rs_path, &main_rs)
        .map_err(|e| format!("Failed to write src/main.rs: {}", e))?;

    Ok(RustEmitReport {
        project_dir: out_dir.to_path_buf(),
        main_rs_path,
        rust_bytes: main_rs.len(),
    })
}
