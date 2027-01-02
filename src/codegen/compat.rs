//! Single-source-of-truth backend compatibility matrix & compile-time rejection (`#94`, `#218`).
//!
//! Eliminates silent backend surprises by verifying IR features and stdlib primitives
//! across all 4 active backends (`bytecode_vm`, `c_aot`, `rust_emit`, `wasm`) before codegen,
//! emitting stable `NK2601` (unsupported feature) / `NK2602` (unsupported primitive) errors.
//! The legacy tree-walking `ir_vm` backend was retired in Phase 46 (`#218`) and unified into `bytecode_vm`.

use super::c_emit::supported_aot_primitives;
use super::rust_emit::RUST_EMIT_STDLIB_NAMES;
use crate::ir::{IrExpr, IrModule, IrStmt};
use nokyma_json::escape_json_str;
use std::collections::{BTreeSet, HashSet};

const WASM_STDLIB_NAMES: &[&str] = &[
    "assert",
    "len",
    "str_len",
    "list_len",
    "to_float",
    "to_int",
    "host_log",
    "host_call",
];

/// Target execution or codegen backend supported by `nokymac`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendTarget {
    BytecodeVm,
    CAot,
    RustEmit,
    Wasm,
}

impl BackendTarget {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "vm" | "bytecode" | "bytecode_vm" | "bytecode-vm" | "ir" | "ir_vm" | "ir-vm" => {
                Some(Self::BytecodeVm)
            }
            "aot" | "native" | "c" | "c11" | "c_aot" | "c-aot" => Some(Self::CAot),
            "rust" | "emit-rust" | "rust_emit" | "rust-emit" => Some(Self::RustEmit),
            "wasm" | "wasm32" | "webassembly" => Some(Self::Wasm),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::BytecodeVm => "bytecode_vm",
            Self::CAot => "c_aot",
            Self::RustEmit => "rust_emit",
            Self::Wasm => "wasm",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::BytecodeVm => "Bytecode VM (unified default `nokymac run`)",
            Self::CAot => "Native ISO C11 AOT (`nokymac build --native`)",
            Self::RustEmit => "Shared-IR Rust Emitter (`nokymac build --emit-rust`)",
            Self::Wasm => "Deterministic WebAssembly 1.0 MVP (`nokymac build --target wasm`)",
        }
    }
}

/// Structured rejection error emitted when a program uses a feature or primitive
/// unsupported by the requested backend target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendCompatError {
    pub code: &'static str,
    pub backend: &'static str,
    pub item: String,
    pub message: String,
}

impl BackendCompatError {
    pub fn unsupported_feature(target: BackendTarget, feature: impl Into<String>) -> Self {
        let item = feature.into();
        Self {
            code: "NK2601",
            backend: target.id(),
            message: format!(
                "NK2601: Backend '{}' does not support feature '{}'. Run with 'nokymac run' (Bytecode VM) or inspect 'nokymac backends'.",
                target.id(),
                item
            ),
            item,
        }
    }

    pub fn unsupported_primitive(target: BackendTarget, primitive: impl Into<String>) -> Self {
        let item = primitive.into();
        Self {
            code: "NK2602",
            backend: target.id(),
            message: format!(
                "NK2602: Backend '{}' does not support stdlib primitive '{}'. Run with 'nokymac run' (Bytecode VM) or inspect 'nokymac backends'.",
                target.id(),
                item
            ),
            item,
        }
    }
}

/// Verifies that `module` only uses language features and stdlib primitives supported by `target`.
pub fn check_backend_compatibility(
    target: BackendTarget,
    module: &IrModule,
) -> Result<(), BackendCompatError> {
    if matches!(target, BackendTarget::BytecodeVm) {
        return Ok(());
    }

    let fn_map: std::collections::HashMap<&str, &crate::ir::IrFunction> = module
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f))
        .collect();
    let user_fns: HashSet<&str> = fn_map.keys().copied().collect();
    let allowed_prims = primitives(target);
    // Walk only functions reachable from `main` (when present) so importing `std/*.nk`
    // modules with unused higher-order helpers (e.g. `result_map(r, f)`) never falsely fails.
    let reachable: Vec<&str> = if fn_map.contains_key("main") {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        seen.insert("main");
        queue.push_back("main");
        while let Some(name) = queue.pop_front() {
            if let Some(f) = fn_map.get(name) {
                let mut callees = Vec::new();
                collect_direct_callees(&f.body, &mut callees);
                for c in callees {
                    if fn_map.contains_key(c) && seen.insert(c) {
                        queue.push_back(c);
                    }
                }
            }
        }
        let mut list: Vec<&str> = seen.into_iter().collect();
        list.sort_unstable();
        list
    } else {
        module.functions.iter().map(|f| f.name.as_str()).collect()
    };

    for fname in reachable {
        if target == BackendTarget::RustEmit && fname.starts_with("__lambda_") {
            continue;
        }
        if let Some(func) = fn_map.get(fname) {
            let mut local_vars: HashSet<&str> =
                func.params.iter().map(|p| p.name.as_str()).collect();
            check_stmts(
                target,
                &func.body,
                &user_fns,
                &mut local_vars,
                &allowed_prims,
                &mut Visit::default(),
            )?;
        }
    }

    Ok(())
}

fn collect_direct_callees<'a>(stmts: &'a [IrStmt], out: &mut Vec<&'a str>) {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { value, .. }
            | IrStmt::Assign { value, .. }
            | IrStmt::ListPush { value, .. }
            | IrStmt::Expr(value)
            | IrStmt::Spawn(value) => collect_expr_callees(value, out),
            IrStmt::Assert { condition, .. } => collect_expr_callees(condition, out),
            IrStmt::While { condition, body } => {
                collect_expr_callees(condition, out);
                collect_direct_callees(body, out);
            }
            IrStmt::Return(Some(val)) => collect_expr_callees(val, out),
            IrStmt::Return(None)
            | IrStmt::Break
            | IrStmt::Continue
            | IrStmt::Dup(_)
            | IrStmt::Drop(_) => {}
            IrStmt::Sync(body) => collect_direct_callees(body, out),
        }
    }
}

fn collect_expr_callees<'a>(expr: &'a IrExpr, out: &mut Vec<&'a str>) {
    match expr {
        IrExpr::Literal(_) | IrExpr::Var(_) | IrExpr::Move(_) => {}
        IrExpr::Closure { fn_name, .. } => out.push(fn_name.as_str()),
        IrExpr::FieldAccess { base, .. } | IrExpr::Unary { operand: base, .. } => {
            collect_expr_callees(base, out);
        }
        IrExpr::Call { callee, args } => {
            if let IrExpr::Var(n) = &**callee {
                out.push(n.as_str());
            } else {
                collect_expr_callees(callee, out);
            }
            for a in args {
                collect_expr_callees(a, out);
            }
        }
        IrExpr::Binary { left, right, .. }
        | IrExpr::Index {
            base: left,
            index: right,
        } => {
            collect_expr_callees(left, out);
            collect_expr_callees(right, out);
        }
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expr_callees(condition, out);
            collect_direct_callees(then_branch, out);
            if let Some(eb) = else_branch {
                collect_direct_callees(eb, out);
            }
        }
        IrExpr::StructInit { fields, .. } => {
            for (_, v) in fields {
                collect_expr_callees(v, out);
            }
        }
        IrExpr::ListLiteral(items) | IrExpr::EnumInit { args: items, .. } => {
            for item in items {
                collect_expr_callees(item, out);
            }
        }
        IrExpr::Block(stmts) => collect_direct_callees(stmts, out),
        IrExpr::Match { target, arms } => {
            collect_expr_callees(target, out);
            for arm in arms {
                collect_direct_callees(&arm.body, out);
            }
        }
    }
}

mod report;
pub use report::target_report;

fn primitives(target: BackendTarget) -> HashSet<&'static str> {
    match target {
        BackendTarget::CAot => supported_aot_primitives().into_iter().collect(),
        BackendTarget::RustEmit => RUST_EMIT_STDLIB_NAMES.iter().copied().collect(),
        BackendTarget::Wasm => WASM_STDLIB_NAMES.iter().copied().collect(),
        BackendTarget::BytecodeVm => HashSet::new(),
    }
}

#[derive(Default)]
struct Visit {
    collect: bool,
    errors: Vec<BackendCompatError>,
    calls: Vec<String>,
    indirect: Vec<String>,
}

impl Visit {
    fn reject(&mut self, err: BackendCompatError) -> Result<(), BackendCompatError> {
        if !self.collect {
            return Err(err);
        }
        self.errors.push(err);
        Ok(())
    }
}

fn check_stmts<'a>(
    target: BackendTarget,
    stmts: &'a [IrStmt],
    user_fns: &HashSet<&str>,
    local_vars: &mut HashSet<&'a str>,
    allowed_prims: &HashSet<&str>,
    visit: &mut Visit,
) -> Result<(), BackendCompatError> {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { name, value } => {
                check_expr(target, value, user_fns, local_vars, allowed_prims, visit)?;
                local_vars.insert(name.as_str());
            }
            IrStmt::Assign { value, .. } | IrStmt::ListPush { value, .. } | IrStmt::Expr(value) => {
                check_expr(target, value, user_fns, local_vars, allowed_prims, visit)?
            }
            IrStmt::Assert { condition, .. } => {
                check_expr(
                    target,
                    condition,
                    user_fns,
                    local_vars,
                    allowed_prims,
                    visit,
                )?;
            }
            IrStmt::While { condition, body } => {
                check_expr(
                    target,
                    condition,
                    user_fns,
                    local_vars,
                    allowed_prims,
                    visit,
                )?;
                check_stmts(target, body, user_fns, local_vars, allowed_prims, visit)?;
            }
            IrStmt::Return(Some(val)) => {
                check_expr(target, val, user_fns, local_vars, allowed_prims, visit)?;
            }
            IrStmt::Return(None) | IrStmt::Break | IrStmt::Continue => {}
            IrStmt::Sync(body) => {
                check_stmts(target, body, user_fns, local_vars, allowed_prims, visit)?
            }
            IrStmt::Spawn(expr) => {
                let is_direct = match expr {
                    IrExpr::Call { callee, .. } => {
                        matches!(&**callee, IrExpr::Var(n) if user_fns.contains(n.as_str()))
                    }
                    _ => false,
                };
                if !is_direct && target != BackendTarget::BytecodeVm {
                    visit.reject(BackendCompatError::unsupported_feature(
                        target,
                        "indirect spawn target",
                    ))?;
                }
                check_expr(target, expr, user_fns, local_vars, allowed_prims, visit)?;
            }
            IrStmt::Dup(_) | IrStmt::Drop(_) => {}
        }
    }
    Ok(())
}

fn check_expr<'a>(
    target: BackendTarget,
    expr: &'a IrExpr,
    user_fns: &HashSet<&str>,
    local_vars: &mut HashSet<&'a str>,
    allowed_prims: &HashSet<&str>,
    visit: &mut Visit,
) -> Result<(), BackendCompatError> {
    match expr {
        IrExpr::Literal(_) | IrExpr::Var(_) | IrExpr::Move(_) => Ok(()),
        IrExpr::FieldAccess { base, .. } => {
            check_expr(target, base, user_fns, local_vars, allowed_prims, visit)
        }
        IrExpr::Call { callee, args } => {
            for a in args {
                check_expr(target, a, user_fns, local_vars, allowed_prims, visit)?;
            }
            let IrExpr::Var(fname) = &**callee else {
                if visit.collect {
                    visit.indirect.push("indirect function calls".into());
                }
                if visit.collect || target == BackendTarget::CAot {
                    check_expr(target, callee, user_fns, local_vars, allowed_prims, visit)?;
                }
                if target == BackendTarget::CAot || target == BackendTarget::BytecodeVm {
                    return Ok(());
                }
                return visit.reject(BackendCompatError::unsupported_feature(
                    target,
                    "indirect function calls",
                ));
            };
            if local_vars.contains(fname.as_str()) {
                if visit.collect {
                    visit
                        .indirect
                        .push(format!("indirect function call via '{}'", fname));
                }
                if matches!(target, BackendTarget::CAot | BackendTarget::BytecodeVm) {
                    return Ok(());
                }
                return visit.reject(BackendCompatError::unsupported_feature(
                    target,
                    format!("indirect function call via '{}'", fname),
                ));
            }
            if user_fns.contains(fname.as_str()) {
                if visit.collect {
                    visit.calls.push(fname.clone());
                }
            } else if target != BackendTarget::BytecodeVm && !allowed_prims.contains(fname.as_str())
            {
                return visit.reject(BackendCompatError::unsupported_primitive(target, fname));
            }
            Ok(())
        }
        IrExpr::Binary { left, right, .. } => {
            check_expr(target, left, user_fns, local_vars, allowed_prims, visit)?;
            check_expr(target, right, user_fns, local_vars, allowed_prims, visit)
        }
        IrExpr::Unary { operand, .. } => {
            check_expr(target, operand, user_fns, local_vars, allowed_prims, visit)
        }
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            check_expr(
                target,
                condition,
                user_fns,
                local_vars,
                allowed_prims,
                visit,
            )?;
            check_stmts(
                target,
                then_branch,
                user_fns,
                local_vars,
                allowed_prims,
                visit,
            )?;
            if let Some(eb) = else_branch {
                check_stmts(target, eb, user_fns, local_vars, allowed_prims, visit)?;
            }
            Ok(())
        }
        IrExpr::StructInit { fields, .. } => {
            for (_, v) in fields {
                check_expr(target, v, user_fns, local_vars, allowed_prims, visit)?;
            }
            Ok(())
        }
        IrExpr::ListLiteral(items) => {
            for item in items {
                check_expr(target, item, user_fns, local_vars, allowed_prims, visit)?;
            }
            Ok(())
        }
        IrExpr::Index { base, index } => {
            check_expr(target, base, user_fns, local_vars, allowed_prims, visit)?;
            check_expr(target, index, user_fns, local_vars, allowed_prims, visit)
        }
        IrExpr::EnumInit { args, .. } => {
            for a in args {
                check_expr(target, a, user_fns, local_vars, allowed_prims, visit)?;
            }
            Ok(())
        }
        IrExpr::Block(stmts) => {
            check_stmts(target, stmts, user_fns, local_vars, allowed_prims, visit)
        }
        IrExpr::Match { target: tgt, arms } => {
            check_expr(target, tgt, user_fns, local_vars, allowed_prims, visit)?;
            for arm in arms {
                check_stmts(
                    target,
                    &arm.body,
                    user_fns,
                    local_vars,
                    allowed_prims,
                    visit,
                )?;
            }
            Ok(())
        }
        IrExpr::Closure { fn_name, .. } => {
            if visit.collect {
                visit.calls.push(fn_name.clone());
            }
            if matches!(target, BackendTarget::CAot | BackendTarget::BytecodeVm) {
                Ok(())
            } else {
                visit.reject(BackendCompatError::unsupported_feature(
                    target,
                    format!("first-class closures ({})", fn_name),
                ))
            }
        }
    }
}

struct FeatureRow {
    feature: &'static str,
    bytecode_vm: bool,
    c_aot: bool,
    rust_emit: bool,
    wasm: bool,
}

const FEATURE_MATRIX: &[FeatureRow] = &[
    FeatureRow {
        feature: "scalars_control_flow_recursion",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: true,
        wasm: true,
    },
    FeatureRow {
        feature: "structs_interfaces_generic_adts",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: true,
        wasm: true,
    },
    FeatureRow {
        feature: "option_result_try_operator",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: true,
        wasm: true,
    },
    FeatureRow {
        feature: "ownership_borrow_borrow_mut_perceus",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: true,
        wasm: true,
    },
    FeatureRow {
        feature: "contracts_requires_ensures_where",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: true,
        wasm: true,
    },
    FeatureRow {
        feature: "maps_lists_strings",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: true,
        wasm: true,
    },
    FeatureRow {
        feature: "money_exact_arithmetic",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: true,
        wasm: false,
    },
    FeatureRow {
        feature: "structured_concurrency_sync_spawn",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: true,
        wasm: false,
    },
    FeatureRow {
        feature: "cancelable_channels",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: false,
        wasm: false,
    },
    FeatureRow {
        feature: "zero_copy_json_doc",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: false,
        wasm: false,
    },
    FeatureRow {
        feature: "simd_matrix_kernels",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: false,
        wasm: false,
    },
    FeatureRow {
        feature: "first_class_closures_indirect_calls",
        bytecode_vm: true,
        c_aot: true,
        rust_emit: false,
        wasm: false,
    },
    FeatureRow {
        feature: "enterprise_io_drivers_pg_mongo_http_fs",
        bytecode_vm: true,
        c_aot: false,
        rust_emit: false,
        wasm: false,
    },
];

fn sorted_unique(items: impl IntoIterator<Item = &'static str>) -> Vec<&'static str> {
    let s: BTreeSet<&'static str> = items.into_iter().collect();
    s.into_iter().collect()
}

/// Auto-generates the machine-readable 4-backend compatibility matrix as deterministic JSON.
pub fn render_compatibility_matrix_json() -> String {
    let total_prims = crate::stdlib::all_builtin_names().len();
    let aot_prims = sorted_unique(supported_aot_primitives());
    let rust_prims = sorted_unique(RUST_EMIT_STDLIB_NAMES.iter().copied());
    let wasm_prims = sorted_unique(WASM_STDLIB_NAMES.iter().copied());

    let aot_json: Vec<String> = aot_prims.iter().map(|s| escape_json_str(s)).collect();
    let rust_json: Vec<String> = rust_prims.iter().map(|s| escape_json_str(s)).collect();
    let wasm_json: Vec<String> = wasm_prims.iter().map(|s| escape_json_str(s)).collect();
    let feats_json: Vec<String> = FEATURE_MATRIX
        .iter()
        .map(|r| {
            format!(
                "{{\"feature\":{},\"bytecode_vm\":{},\"c_aot\":{},\"rust_emit\":{},\"wasm\":{}}}",
                escape_json_str(r.feature),
                r.bytecode_vm,
                r.c_aot,
                r.rust_emit,
                r.wasm
            )
        })
        .collect();

    format!(
        "{{\"version\":\"{}\",\"total_stdlib_primitives\":{},\"rejection_codes\":[\"NK2601\",\"NK2602\"],\"retired_backends\":[\"ir_vm\"],\"backends\":[{{\"id\":\"bytecode_vm\",\"primitives_supported\":{},\"full_stdlib\":true}},{{\"id\":\"c_aot\",\"primitives_supported\":{},\"full_stdlib\":false,\"primitives\":[{}]}},{{\"id\":\"rust_emit\",\"primitives_supported\":{},\"full_stdlib\":false,\"primitives\":[{}]}},{{\"id\":\"wasm\",\"primitives_supported\":{},\"full_stdlib\":false,\"primitives\":[{}]}}],\"features\":[{}]}}",
        env!("CARGO_PKG_VERSION"),
        total_prims,
        total_prims,
        aot_prims.len(),
        aot_json.join(","),
        rust_prims.len(),
        rust_json.join(","),
        wasm_prims.len(),
        wasm_json.join(","),
        feats_json.join(","),
    )
}

/// Auto-generates the canonical Markdown compatibility matrix (single source of truth).
pub fn render_compatibility_matrix_markdown() -> String {
    let total_prims = crate::stdlib::all_builtin_names().len();
    let aot_prims = sorted_unique(supported_aot_primitives());
    let rust_prims = sorted_unique(RUST_EMIT_STDLIB_NAMES.iter().copied());
    let wasm_prims = sorted_unique(WASM_STDLIB_NAMES.iter().copied());

    let mut out = String::new();
    out.push_str(&format!(
        "# Nokyma Backend Compatibility Matrix (`v{}` — Auto-Generated)\n\n",
        env!("CARGO_PKG_VERSION")
    ));
    out.push_str(
        "> Generated deterministically by `nokymac backends --markdown` from `src/codegen/compat.rs`.\n",
    );
    out.push_str(
        "> Unsupported features or primitives are rejected explicitly at `check --target <backend>` / `build` time with `NK2601` / `NK2602`.\n",
    );
    out.push_str(
        "> Legacy tree-walking `ir_vm` was retired in Phase 46 (`#218`) and unified into `bytecode_vm`.\n\n",
    );
    out.push_str("## 1. Summary by Backend\n\n");
    out.push_str(
        "| Backend ID | CLI Invocation | Stdlib Primitives Supported | Unsupported Behavior |\n",
    );
    out.push_str("| :--- | :--- | :---: | :--- |\n");
    out.push_str(&format!(
        "| `bytecode_vm` | `nokymac run` (default) | {} / {} (100%) | Full reference surface |\n",
        total_prims, total_prims
    ));
    out.push_str(&format!(
        "| `c_aot` | `nokymac build --native` / `--emit-c` | {} / {} | Rejects with `NK2601` / `NK2602` |\n",
        aot_prims.len(),
        total_prims
    ));
    out.push_str(&format!(
        "| `rust_emit` | `nokymac build --emit-rust` | {} / {} | Rejects with `NK2601` / `NK2602` |\n",
        rust_prims.len(),
        total_prims
    ));
    out.push_str(&format!(
        "| `wasm` | `nokymac build --target wasm` | {} / {} (pure deterministic + linear memory) | Rejects with `NK2601` / `NK2602` |\n\n",
        wasm_prims.len(),
        total_prims
    ));

    out.push_str("## 2. Feature Matrix\n\n");
    out.push_str("| Feature | `bytecode_vm` | `c_aot` | `rust_emit` | `wasm` |\n");
    out.push_str("| :--- | :---: | :---: | :---: | :---: |\n");
    let mark = |b: bool| if b { "Yes" } else { "No (`NK2601`/`NK2602`)" };
    for row in FEATURE_MATRIX {
        out.push_str(&format!(
            "| `{}` | {} | {} | {} | {} |\n",
            row.feature,
            mark(row.bytecode_vm),
            mark(row.c_aot),
            mark(row.rust_emit),
            mark(row.wasm)
        ));
    }

    out.push_str(&format!(
        "\n## 3. `c_aot` Supported Primitives ({})\n\n",
        aot_prims.len()
    ));
    out.push_str(
        &aot_prims
            .iter()
            .map(|p| format!("`{}`", p))
            .collect::<Vec<_>>()
            .join(", "),
    );
    out.push_str(&format!(
        "\n\n## 4. `rust_emit` Supported Primitives ({})\n\n",
        rust_prims.len()
    ));
    out.push_str(
        &rust_prims
            .iter()
            .map(|p| format!("`{}`", p))
            .collect::<Vec<_>>()
            .join(", "),
    );
    out.push('\n');
    out
}
