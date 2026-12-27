//! Enterprise Escape-Hatch: Readable, Idiomatic Rust Transpilation Backend (`--emit-rust`, Phase 16.5).
//!
//! Translates a type-checked Nokyma [`Program`] into a standalone, zero-dependency Cargo project
//! (`Cargo.toml` + `src/nokyma_rt.rs` + `src/main.rs`) that compiles with `cargo build` and passes
//! `cargo clippy -- -D warnings`.

use crate::frontend::ast::{
    BinaryOp, Block, FieldDecl, FnDecl, LinearQualifier, Literal, Param, Program, Statement,
    StructDecl, TaskDecl, TopLevelDecl, TypeDecl, TypeExpr, UnaryOp,
};
use crate::ir::lower::LoweringContext;
use crate::ir::perceus::PerceusPass;
use crate::ir::{IrExpr, IrFunction, IrModule, IrParam, IrPattern, IrStmt, IrType};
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

pub fn nk_str_ends_with(s: String, suffix: String) -> bool {
    s.ends_with(&suffix)
}

pub fn nk_str_index_of(s: String, needle: String) -> i64 {
    if needle.is_empty() {
        return 0;
    }
    match s.find(&needle) {
        Some(byte_idx) => s[..byte_idx].chars().count() as i64,
        None => -1,
    }
}

pub fn nk_str_to_upper(s: String) -> String {
    s.to_uppercase()
}

pub fn nk_str_to_lower(s: String) -> String {
    s.to_lowercase()
}

pub fn nk_str_replace(s: String, from: String, to: String) -> String {
    if from.is_empty() {
        return s;
    }
    s.replace(&from, &to)
}

pub fn nk_str_join(parts: Vec<String>, sep: String) -> String {
    parts.join(&sep)
}

pub fn nk_str_repeat(s: String, n: i64) -> String {
    if n <= 0 {
        return String::new();
    }
    s.repeat(n as usize)
}

pub trait NkNum: Copy + PartialOrd {
    fn nk_abs(self) -> Self;
}
impl NkNum for i64 {
    fn nk_abs(self) -> Self {
        self.saturating_abs()
    }
}
impl NkNum for f64 {
    fn nk_abs(self) -> Self {
        self.abs()
    }
}

pub fn nk_abs<T: NkNum>(v: T) -> T {
    v.nk_abs()
}

pub fn nk_min<T: NkNum>(a: T, b: T) -> T {
    if a <= b { a } else { b }
}

pub fn nk_max<T: NkNum>(a: T, b: T) -> T {
    if a >= b { a } else { b }
}

pub fn nk_clamp<T: NkNum>(v: T, lo: T, hi: T) -> T {
    if v < lo { lo } else if v > hi { hi } else { v }
}

pub fn nk_int_pow(base: i64, exp: i64) -> i64 {
    if exp < 0 { 0 } else { base.saturating_pow(exp as u32) }
}

pub fn nk_list_reverse<T>(mut xs: Vec<T>) -> Vec<T> {
    xs.reverse();
    xs
}

pub fn nk_list_range(start: i64, end: i64) -> Vec<i64> {
    if start >= end { Vec::new() } else { (start..end).collect() }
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

pub fn nk_money_format(locale: String, m: NkMoney, style: String) -> String {
    let use_code = style == "code";
    let sym = if use_code {
        m.currency.as_str()
    } else {
        match m.currency.as_str() {
            "EUR" => "€",
            "USD" => "$",
            "GBP" => "£",
            "JPY" => "¥",
            other => other,
        }
    };
    let sep = if use_code { "\u{00a0}" } else { "" };
    if m.currency == "JPY" {
        return if locale.starts_with("es") {
            format!("{}{sep}{sym}", m.minor)
        } else {
            format!("{sym}{sep}{}", m.minor)
        };
    }
    let whole = m.minor / 100;
    let frac = (m.minor % 100).abs();
    if locale.starts_with("es") {
        let es_sep = if use_code { "\u{00a0}" } else { " " };
        format!("{whole},{frac:02}{es_sep}{sym}")
    } else {
        format!("{sym}{sep}{whole}.{frac:02}")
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
pub trait NkErrContext {
    fn nk_with_context(self, ctx: String) -> Self;
}

pub fn nk_err_context<T: NkErrContext>(r: T, ctx: String) -> T {
    r.nk_with_context(ctx)
}

/// Non-`Clone` linear resource representation for `unique Tensor` in generated Rust.
#[derive(Debug, PartialEq, Eq)]
pub struct NkTensor {
    pub length: i64,
}

impl NkTensor {
    pub fn new(length: i64) -> Self {
        Self { length }
    }

    pub fn len(&self) -> usize {
        self.length.max(0) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.length <= 0
    }
}
"#;

struct RustEmitter<'a> {
    out: String,
    indent: usize,
    ir_module: &'a IrModule,
    enum_names: HashSet<String>,
    /// All structs/enums whose definition directly or transitively carries linear (`unique`) data.
    linear_type_names: HashSet<String>,
    /// Maps enum variant name -> declaring enum name for unqualified unit patterns (e.g. `Stop` -> `JobMsg`).
    variant_to_enum: HashMap<String, String>,
    /// Maps function name -> per-parameter ownership qualifier from `IrModule`.
    fn_param_modes: HashMap<String, Vec<Option<LinearQualifier>>>,
    /// Maps function name -> per-parameter scalar flag (`Int`/`Float`/`Bool`).
    fn_param_scalar: HashMap<String, Vec<bool>>,
    /// Per-function map of `let` variable name -> optional explicit Rust type from AST.
    fn_let_types: HashMap<String, HashMap<String, String>>,
    /// AST signatures for exact static Rust types (generics, channels, fn pointers, return types).
    ast_fns: HashMap<String, &'a FnDecl>,
    ast_tasks: HashMap<String, &'a TaskDecl>,
    /// Current function context.
    current_borrowed: HashMap<String, (LinearQualifier, bool)>,
    current_linear_locals: HashSet<String>,
    current_mutable_locals: HashSet<String>,
    current_moved_locals: HashSet<String>,
    current_fn_returns_scalar: bool,
    in_sync_scope: bool,
}

impl<'a> RustEmitter<'a> {
    fn new(program: &'a Program, ir_module: &'a IrModule) -> Self {
        let mut enum_names = HashSet::new();
        let mut variant_to_enum = HashMap::new();
        let mut ast_fns = HashMap::new();
        let mut ast_tasks = HashMap::new();
        let mut fn_let_types: HashMap<String, HashMap<String, String>> = HashMap::new();

        for (ename, variants) in crate::stdlib::builtin_enums() {
            for v in variants {
                variant_to_enum
                    .entry(v.name)
                    .or_insert_with(|| ename.to_string());
            }
        }

        let mut linear_type_names: HashSet<String> = [
            "Tensor",
            "Matrix",
            "PgTx",
            "KvTx",
            "HttpReply",
            "QueueMsg",
            "NkTensor",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        for decl in &program.declarations {
            match &decl.node {
                TopLevelDecl::Type(td) => {
                    enum_names.insert(td.name.clone());
                    if let TypeExpr::Sum(variants) = &td.type_expr {
                        for v in variants {
                            variant_to_enum.insert(v.name.clone(), td.name.clone());
                        }
                    }
                    if type_expr_has_linear_payload(&td.type_expr, &linear_type_names) {
                        linear_type_names.insert(td.name.clone());
                    }
                }
                TopLevelDecl::Struct(sd) => {
                    if sd
                        .fields
                        .iter()
                        .any(|f| type_expr_has_linear_payload(&f.type_expr, &linear_type_names))
                    {
                        linear_type_names.insert(sd.name.clone());
                    }
                }
                TopLevelDecl::Fn(f) => {
                    ast_fns.insert(f.name.clone(), f);
                }
                TopLevelDecl::Task(t) => {
                    ast_tasks.insert(t.name.clone(), t);
                }
                TopLevelDecl::Impl(im) => {
                    for m in &im.methods {
                        let mangled = crate::semantic::typecheck::interfaces::mangle_method_name(
                            &im.target_type,
                            &m.name,
                        );
                        ast_fns.insert(mangled, m);
                    }
                }
                _ => {}
            }
        }

        // Fixed-point propagation of linearity across structs/enums.
        loop {
            let before = linear_type_names.len();
            for decl in &program.declarations {
                match &decl.node {
                    TopLevelDecl::Type(td)
                        if type_expr_has_linear_payload(&td.type_expr, &linear_type_names) =>
                    {
                        linear_type_names.insert(td.name.clone());
                    }
                    TopLevelDecl::Struct(sd)
                        if sd.fields.iter().any(|f| {
                            type_expr_has_linear_payload(&f.type_expr, &linear_type_names)
                        }) =>
                    {
                        linear_type_names.insert(sd.name.clone());
                    }
                    _ => {}
                }
            }
            if linear_type_names.len() == before {
                break;
            }
        }

        // Collect optional `let` type annotations from AST (per function).
        let mut emitter = Self {
            out: String::new(),
            indent: 0,
            ir_module,
            enum_names,
            linear_type_names,
            variant_to_enum,
            fn_param_modes: HashMap::new(),
            fn_param_scalar: HashMap::new(),
            fn_let_types: HashMap::new(),
            ast_fns,
            ast_tasks,
            current_borrowed: HashMap::new(),
            current_linear_locals: HashSet::new(),
            current_mutable_locals: HashSet::new(),
            current_moved_locals: HashSet::new(),
            current_fn_returns_scalar: false,
            in_sync_scope: false,
        };

        for (name, f) in &emitter.ast_fns {
            let mut map = HashMap::new();
            collect_block_let_types(&f.body, &mut map, &emitter);
            fn_let_types.insert(name.clone(), map);
        }
        for (name, t) in &emitter.ast_tasks {
            let mut map = HashMap::new();
            collect_block_let_types(&t.body, &mut map, &emitter);
            fn_let_types.insert(name.clone(), map);
        }
        emitter.fn_let_types = fn_let_types;

        for f in &ir_module.functions {
            let modes = f.params.iter().map(param_mode).collect();
            let scalars = f.params.iter().map(|p| is_scalar_ir_type(&p.ty)).collect();
            emitter.fn_param_modes.insert(f.name.clone(), modes);
            emitter.fn_param_scalar.insert(f.name.clone(), scalars);
        }

        emitter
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
        self.line("// Generated by `nokymac build --emit-rust` (Nokyma IR + Perceus ownership).");
        self.line("#![allow(dead_code, non_snake_case, unused_variables, unused_imports, unused_mut, unused_parens, clippy::clone_on_copy, clippy::double_parens, clippy::needless_return, clippy::cmp_owned, clippy::let_and_return, clippy::needless_borrow, clippy::vec_init_then_push)]");
        self.line("");
        self.line("mod nokyma_rt;");
        self.line("use nokyma_rt::*;");
        self.line("use std::collections::BTreeMap;");
        self.line("");

        self.emit_required_builtin_types();

        for decl in &program.declarations {
            match &decl.node {
                TopLevelDecl::Struct(s) => self.emit_struct(s),
                TopLevelDecl::Type(t) => self.emit_type(t),
                _ => {}
            }
        }

        let mut has_main = false;
        let mut main_has_params = false;
        let mut main_returns_unit = true;

        // Collect all user/impl functions from the shared Perceus-annotated IR module.
        // Skip synthetic `__nokyma_test_*` and untyped lifted `__lambda_*` helpers.
        for ir_fn in &self.ir_module.functions {
            if ir_fn.name.starts_with("__nokyma_test_") || ir_fn.name.starts_with("__lambda_") {
                continue;
            }
            if ir_fn.name == "main" {
                has_main = true;
                main_has_params = !ir_fn.params.is_empty();
                main_returns_unit = matches!(ir_fn.return_type, IrType::Unit);
            }
            self.emit_ir_function(ir_fn);
        }

        if has_main && !main_has_params {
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
            TypeExpr::Simple {
                qualifier,
                name,
                generics,
            } => {
                let mapped = match name.as_str() {
                    "Int" => "i64".to_string(),
                    "Float" => "f64".to_string(),
                    "Bool" => "bool".to_string(),
                    "String" => "String".to_string(),
                    "Unit" => "()".to_string(),
                    "Money" => "NkMoney".to_string(),
                    "Tensor" => "NkTensor".to_string(),
                    "List" => {
                        let inner = generics
                            .first()
                            .map(|g| self.emit_type_expr(g))
                            .unwrap_or_else(|| "i64".into());
                        return wrap_borrow(format!("Vec<{inner}>"), qualifier.as_ref());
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
                        return wrap_borrow(format!("BTreeMap<{k}, {v}>"), qualifier.as_ref());
                    }
                    other => other.to_string(),
                };
                let full = if generics.is_empty() {
                    mapped
                } else {
                    let gs: Vec<String> = generics.iter().map(|g| self.emit_type_expr(g)).collect();
                    format!("{mapped}<{}>", gs.join(", "))
                };
                wrap_borrow(full, qualifier.as_ref())
            }
            TypeExpr::Channel(inner) => format!("NkChannel<{}>", self.emit_type_expr(inner)),
            TypeExpr::Fn { params, ret } => {
                let ps: Vec<String> = params.iter().map(|p| self.emit_type_expr(p)).collect();
                format!("fn({}) -> {}", ps.join(", "), self.emit_type_expr(ret))
            }
            TypeExpr::Sum(_) | TypeExpr::Product(_) => "()".into(),
        }
    }

    fn emit_ir_type(&self, ty: &IrType) -> String {
        match ty {
            IrType::Unit => "()".into(),
            IrType::Unique(inner) => self.emit_ir_type(inner),
            IrType::Borrow(inner) => format!("&{}", self.emit_ir_type(inner)),
            IrType::BorrowMut(inner) => format!("&mut {}", self.emit_ir_type(inner)),
            IrType::Named(name) => match name.as_str() {
                "Int" => "i64".into(),
                "Float" => "f64".into(),
                "Bool" => "bool".into(),
                "String" => "String".into(),
                "Money" => "NkMoney".into(),
                "Tensor" => "NkTensor".into(),
                other => other.to_string(),
            },
        }
    }

    fn emit_struct(&mut self, s: &StructDecl) {
        let is_linear = self.linear_type_names.contains(&s.name);
        if is_linear {
            self.line("#[derive(Debug, PartialEq)]");
        } else {
            self.line("#[derive(Debug, Clone, PartialEq)]");
        }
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

    /// Emit predeclared ADTs that must be available in `main.rs`.
    /// `ErrorKind` and `DriverError` live solely in `nokyma_rt` (re-exported via `use nokyma_rt::*;`)
    /// so user declarations still shadow them cleanly without duplicate definitions.
    fn emit_required_builtin_types(&mut self) {
        let generic_params: HashMap<String, Vec<String>> = crate::stdlib::builtin_enum_generics()
            .into_iter()
            .map(|(name, params)| (name.to_string(), params))
            .collect();

        for (name, variants) in crate::stdlib::builtin_enums() {
            if !matches!(
                name,
                "Result" | "Option" | "ChannelSendOutcome" | "ChannelRecvOutcome"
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
            if name == "Result" {
                self.line("impl<T> NkErrContext for Result<T, String> {");
                self.line("    fn nk_with_context(self, ctx: String) -> Self {");
                self.line("        match self { Result::Err(e) => Result::Err(format!(\"{ctx}: {e}\")), ok => ok }");
                self.line("    }");
                self.line("}");
                self.line("impl<T> NkErrContext for Result<T, DriverError> {");
                self.line("    fn nk_with_context(self, ctx: String) -> Self {");
                self.line("        match self { Result::Err(DriverError::Failure(k, d)) => Result::Err(DriverError::Failure(k, format!(\"{ctx}: {d}\"))), ok => ok }");
                self.line("    }");
                self.line("}");
            }
            self.line("");
        }
    }

    fn emit_type(&mut self, td: &TypeDecl) {
        match &td.type_expr {
            TypeExpr::Sum(variants) => {
                let is_linear = self.linear_type_names.contains(&td.name);
                if is_linear {
                    self.line("#[derive(Debug, PartialEq)]");
                } else {
                    self.line("#[derive(Debug, Clone, PartialEq)]");
                }
                let gens = if td.generics.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", td.generics.join(", "))
                };
                self.line(&format!("pub enum {}{} {{", td.name, gens));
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
                let has_string_err = variants.iter().any(|v| {
                    v.name == "Err"
                        && v.parameters.len() == 1
                        && matches!(&v.parameters[0], TypeExpr::Simple { name, .. } if name == "String")
                });
                if has_string_err && td.generics.is_empty() {
                    self.line(&format!("impl NkErrContext for {} {{", td.name));
                    self.line("    fn nk_with_context(self, ctx: String) -> Self {");
                    self.line(&format!(
                        "        match self {{ {}::Err(e) => {}::Err(format!(\"{{ctx}}: {{e}}\")), other => other }}",
                        td.name, td.name
                    ));
                    self.line("    }");
                    self.line("}");
                }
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

    fn emit_ir_function(&mut self, ir_fn: &IrFunction) {
        let rust_name = if ir_fn.name == "main" {
            "nokyma_main".to_string()
        } else {
            ir_fn.name.clone()
        };

        let (gens, params_str, ret_str) = if let Some(ast_fn) = self.ast_fns.get(&ir_fn.name) {
            let g = if ast_fn.generics.is_empty() {
                String::new()
            } else {
                format!("<{}>", ast_fn.generics.join(", "))
            };
            let ps: Vec<String> = ast_fn
                .params
                .iter()
                .map(|p| self.emit_ast_param(p))
                .collect();
            let r = ast_fn
                .return_type
                .as_ref()
                .map(|rt| self.emit_type_expr(rt))
                .unwrap_or_else(|| "()".into());
            (g, ps.join(", "), r)
        } else if let Some(ast_task) = self.ast_tasks.get(&ir_fn.name) {
            let ps: Vec<String> = ast_task
                .params
                .iter()
                .map(|p| self.emit_ast_param(p))
                .collect();
            (String::new(), ps.join(", "), "()".into())
        } else {
            let ps: Vec<String> = ir_fn
                .params
                .iter()
                .map(|p| format!("{}: {}", rust_var_ident(&p.name), self.emit_ir_type(&p.ty)))
                .collect();
            (
                String::new(),
                ps.join(", "),
                self.emit_ir_type(&ir_fn.return_type),
            )
        };

        let sig_ret = if ret_str == "()" {
            String::new()
        } else {
            format!(" -> {ret_str}")
        };

        // Reset per-function ownership/borrow/mutability state from Perceus IR.
        self.current_borrowed.clear();
        self.current_linear_locals.clear();
        self.current_mutable_locals.clear();
        self.current_moved_locals.clear();
        self.current_fn_returns_scalar = matches!(ret_str.as_str(), "i64" | "f64" | "bool");

        for p in &ir_fn.params {
            if let Some(mode @ (LinearQualifier::Borrow | LinearQualifier::MutableBorrow)) =
                param_mode(p)
            {
                self.current_borrowed
                    .insert(p.name.clone(), (mode, is_scalar_ir_type(&p.ty)));
            }
            if is_linear_ir_type(&p.ty, &self.linear_type_names)
                || matches!(p.qualifier, Some(LinearQualifier::Unique))
            {
                self.current_linear_locals.insert(p.name.clone());
            }
        }
        if let Some(let_map) = self.fn_let_types.get(&ir_fn.name) {
            for (var, ty_str) in let_map {
                if self.is_linear_rust_type(ty_str) {
                    self.current_linear_locals.insert(var.clone());
                }
            }
        }
        self.scan_mut_and_linear_stmts(&ir_fn.body);

        self.line(&format!(
            "pub fn {}{}({}){} {{",
            rust_name, gens, params_str, sig_ret
        ));
        self.indent += 1;
        let let_types = self
            .fn_let_types
            .get(&ir_fn.name)
            .cloned()
            .unwrap_or_default();
        self.emit_ir_stmts(&ir_fn.body, &let_types, false);
        self.indent -= 1;
        self.line("}");
        self.line("");
    }

    fn emit_ast_param(&self, p: &Param) -> String {
        let base_ty = self.emit_type_expr(&p.type_expr);
        let already_ref = base_ty.starts_with('&');
        let final_ty = if already_ref {
            base_ty
        } else {
            wrap_borrow(base_ty, p.qualifier.as_ref())
        };
        format!("{}: {}", rust_var_ident(&p.name), final_ty)
    }

    fn is_linear_rust_type(&self, ty_str: &str) -> bool {
        if ty_str.starts_with('&') {
            return false;
        }
        self.linear_type_names.iter().any(|name| {
            ty_str == name
                || ty_str.contains(&format!("<{name}"))
                || ty_str.contains(&format!(", {name}"))
        })
    }

    fn scan_mut_and_linear_stmts(&mut self, stmts: &[IrStmt]) {
        for stmt in stmts {
            match stmt {
                IrStmt::Let { name, value } => {
                    if self.expr_produces_linear(value) {
                        self.current_linear_locals.insert(name.clone());
                    }
                    self.scan_mut_and_linear_expr(value);
                }
                IrStmt::Assign { target, value } | IrStmt::ListPush { target, value } => {
                    self.current_mutable_locals.insert(target.clone());
                    self.scan_mut_and_linear_expr(value);
                }
                IrStmt::While { condition, body } => {
                    self.scan_mut_and_linear_expr(condition);
                    self.scan_mut_and_linear_stmts(body);
                }
                IrStmt::Assert { condition, .. }
                | IrStmt::Expr(condition)
                | IrStmt::Spawn(condition) => {
                    self.scan_mut_and_linear_expr(condition);
                }
                IrStmt::Return(Some(e)) => self.scan_mut_and_linear_expr(e),
                IrStmt::Sync(body) => self.scan_mut_and_linear_stmts(body),
                IrStmt::Break
                | IrStmt::Continue
                | IrStmt::Return(None)
                | IrStmt::Dup(_)
                | IrStmt::Drop(_) => {}
            }
        }
    }

    fn scan_mut_and_linear_expr(&mut self, expr: &IrExpr) {
        match expr {
            IrExpr::Call { callee, args } => {
                if let IrExpr::Var(fn_name) | IrExpr::Move(fn_name) = callee.as_ref()
                    && let Some(modes) = self.fn_param_modes.get(fn_name).cloned()
                {
                    for (arg, mode) in args.iter().zip(modes.iter()) {
                        if matches!(mode, Some(LinearQualifier::MutableBorrow))
                            && let IrExpr::Var(v) | IrExpr::Move(v) = arg
                        {
                            self.current_mutable_locals.insert(v.clone());
                        }
                    }
                }
                self.scan_mut_and_linear_expr(callee);
                for a in args {
                    self.scan_mut_and_linear_expr(a);
                }
            }
            IrExpr::FieldAccess { base, .. } | IrExpr::Unary { operand: base, .. } => {
                self.scan_mut_and_linear_expr(base);
            }
            IrExpr::Binary { left, right, .. }
            | IrExpr::Index {
                base: left,
                index: right,
            } => {
                self.scan_mut_and_linear_expr(left);
                self.scan_mut_and_linear_expr(right);
            }
            IrExpr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.scan_mut_and_linear_expr(condition);
                self.scan_mut_and_linear_stmts(then_branch);
                if let Some(eb) = else_branch {
                    self.scan_mut_and_linear_stmts(eb);
                }
            }
            IrExpr::Match { target, arms } => {
                self.scan_mut_and_linear_expr(target);
                for arm in arms {
                    self.scan_mut_and_linear_stmts(&arm.body);
                }
            }
            IrExpr::Block(body) => self.scan_mut_and_linear_stmts(body),
            IrExpr::StructInit { fields, .. } => {
                for (_, v) in fields {
                    self.scan_mut_and_linear_expr(v);
                }
            }
            IrExpr::ListLiteral(items) | IrExpr::EnumInit { args: items, .. } => {
                for item in items {
                    self.scan_mut_and_linear_expr(item);
                }
            }
            IrExpr::Literal(_) | IrExpr::Var(_) | IrExpr::Move(_) | IrExpr::Closure { .. } => {}
        }
    }

    fn expr_produces_linear(&self, expr: &IrExpr) -> bool {
        match expr {
            IrExpr::Move(v) | IrExpr::Var(v) => self.current_linear_locals.contains(v),
            IrExpr::EnumInit {
                enum_name, args, ..
            } => {
                self.linear_type_names.contains(enum_name)
                    || args.iter().any(|a| self.expr_produces_linear(a))
            }
            IrExpr::StructInit { name, fields } => {
                self.linear_type_names.contains(name)
                    || fields.iter().any(|(_, v)| self.expr_produces_linear(v))
            }
            _ => false,
        }
    }

    fn emit_ir_stmts(
        &mut self,
        stmts: &[IrStmt],
        let_types: &HashMap<String, String>,
        is_expr_block: bool,
    ) {
        let len = stmts.len();
        for (i, stmt) in stmts.iter().enumerate() {
            let is_last = i + 1 == len;
            if is_expr_block
                && is_last
                && let IrStmt::Expr(e) = stmt
            {
                let s = self.emit_ir_expr(e, false);
                self.line(&s);
                continue;
            }
            self.emit_ir_stmt(stmt, let_types);
        }
    }

    fn emit_ir_stmt(&mut self, stmt: &IrStmt, let_types: &HashMap<String, String>) {
        match stmt {
            IrStmt::Let { name, value } => {
                let mut_kw = if self.current_mutable_locals.contains(name) {
                    "mut "
                } else {
                    ""
                };
                let ty_ann = let_types
                    .get(name)
                    .map(|t| format!(": {t}"))
                    .unwrap_or_default();
                let val = self.emit_ir_expr(value, false);
                let ident = rust_var_ident(name);
                self.line(&format!("let {mut_kw}{ident}{ty_ann} = {val};"));
            }
            IrStmt::Assert { condition, message } => {
                let cond = self.emit_ir_expr(condition, true);
                self.line(&format!("assert!({cond}, {:?});", message));
            }
            IrStmt::Assign { target, value } => {
                let val = self.emit_ir_expr(value, false);
                let ident = rust_var_ident(target);
                self.line(&format!("{ident} = {val};"));
            }
            IrStmt::ListPush { target, value } => {
                let val = self.emit_ir_expr(value, false);
                let ident = rust_var_ident(target);
                self.line(&format!("{ident}.push({val});"));
            }
            IrStmt::While { condition, body } => {
                let cond = self.emit_ir_expr(condition, true);
                self.line(&format!("while {cond} {{"));
                self.indent += 1;
                self.emit_ir_stmts(body, let_types, false);
                self.indent -= 1;
                self.line("}");
            }
            IrStmt::Break => self.line("break;"),
            IrStmt::Continue => self.line("continue;"),
            IrStmt::Dup(_) => {
                // Handled at `IrExpr::Var` use site (matching `c_emit.rs`).
            }
            IrStmt::Drop(var) => {
                // Only emit explicit `drop(var);` for owned non-borrowed linear values
                // not already moved on this path; Rust handles non-linear/Copy drops natively.
                if self.current_linear_locals.contains(var)
                    && !self.current_borrowed.contains_key(var)
                    && !self.current_moved_locals.contains(var)
                {
                    self.current_moved_locals.insert(var.clone());
                    let ident = rust_var_ident(var);
                    self.line(&format!("drop({ident});"));
                }
            }
            IrStmt::Return(Some(e)) => {
                let v = self.emit_ir_expr(e, self.current_fn_returns_scalar);
                self.line(&format!("return {v};"));
            }
            IrStmt::Return(None) => self.line("return;"),
            IrStmt::Sync(body) => {
                self.line("std::thread::scope(|__nk_scope| {");
                let prev = self.in_sync_scope;
                self.in_sync_scope = true;
                self.indent += 1;
                self.emit_ir_stmts(body, let_types, false);
                self.indent -= 1;
                self.in_sync_scope = prev;
                self.line("});");
            }
            IrStmt::Spawn(expr) => {
                if let IrExpr::Call { callee, args } = expr {
                    let fn_name = self.emit_ir_expr_bare(callee);
                    let mut bindings = Vec::new();
                    let mut arg_names = Vec::new();
                    for (idx, a) in args.iter().enumerate() {
                        let tmp = format!("__sp_arg_{idx}");
                        let val = match a {
                            IrExpr::Move(v) => {
                                if self.current_linear_locals.contains(v) {
                                    self.current_moved_locals.insert(v.clone());
                                }
                                rust_var_ident(v)
                            }
                            other => self.emit_ir_expr(other, false),
                        };
                        bindings.push(format!("let {tmp} = {val};"));
                        arg_names.push(tmp);
                    }
                    self.line("{");
                    self.indent += 1;
                    for b in bindings {
                        self.line(&b);
                    }
                    if self.in_sync_scope {
                        self.line(&format!(
                            "__nk_scope.spawn(move || {{ {}({}); }});",
                            fn_name,
                            arg_names.join(", ")
                        ));
                    } else {
                        self.line(&format!(
                            "std::thread::spawn(move || {{ {}({}); }});",
                            fn_name,
                            arg_names.join(", ")
                        ));
                    }
                    self.indent -= 1;
                    self.line("}");
                } else {
                    let e = self.emit_ir_expr(expr, false);
                    self.line(&format!("std::thread::spawn(move || {{ let _ = {e}; }});"));
                }
            }
            IrStmt::Expr(IrExpr::Match { target, arms }) => {
                let saved_moved = self.current_moved_locals.clone();
                let t = self.emit_ir_expr(target, true);
                self.line(&format!("match {t} {{"));
                self.indent += 1;
                for arm in arms {
                    self.current_moved_locals = saved_moved.clone();
                    let pat = self.emit_ir_pattern(&arm.pattern);
                    let arm_body = self.capture_block(&arm.body, false);
                    self.line(&format!("{pat} => {{"));
                    self.out.push_str(&arm_body);
                    self.line("},");
                }
                self.current_moved_locals = saved_moved;
                self.indent -= 1;
                self.line("}");
            }
            IrStmt::Expr(IrExpr::Var(v) | IrExpr::Move(v)) => {
                let ident = rust_var_ident(v);
                self.line(&format!("let _ = {ident};"));
            }
            IrStmt::Expr(e) => {
                let s = self.emit_ir_expr(e, false);
                self.line(&format!("{s};"));
            }
        }
    }

    fn emit_ir_expr_bare(&mut self, expr: &IrExpr) -> String {
        match expr {
            IrExpr::Var(v) | IrExpr::Move(v) => rust_var_ident(v),
            other => self.emit_ir_expr(other, false),
        }
    }

    fn emit_ir_expr(&mut self, expr: &IrExpr, deref_scalar: bool) -> String {
        match expr {
            IrExpr::Literal(lit) => match lit {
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
            IrExpr::Move(v) => {
                let ident = rust_var_ident(v);
                if self.current_linear_locals.contains(v) {
                    self.current_moved_locals.insert(v.clone());
                }
                if deref_scalar
                    && self
                        .current_borrowed
                        .get(v)
                        .is_some_and(|(_, is_sc)| *is_sc)
                {
                    format!("(*{ident})")
                } else {
                    ident
                }
            }
            IrExpr::Var(v) => {
                let ident = rust_var_ident(v);
                if let Some((_, is_scalar)) = self.current_borrowed.get(v) {
                    if deref_scalar && *is_scalar {
                        format!("(*{ident})")
                    } else {
                        ident
                    }
                } else if self.current_linear_locals.contains(v) {
                    // Never clone linear (`unique`) values.
                    self.current_moved_locals.insert(v.clone());
                    ident
                } else {
                    format!("{ident}.clone()")
                }
            }
            IrExpr::FieldAccess { base, field } => {
                let b = self.emit_ir_expr_bare(base);
                if field == "length" {
                    match base.as_ref() {
                        IrExpr::Var(v) | IrExpr::Move(v)
                            if self.current_linear_locals.contains(v) =>
                        {
                            format!("{b}.length")
                        }
                        _ => format!("({b}.len() as i64)"),
                    }
                } else {
                    format!("{b}.{field}.clone()")
                }
            }
            IrExpr::ListLiteral(items) => {
                let xs: Vec<String> = items.iter().map(|e| self.emit_ir_expr(e, false)).collect();
                format!("vec![{}]", xs.join(", "))
            }
            IrExpr::Index { base, index } => {
                let b = self.emit_ir_expr_bare(base);
                let i = self.emit_ir_expr(index, true);
                format!("{b}[({i}) as usize].clone()")
            }
            IrExpr::StructInit { name, fields } => {
                let fs: Vec<String> = fields
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", self.emit_ir_expr(v, false)))
                    .collect();
                format!("{name} {{ {} }}", fs.join(", "))
            }
            IrExpr::EnumInit {
                enum_name,
                variant,
                args,
            } => {
                if args.is_empty() {
                    format!("{enum_name}::{variant}")
                } else {
                    let xs: Vec<String> =
                        args.iter().map(|a| self.emit_ir_expr(a, false)).collect();
                    format!("{enum_name}::{variant}({})", xs.join(", "))
                }
            }
            IrExpr::Call { callee, args } => self.emit_ir_call(callee, args),
            IrExpr::Binary { op, left, right } => {
                let l = self.emit_ir_expr(left, true);
                let r = self.emit_ir_expr(right, true);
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
            IrExpr::Unary { op, operand } => {
                let o = self.emit_ir_expr(operand, true);
                match op {
                    UnaryOp::Not => format!("(!{o})"),
                    UnaryOp::Neg => format!("(-{o})"),
                }
            }
            IrExpr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let cond = self.emit_ir_expr(condition, true);
                let then_body = self.capture_block(then_branch, true);
                if let Some(eb) = else_branch {
                    let else_body = self.capture_block(eb, true);
                    if else_body.trim().is_empty() {
                        format!("if {cond} {{\n{then_body}}}")
                    } else {
                        format!("if {cond} {{\n{then_body}}} else {{\n{else_body}}}")
                    }
                } else {
                    format!("if {cond} {{\n{then_body}}}")
                }
            }
            IrExpr::Match { target, arms } => {
                let saved_moved = self.current_moved_locals.clone();
                let t = self.emit_ir_expr(target, true);
                let mut s = format!("match {t} {{\n");
                for arm in arms {
                    self.current_moved_locals = saved_moved.clone();
                    let pat = self.emit_ir_pattern(&arm.pattern);
                    let arm_body = self.capture_block(&arm.body, true);
                    s.push_str(&format!("        {pat} => {{\n{arm_body}        }},\n"));
                }
                self.current_moved_locals = saved_moved;
                s.push_str("    }");
                s
            }
            IrExpr::Block(body) => {
                let rendered = self.capture_block(body, true);
                format!("{{\n{rendered}}}")
            }
            IrExpr::Closure { fn_name, .. } => fn_name.clone(),
        }
    }

    fn capture_block(&mut self, stmts: &[IrStmt], is_expr_block: bool) -> String {
        let mut out_saved = std::mem::take(&mut self.out);
        let indent_saved = self.indent;
        self.indent += 1;
        let let_types = HashMap::new();
        self.emit_ir_stmts(stmts, &let_types, is_expr_block);
        let captured = std::mem::replace(&mut self.out, std::mem::take(&mut out_saved));
        self.indent = indent_saved;
        captured
    }

    fn emit_ir_pattern(&self, pat: &IrPattern) -> String {
        match pat {
            IrPattern::Wildcard => "_".into(),
            IrPattern::Variable(v) => rust_var_ident(v),
            IrPattern::Literal(l) => match l {
                Literal::Int(n) => format!("{n}_i64"),
                Literal::Float(f) => format!("{f}_f64"),
                Literal::Bool(b) => b.to_string(),
                Literal::String(s) => format!("{s:?}"),
            },
            IrPattern::Variant {
                enum_name,
                variant,
                subpatterns,
            } => {
                let resolved_enum = enum_name
                    .as_deref()
                    .or_else(|| self.variant_to_enum.get(variant).map(String::as_str));
                let prefix = match resolved_enum {
                    Some(en) => format!("{en}::{variant}"),
                    None => variant.clone(),
                };
                if subpatterns.is_empty() {
                    prefix
                } else {
                    let subs: Vec<String> = subpatterns
                        .iter()
                        .map(|p| self.emit_ir_pattern(p))
                        .collect();
                    format!("{prefix}({})", subs.join(", "))
                }
            }
        }
    }

    fn emit_ir_call(&mut self, callee: &IrExpr, args: &[IrExpr]) -> String {
        if let IrExpr::Var(name) | IrExpr::Move(name) = callee {
            let modes = self.fn_param_modes.get(name).cloned();
            let scalars = self.fn_param_scalar.get(name).cloned();
            let mut xs = Vec::with_capacity(args.len());
            for (idx, a) in args.iter().enumerate() {
                let mode = modes.as_ref().and_then(|m| m.get(idx)).cloned().flatten();
                let is_sc = scalars
                    .as_ref()
                    .and_then(|s| s.get(idx))
                    .copied()
                    .unwrap_or(false);
                let rendered = match mode {
                    Some(LinearQualifier::Borrow) => match a {
                        IrExpr::Var(v) | IrExpr::Move(v) => {
                            let ident = rust_var_ident(v);
                            match self.current_borrowed.get(v) {
                                Some((LinearQualifier::Borrow, _)) => ident,
                                Some((LinearQualifier::MutableBorrow, _)) => format!("&*{ident}"),
                                _ => format!("&{ident}"),
                            }
                        }
                        other => {
                            let inner = self.emit_ir_expr(other, false);
                            format!("&({inner})")
                        }
                    },
                    Some(LinearQualifier::MutableBorrow) => match a {
                        IrExpr::Var(v) | IrExpr::Move(v) => {
                            let ident = rust_var_ident(v);
                            match self.current_borrowed.get(v) {
                                Some((LinearQualifier::MutableBorrow, _)) => ident,
                                _ => format!("&mut {ident}"),
                            }
                        }
                        other => {
                            let inner = self.emit_ir_expr(other, false);
                            format!("&mut {{ {inner} }}")
                        }
                    },
                    _ => self.emit_ir_expr(a, is_sc),
                };
                xs.push(rendered);
            }
            let mapped = match name.as_str() {
                "print" => "nk_print",
                "assert" => "nk_assert",
                "to_string" => "nk_to_string",
                "to_int" => "nk_to_int",
                "to_float" => "nk_to_float",
                "str_trim" => "nk_str_trim",
                "str_split" => "nk_str_split",
                "str_starts_with" => "nk_str_starts_with",
                "str_ends_with" => "nk_str_ends_with",
                "str_contains" => "nk_str_contains",
                "str_index_of" => "nk_str_index_of",
                "str_slice" => "nk_str_slice",
                "str_to_upper" => "nk_str_to_upper",
                "str_to_lower" => "nk_str_to_lower",
                "str_replace" => "nk_str_replace",
                "str_join" => "nk_str_join",
                "str_repeat" => "nk_str_repeat",
                "str_is_email" => "nk_str_is_email",
                "str_is_uuid" => "nk_str_is_uuid",
                "abs" => "nk_abs",
                "min" => "nk_min",
                "max" => "nk_max",
                "clamp" => "nk_clamp",
                "int_pow" => "nk_int_pow",
                "list_reverse" => "nk_list_reverse",
                "list_range" => "nk_list_range",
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
        let c = self.emit_ir_expr(callee, false);
        let xs: Vec<String> = args.iter().map(|a| self.emit_ir_expr(a, false)).collect();
        format!("{c}({})", xs.join(", "))
    }
}

fn rust_var_ident(name: &str) -> String {
    if name == "self" {
        "__nk_self".to_string()
    } else {
        name.to_string()
    }
}

fn wrap_borrow(base: String, qualifier: Option<&LinearQualifier>) -> String {
    match qualifier {
        Some(LinearQualifier::Borrow) => format!("&{base}"),
        Some(LinearQualifier::MutableBorrow) => format!("&mut {base}"),
        Some(LinearQualifier::Unique) | None => base,
    }
}

fn param_mode(p: &IrParam) -> Option<LinearQualifier> {
    match (&p.qualifier, &p.ty) {
        (Some(LinearQualifier::MutableBorrow), _) | (_, IrType::BorrowMut(_)) => {
            Some(LinearQualifier::MutableBorrow)
        }
        (Some(LinearQualifier::Borrow), _) | (_, IrType::Borrow(_)) => {
            Some(LinearQualifier::Borrow)
        }
        (Some(LinearQualifier::Unique), _) | (_, IrType::Unique(_)) => {
            Some(LinearQualifier::Unique)
        }
        _ => None,
    }
}

fn is_scalar_ir_type(ty: &IrType) -> bool {
    match ty {
        IrType::Unique(inner) | IrType::Borrow(inner) | IrType::BorrowMut(inner) => {
            is_scalar_ir_type(inner)
        }
        IrType::Named(n) => matches!(n.as_str(), "Int" | "Float" | "Bool"),
        IrType::Unit => false,
    }
}

fn is_linear_ir_type(ty: &IrType, linear_names: &HashSet<String>) -> bool {
    match ty {
        IrType::Unique(_) => true,
        IrType::Borrow(_) | IrType::BorrowMut(_) | IrType::Unit => false,
        IrType::Named(n) => {
            let base = n.split('[').next().unwrap_or(n);
            linear_names.contains(base)
        }
    }
}

fn type_expr_has_linear_payload(ty: &TypeExpr, linear_names: &HashSet<String>) -> bool {
    match ty {
        TypeExpr::Simple {
            qualifier,
            name,
            generics,
        } => {
            matches!(qualifier, Some(LinearQualifier::Unique))
                || linear_names.contains(name)
                || generics
                    .iter()
                    .any(|g| type_expr_has_linear_payload(g, linear_names))
        }
        TypeExpr::Sum(variants) => variants
            .iter()
            .flat_map(|v| &v.parameters)
            .any(|p| type_expr_has_linear_payload(p, linear_names)),
        TypeExpr::Product(fields) => fields
            .iter()
            .any(|f| type_expr_has_linear_payload(&f.type_expr, linear_names)),
        TypeExpr::Channel(_) | TypeExpr::Fn { .. } => false,
    }
}

fn collect_block_let_types(
    block: &Block,
    out: &mut HashMap<String, String>,
    emitter: &RustEmitter<'_>,
) {
    for stmt in &block.statements {
        match &stmt.node {
            Statement::Let {
                name,
                type_expr: Some(te),
                ..
            } => {
                out.insert(name.clone(), emitter.emit_type_expr(te));
            }
            Statement::While { body, .. } | Statement::Sync(body) => {
                collect_block_let_types(body, out, emitter);
            }
            _ => {}
        }
    }
}

/// Canonical list of stdlib primitives supported by `--emit-rust`.
pub(crate) const RUST_EMIT_STDLIB_NAMES: &[&str] = &[
    "print",
    "assert",
    "to_string",
    "to_int",
    "to_float",
    "str_trim",
    "str_split",
    "str_starts_with",
    "str_ends_with",
    "str_contains",
    "str_index_of",
    "str_slice",
    "str_to_upper",
    "str_to_lower",
    "str_replace",
    "str_join",
    "str_repeat",
    "str_is_email",
    "str_is_uuid",
    "abs",
    "min",
    "max",
    "clamp",
    "int_pow",
    "list_reverse",
    "list_range",
    "map_new",
    "map_set",
    "map_get",
    "map_get_or",
    "map_has",
    "map_remove",
    "map_keys",
    "map_len",
    "money_from_minor",
    "money_minor",
    "money_currency",
    "money_add",
    "money_sub",
    "money_format",
    "val_new",
    "val_check",
    "val_is_ok",
    "val_errors_json_i18n",
    "channel_bounded",
    "send",
    "recv",
    "err_context",
];

/// Emits clean, ownership-faithful Rust source code from a [`Program`] and its shared
/// Perceus-transformed [`IrModule`] (#150).
pub fn emit_rust_source_with_ir(program: &Program, ir_module: &IrModule) -> Result<String, String> {
    super::compat::check_backend_compatibility(super::compat::BackendTarget::RustEmit, ir_module)
        .map_err(|e| e.message)?;
    let mut emitter = RustEmitter::new(program, ir_module);
    emitter.emit_program(program);
    Ok(emitter.out)
}

/// Emits clean, ownership-faithful Rust source code by lowering `program` through the shared
/// `LoweringContext` and `PerceusPass` pipeline (#150).
pub fn emit_rust_source(program: &Program) -> Result<String, String> {
    let mut ir_module = LoweringContext::new().lower_program(program);
    PerceusPass::transform_module(&mut ir_module);
    emit_rust_source_with_ir(program, &ir_module)
}

/// Emits a complete, zero-dependency Cargo project using a pre-lowered Perceus [`IrModule`].
pub fn emit_rust_cargo_project_with_ir(
    program: &Program,
    ir_module: &IrModule,
    project_name: &str,
    out_dir: &Path,
) -> Result<RustEmitReport, String> {
    let main_rs = emit_rust_source_with_ir(program, ir_module)?;
    write_cargo_project(&main_rs, project_name, out_dir)
}

/// Emits a complete, zero-dependency Cargo project (`Cargo.toml`, `src/nokyma_rt.rs`, `src/main.rs`)
/// ready for `cargo build`, `cargo test`, and `cargo clippy -- -D warnings`.
pub fn emit_rust_cargo_project(
    program: &Program,
    project_name: &str,
    out_dir: &Path,
) -> Result<RustEmitReport, String> {
    let main_rs = emit_rust_source(program)?;
    write_cargo_project(&main_rs, project_name, out_dir)
}

fn write_cargo_project(
    main_rs: &str,
    project_name: &str,
    out_dir: &Path,
) -> Result<RustEmitReport, String> {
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
    fs::write(&main_rs_path, main_rs).map_err(|e| format!("Failed to write src/main.rs: {}", e))?;

    Ok(RustEmitReport {
        project_dir: out_dir.to_path_buf(),
        main_rs_path,
        rust_bytes: main_rs.len(),
    })
}
