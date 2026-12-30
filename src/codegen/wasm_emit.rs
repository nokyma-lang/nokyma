//! Deterministic WebAssembly 1.0 MVP binary emitter (`nokymac build --target wasm`, `#182`, `#217`, `#229`, `#230`).
//!
//! Emits standalone `.wasm` binaries directly from Nokyma `IrModule` with ZERO external
//! dependencies and ZERO ambient capabilities by default, enforcing deterministic `max_steps`
//! fuel metering via an exported mutable global (`__nokyma_steps`) that traps (`unreachable`)
//! identically to `BytecodeVm` when the step budget is exceeded.
//!
//! ## Linear Memory ABI (`#217`, `#229`, `#230`)
//!
//! All values in parameters, locals, and returns are lowered uniformly as `i64`:
//! - `Int` / `Bool`: signed 64-bit integer / `0 | 1`
//! - `Float`: IEEE-754 `f64` bit-encoded in `i64` (`f64.reinterpret_i64` / `i64.reinterpret_f64`)
//! - `String` pointer (`>= 1024`): `[len: u32 LE @ +0][utf8 bytes @ +4..]`
//! - `List` pointer (`>= 1024`): `[len: u32 LE @ +0][cap: u32 LE @ +4][elem_i: i64 @ +8 + i*8]`
//! - `struct` pointer (`>= 1024`): `[field_0: i64 @ +0][field_1: i64 @ +8]...`
//! - `Option` / `Result` / `Enum` pointer (`>= 1024`): `[tag: i32 @ +0][arity: i32 @ +4][payload_i: i64 @ +8 + i*8]`
//!
//! Optional Host Imports (`--wasm-host`, `#230`, default OFF):
//! - `env.nk_host_log(ptr: i32, len: i32) -> ()`
//! - `env.nk_host_call(op_ptr: i32, op_len: i32, arg_ptr: i32, arg_len: i32) -> i32`
//! - Exports `__nk_alloc(size: i32) -> i32` so host environments can allocate UTF-8 strings in linear memory.

use crate::frontend::ast::{BinaryOp, Literal, UnaryOp};
use crate::ir::{IrExpr, IrFunction, IrModule, IrPattern, IrStmt, IrType};
use std::collections::{BTreeSet, HashMap};

const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6d];
const WASM_VERSION: [u8; 4] = [0x01, 0x00, 0x00, 0x00];

const VALTYPE_I32: u8 = 0x7f;
const VALTYPE_I64: u8 = 0x7e;

const SEC_TYPE: u8 = 1;
const SEC_IMPORT: u8 = 2;
const SEC_FUNCTION: u8 = 3;
const SEC_MEMORY: u8 = 5;
const SEC_GLOBAL: u8 = 6;
const SEC_EXPORT: u8 = 7;
const SEC_CODE: u8 = 10;
const SEC_DATA: u8 = 11;

const DATA_BASE_ADDR: u32 = 1024;
const INITIAL_MEM_PAGES: u32 = 4; // 256 KiB

const GLOBAL_STEPS: u32 = 0;
const GLOBAL_MAX_STEPS: u32 = 1;
const GLOBAL_HEAP_PTR: u32 = 2;
const GLOBAL_MAX_MEMORY_BYTES: u32 = 3;

/// Options controlling deterministic WASM compilation and resource budgets.
#[derive(Debug, Clone)]
pub struct WasmEmitOptions {
    pub max_steps: u64,
    /// Maximum linear memory budget in bytes enforced by both `SEC_MEMORY` and `__nk_alloc` (Phase 58 `#244`).
    pub max_memory_bytes: usize,
    /// When `true` (`--wasm-host`), emits `env.nk_host_log` and `env.nk_host_call` imports
    /// and exports `__nk_alloc` for sandboxed agent plugin hosting. Default is `false` (zero imports).
    pub enable_host_imports: bool,
}

impl Default for WasmEmitOptions {
    fn default() -> Self {
        Self {
            max_steps: crate::runtime::vm::VmLimits::DEFAULT_MAX_STEPS,
            max_memory_bytes: crate::runtime::vm::VmLimits::DEFAULT_MAX_MEMORY_BYTES,
            enable_host_imports: false,
        }
    }
}

impl WasmEmitOptions {
    /// Builds deterministic WASM emit options from a unified [`crate::runtime::vm::VmLimits`] budget.
    pub fn from_vm_limits(
        limits: &crate::runtime::vm::VmLimits,
        enable_host_imports: bool,
    ) -> Self {
        Self {
            max_steps: limits.effective_max_steps(),
            max_memory_bytes: limits.effective_max_memory_bytes(),
            enable_host_imports,
        }
    }

    pub fn effective_max_memory_bytes(&self) -> usize {
        self.max_memory_bytes.max(65_536)
    }

    pub fn max_memory_pages(&self) -> u32 {
        (self.effective_max_memory_bytes().div_ceil(65_536) as u32).clamp(1, 65_536)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WasmValKind {
    Int,
    Float,
    Bool,
    String,
    List,
    Struct(String),
    Enum(String),
    Unknown,
}

struct ModuleContext {
    fn_indices: HashMap<String, u32>,
    fn_ret_kinds: HashMap<String, WasmValKind>,
    string_ptrs: HashMap<String, u32>,
    struct_layouts: HashMap<String, Vec<String>>,
    struct_field_kinds: HashMap<(String, String), WasmValKind>,
    variant_tags: HashMap<String, i32>,
    enable_host_imports: bool,
    fn_host_log: u32,
    fn_host_call: u32,
    fn_alloc: u32,
    fn_str_concat: u32,
    fn_str_eq: u32,
    fn_list_get: u32,
    fn_list_push: u32,
}

struct FnEmitState<'a> {
    ctx: &'a ModuleContext,
    locals: HashMap<String, u32>,
    local_kinds: HashMap<String, WasmValKind>,
    tmp_val_i64: u32,
    tmp_match_i64: u32,
    tmp_ptr_i32: u32,
    tmp_ptr2_i32: u32,
    loop_depths: Vec<u32>,
    block_depth: u32,
}

/// Compiles a deterministic `IrModule` (scalars, `Float`, `String`, `List`, `struct`, `Option`/`Result`/ADTs + `match`, control flow)
/// into a valid standalone `.wasm` binary with linear memory and fuel metering.
pub fn emit_wasm_binary(module: &IrModule, opts: &WasmEmitOptions) -> Result<Vec<u8>, String> {
    if module.functions.is_empty() {
        return Err("WASM emitter: module contains no functions".into());
    }

    let import_base: u32 = if opts.enable_host_imports { 2 } else { 0 };
    let n_user = module.functions.len() as u32;
    let mut fn_indices: HashMap<String, u32> = HashMap::new();
    let mut fn_ret_kinds: HashMap<String, WasmValKind> = HashMap::new();
    for (idx, f) in module.functions.iter().enumerate() {
        fn_indices.insert(f.name.clone(), import_base + idx as u32);
        fn_ret_kinds.insert(f.name.clone(), ir_type_to_kind(&f.return_type));
    }

    // Collect static string literals, struct layouts, and custom enum variants across the module.
    let mut string_ptrs: HashMap<String, u32> = HashMap::new();
    let mut data_bytes: Vec<u8> = Vec::new();
    let mut struct_layouts: HashMap<String, Vec<String>> = HashMap::new();
    let mut struct_field_kinds: HashMap<(String, String), WasmValKind> = HashMap::new();
    let mut extra_variants: BTreeSet<String> = BTreeSet::new();

    for f in &module.functions {
        collect_module_metadata_stmts(
            &f.body,
            &mut string_ptrs,
            &mut data_bytes,
            &mut struct_layouts,
            &mut struct_field_kinds,
            &mut extra_variants,
        );
    }

    let mut variant_tags: HashMap<String, i32> = HashMap::new();
    variant_tags.insert("None".into(), 0);
    variant_tags.insert("Some".into(), 1);
    variant_tags.insert("Ok".into(), 0);
    variant_tags.insert("Err".into(), 1);
    let mut next_tag = 100i32;
    for v in extra_variants {
        if let std::collections::hash_map::Entry::Vacant(e) = variant_tags.entry(v) {
            e.insert(next_tag);
            next_tag += 1;
        }
    }

    let initial_heap_ptr = align8(DATA_BASE_ADDR + data_bytes.len() as u32);

    let ctx = ModuleContext {
        fn_indices,
        fn_ret_kinds,
        string_ptrs,
        struct_layouts,
        struct_field_kinds,
        variant_tags,
        enable_host_imports: opts.enable_host_imports,
        fn_host_log: 0,
        fn_host_call: 1,
        fn_alloc: import_base + n_user,
        fn_str_concat: import_base + n_user + 1,
        fn_str_eq: import_base + n_user + 2,
        fn_list_get: import_base + n_user + 3,
        fn_list_push: import_base + n_user + 4,
    };

    let helper_count: u32 = 5;
    let defined_funcs = n_user + helper_count;
    let total_types = defined_funcs + import_base;

    let mut out = Vec::new();
    out.extend_from_slice(&WASM_MAGIC);
    out.extend_from_slice(&WASM_VERSION);

    // 1. Type section:
    //    0..n_user-1: user function signatures (i64, ...) -> i64
    //    n_user + 0: $__nk_alloc (i32) -> i32
    //    n_user + 1..4: $__nk_str_concat, $__nk_str_eq, $__nk_list_get, $__nk_list_push (i64, i64) -> i64
    //    (if enable_host_imports):
    //      n_user + 5: env.nk_host_log (i32, i32) -> ()
    //      n_user + 6: env.nk_host_call (i32, i32, i32, i32) -> i32
    let mut type_sec = Vec::new();
    write_uleb128(&mut type_sec, total_types as u64);
    for f in &module.functions {
        type_sec.push(0x60);
        write_uleb128(&mut type_sec, f.params.len() as u64);
        type_sec.extend(std::iter::repeat_n(VALTYPE_I64, f.params.len()));
        type_sec.push(1);
        type_sec.push(VALTYPE_I64);
    }
    // Helper 0: (i32) -> i32
    type_sec.extend_from_slice(&[0x60, 1, VALTYPE_I32, 1, VALTYPE_I32]);
    // Helpers 1..4: (i64, i64) -> i64
    for _ in 0..4 {
        type_sec.extend_from_slice(&[0x60, 2, VALTYPE_I64, VALTYPE_I64, 1, VALTYPE_I64]);
    }
    if opts.enable_host_imports {
        // env.nk_host_log: (i32, i32) -> ()
        type_sec.extend_from_slice(&[0x60, 2, VALTYPE_I32, VALTYPE_I32, 0]);
        // env.nk_host_call: (i32, i32, i32, i32) -> i32
        type_sec.extend_from_slice(&[
            0x60,
            4,
            VALTYPE_I32,
            VALTYPE_I32,
            VALTYPE_I32,
            VALTYPE_I32,
            1,
            VALTYPE_I32,
        ]);
    }
    write_section(&mut out, SEC_TYPE, &type_sec);

    // 2. Import section (only when --wasm-host is enabled)
    if opts.enable_host_imports {
        let mut imp_sec = Vec::new();
        write_uleb128(&mut imp_sec, 2);
        // Import 0: env.nk_host_log
        write_name(&mut imp_sec, "env");
        write_name(&mut imp_sec, "nk_host_log");
        imp_sec.push(0x00); // func import
        write_uleb128(&mut imp_sec, (n_user + 5) as u64);
        // Import 1: env.nk_host_call
        write_name(&mut imp_sec, "env");
        write_name(&mut imp_sec, "nk_host_call");
        imp_sec.push(0x00); // func import
        write_uleb128(&mut imp_sec, (n_user + 6) as u64);
        write_section(&mut out, SEC_IMPORT, &imp_sec);
    }

    // 3. Function section: defined func i -> type i
    let mut func_sec = Vec::new();
    write_uleb128(&mut func_sec, defined_funcs as u64);
    for i in 0..defined_funcs {
        write_uleb128(&mut func_sec, i as u64);
    }
    write_section(&mut out, SEC_FUNCTION, &func_sec);

    // 4. Memory section: 1 memory (min=INITIAL_MEM_PAGES.min(max_pages), max=max_pages)
    let max_pages = opts.max_memory_pages();
    let min_pages = INITIAL_MEM_PAGES.min(max_pages).max(1);
    let max_mem_bytes = opts.effective_max_memory_bytes().min(i32::MAX as usize) as i32;
    let mut mem_sec = Vec::new();
    write_uleb128(&mut mem_sec, 1);
    mem_sec.push(0x01); // limits with max
    write_uleb128(&mut mem_sec, min_pages as u64);
    write_uleb128(&mut mem_sec, max_pages as u64);
    write_section(&mut out, SEC_MEMORY, &mem_sec);

    // 5. Global section:
    //    global 0: mut i64 = 0 (__nokyma_steps)
    //    global 1: const i64 = max_steps (__nokyma_max_steps)
    //    global 2: mut i32 = initial_heap_ptr (__nokyma_heap_ptr)
    //    global 3: const i32 = max_memory_bytes (__nokyma_max_memory_bytes)
    let mut glob_sec = Vec::new();
    write_uleb128(&mut glob_sec, 4);
    glob_sec.push(VALTYPE_I64);
    glob_sec.push(0x01);
    glob_sec.push(0x42);
    write_sleb128(&mut glob_sec, 0);
    glob_sec.push(0x0b);

    glob_sec.push(VALTYPE_I64);
    glob_sec.push(0x00);
    glob_sec.push(0x42);
    write_sleb128(&mut glob_sec, opts.max_steps as i64);
    glob_sec.push(0x0b);

    glob_sec.push(VALTYPE_I32);
    glob_sec.push(0x01);
    glob_sec.push(0x41);
    write_sleb128(&mut glob_sec, initial_heap_ptr as i64);
    glob_sec.push(0x0b);

    glob_sec.push(VALTYPE_I32);
    glob_sec.push(0x00);
    glob_sec.push(0x41);
    write_sleb128(&mut glob_sec, max_mem_bytes as i64);
    glob_sec.push(0x0b);
    write_section(&mut out, SEC_GLOBAL, &glob_sec);

    // 6. Export section: all user functions + memory + __nokyma_steps + __nokyma_max_steps
    //    + __nokyma_heap_ptr + __nokyma_max_memory_bytes (+ __nk_alloc in host mode)
    let extra_exports = if opts.enable_host_imports { 6 } else { 5 };
    let mut exp_sec = Vec::new();
    write_uleb128(
        &mut exp_sec,
        (module.functions.len() + extra_exports) as u64,
    );
    for (idx, f) in module.functions.iter().enumerate() {
        write_name(&mut exp_sec, &f.name);
        exp_sec.push(0x00); // func
        write_uleb128(&mut exp_sec, (import_base as usize + idx) as u64);
    }
    write_name(&mut exp_sec, "memory");
    exp_sec.push(0x02);
    write_uleb128(&mut exp_sec, 0);
    write_name(&mut exp_sec, "__nokyma_steps");
    exp_sec.push(0x03);
    write_uleb128(&mut exp_sec, GLOBAL_STEPS as u64);
    write_name(&mut exp_sec, "__nokyma_max_steps");
    exp_sec.push(0x03);
    write_uleb128(&mut exp_sec, GLOBAL_MAX_STEPS as u64);
    write_name(&mut exp_sec, "__nokyma_heap_ptr");
    exp_sec.push(0x03);
    write_uleb128(&mut exp_sec, GLOBAL_HEAP_PTR as u64);
    write_name(&mut exp_sec, "__nokyma_max_memory_bytes");
    exp_sec.push(0x03);
    write_uleb128(&mut exp_sec, GLOBAL_MAX_MEMORY_BYTES as u64);
    if opts.enable_host_imports {
        write_name(&mut exp_sec, "__nk_alloc");
        exp_sec.push(0x00);
        write_uleb128(&mut exp_sec, ctx.fn_alloc as u64);
    }
    write_section(&mut out, SEC_EXPORT, &exp_sec);

    // 7. Code section: user functions + 5 runtime helpers
    let mut code_sec = Vec::new();
    write_uleb128(&mut code_sec, defined_funcs as u64);
    for f in &module.functions {
        let body = emit_function_body(f, &ctx)?;
        write_uleb128(&mut code_sec, body.len() as u64);
        code_sec.extend_from_slice(&body);
    }
    for helper_body in [
        emit_helper_alloc(),
        emit_helper_str_concat(ctx.fn_alloc),
        emit_helper_str_eq(),
        emit_helper_list_get(),
        emit_helper_list_push(ctx.fn_alloc),
    ] {
        write_uleb128(&mut code_sec, helper_body.len() as u64);
        code_sec.extend_from_slice(&helper_body);
    }
    write_section(&mut out, SEC_CODE, &code_sec);

    // 8. Data section: active segment at DATA_BASE_ADDR for static string literals
    if !data_bytes.is_empty() {
        let mut data_sec = Vec::new();
        write_uleb128(&mut data_sec, 1);
        write_uleb128(&mut data_sec, 0);
        data_sec.push(0x41);
        write_sleb128(&mut data_sec, DATA_BASE_ADDR as i64);
        data_sec.push(0x0b);
        write_uleb128(&mut data_sec, data_bytes.len() as u64);
        data_sec.extend_from_slice(&data_bytes);
        write_section(&mut out, SEC_DATA, &data_sec);
    }

    Ok(out)
}

fn align8(n: u32) -> u32 {
    (n + 7) & !7
}

fn ir_type_to_kind(ty: &IrType) -> WasmValKind {
    match ty {
        IrType::Named(name) => match name.as_str() {
            "Int" => WasmValKind::Int,
            "Float" => WasmValKind::Float,
            "Bool" => WasmValKind::Bool,
            "String" => WasmValKind::String,
            n if n == "List" || n.starts_with("List<") || n.starts_with('[') => WasmValKind::List,
            n if n == "Option"
                || n.starts_with("Option<")
                || n == "Result"
                || n.starts_with("Result<") =>
            {
                WasmValKind::Enum(n.to_string())
            }
            other => WasmValKind::Struct(other.to_string()),
        },
        IrType::Unique(inner) | IrType::Borrow(inner) | IrType::BorrowMut(inner) => {
            ir_type_to_kind(inner)
        }
        IrType::Unit => WasmValKind::Int,
    }
}

fn intern_string(s: &str, string_ptrs: &mut HashMap<String, u32>, data_bytes: &mut Vec<u8>) {
    if string_ptrs.contains_key(s) {
        return;
    }
    let ptr = DATA_BASE_ADDR + data_bytes.len() as u32;
    let bytes = s.as_bytes();
    data_bytes.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    data_bytes.extend_from_slice(bytes);
    while !data_bytes.len().is_multiple_of(8) {
        data_bytes.push(0);
    }
    string_ptrs.insert(s.to_string(), ptr);
}

fn collect_pattern_metadata(
    pat: &IrPattern,
    string_ptrs: &mut HashMap<String, u32>,
    data_bytes: &mut Vec<u8>,
    extra_variants: &mut BTreeSet<String>,
) {
    match pat {
        IrPattern::Literal(Literal::String(s)) => intern_string(s, string_ptrs, data_bytes),
        IrPattern::Variant {
            variant,
            subpatterns,
            ..
        } => {
            extra_variants.insert(variant.clone());
            for sp in subpatterns {
                collect_pattern_metadata(sp, string_ptrs, data_bytes, extra_variants);
            }
        }
        _ => {}
    }
}

fn collect_module_metadata_stmts(
    stmts: &[IrStmt],
    string_ptrs: &mut HashMap<String, u32>,
    data_bytes: &mut Vec<u8>,
    struct_layouts: &mut HashMap<String, Vec<String>>,
    struct_field_kinds: &mut HashMap<(String, String), WasmValKind>,
    extra_variants: &mut BTreeSet<String>,
) {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { value, .. }
            | IrStmt::Assign { value, .. }
            | IrStmt::ListPush { value, .. }
            | IrStmt::Expr(value)
            | IrStmt::Assert {
                condition: value, ..
            }
            | IrStmt::Spawn(value) => {
                collect_module_metadata_expr(
                    value,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
            IrStmt::Return(Some(e)) => {
                collect_module_metadata_expr(
                    e,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
            IrStmt::While { condition, body } => {
                collect_module_metadata_expr(
                    condition,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
                collect_module_metadata_stmts(
                    body,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
            IrStmt::Sync(body) => {
                collect_module_metadata_stmts(
                    body,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
            _ => {}
        }
    }
}

fn collect_module_metadata_expr(
    expr: &IrExpr,
    string_ptrs: &mut HashMap<String, u32>,
    data_bytes: &mut Vec<u8>,
    struct_layouts: &mut HashMap<String, Vec<String>>,
    struct_field_kinds: &mut HashMap<(String, String), WasmValKind>,
    extra_variants: &mut BTreeSet<String>,
) {
    match expr {
        IrExpr::Literal(Literal::String(s)) => intern_string(s, string_ptrs, data_bytes),
        IrExpr::StructInit { name, fields } => {
            {
                let entry = struct_layouts.entry(name.clone()).or_default();
                for (fname, fexpr) in fields {
                    if !entry.contains(fname) {
                        entry.push(fname.clone());
                    }
                    let fkind = quick_expr_kind(fexpr);
                    if fkind != WasmValKind::Unknown {
                        struct_field_kinds.insert((name.clone(), fname.clone()), fkind);
                    }
                }
            }
            for (_, fexpr) in fields {
                collect_module_metadata_expr(
                    fexpr,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
        }
        IrExpr::EnumInit { variant, args, .. } => {
            extra_variants.insert(variant.clone());
            for a in args {
                collect_module_metadata_expr(
                    a,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
        }
        IrExpr::Match { target, arms } => {
            collect_module_metadata_expr(
                target,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
            for arm in arms {
                collect_pattern_metadata(&arm.pattern, string_ptrs, data_bytes, extra_variants);
                collect_module_metadata_stmts(
                    &arm.body,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
        }
        IrExpr::ListLiteral(elems) => {
            for e in elems {
                collect_module_metadata_expr(
                    e,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
        }
        IrExpr::Index { base, index } => {
            collect_module_metadata_expr(
                base,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
            collect_module_metadata_expr(
                index,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
        }
        IrExpr::FieldAccess { base, .. } => {
            collect_module_metadata_expr(
                base,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
        }
        IrExpr::Binary { left, right, .. } => {
            collect_module_metadata_expr(
                left,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
            collect_module_metadata_expr(
                right,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
        }
        IrExpr::Unary { operand, .. } => {
            collect_module_metadata_expr(
                operand,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
        }
        IrExpr::Call { callee, args } => {
            collect_module_metadata_expr(
                callee,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
            for a in args {
                collect_module_metadata_expr(
                    a,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
        }
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_module_metadata_expr(
                condition,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
            collect_module_metadata_stmts(
                then_branch,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
            if let Some(eb) = else_branch {
                collect_module_metadata_stmts(
                    eb,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                    extra_variants,
                );
            }
        }
        IrExpr::Block(stmts) => {
            collect_module_metadata_stmts(
                stmts,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
                extra_variants,
            );
        }
        _ => {}
    }
}

fn quick_expr_kind(expr: &IrExpr) -> WasmValKind {
    match expr {
        IrExpr::Literal(Literal::Int(_)) => WasmValKind::Int,
        IrExpr::Literal(Literal::Float(_)) => WasmValKind::Float,
        IrExpr::Literal(Literal::Bool(_)) => WasmValKind::Bool,
        IrExpr::Literal(Literal::String(_)) => WasmValKind::String,
        IrExpr::ListLiteral(_) => WasmValKind::List,
        IrExpr::StructInit { name, .. } => WasmValKind::Struct(name.clone()),
        IrExpr::EnumInit { enum_name, .. } => WasmValKind::Enum(enum_name.clone()),
        _ => WasmValKind::Unknown,
    }
}

fn emit_function_body(f: &IrFunction, ctx: &ModuleContext) -> Result<Vec<u8>, String> {
    let mut locals: HashMap<String, u32> = HashMap::new();
    let mut local_kinds: HashMap<String, WasmValKind> = HashMap::new();
    for (i, p) in f.params.iter().enumerate() {
        locals.insert(p.name.clone(), i as u32);
        local_kinds.insert(p.name.clone(), ir_type_to_kind(&p.ty));
    }
    collect_block_locals(&f.body, &mut locals);
    let user_i64_extras = locals.len().saturating_sub(f.params.len());
    // Reserve 2 scratch i64 locals (tmp_val_i64, tmp_match_i64) and 2 scratch i32 locals (tmp_ptr_i32, tmp_ptr2_i32)
    let tmp_val_i64 = locals.len() as u32;
    let tmp_match_i64 = tmp_val_i64 + 1;
    let tmp_ptr_i32 = tmp_match_i64 + 1;
    let tmp_ptr2_i32 = tmp_ptr_i32 + 1;

    let mut state = FnEmitState {
        ctx,
        locals,
        local_kinds,
        tmp_val_i64,
        tmp_match_i64,
        tmp_ptr_i32,
        tmp_ptr2_i32,
        loop_depths: Vec::new(),
        block_depth: 0,
    };

    let mut instrs = Vec::new();
    emit_fuel_tick(&mut instrs);
    emit_block(&f.body, &mut state, &mut instrs)?;
    instrs.push(0x42); // i64.const 0 fallback
    write_sleb128(&mut instrs, 0);
    instrs.push(0x0b); // end function

    let mut body = Vec::new();
    write_uleb128(&mut body, 2);
    write_uleb128(&mut body, (user_i64_extras + 2) as u64);
    body.push(VALTYPE_I64);
    write_uleb128(&mut body, 2);
    body.push(VALTYPE_I32);
    body.extend_from_slice(&instrs);
    Ok(body)
}

fn collect_pattern_locals(pat: &IrPattern, locals: &mut HashMap<String, u32>) {
    match pat {
        IrPattern::Variable(name) => {
            if !locals.contains_key(name) {
                let id = locals.len() as u32;
                locals.insert(name.clone(), id);
            }
        }
        IrPattern::Variant { subpatterns, .. } => {
            for sp in subpatterns {
                collect_pattern_locals(sp, locals);
            }
        }
        _ => {}
    }
}

fn collect_block_locals(stmts: &[IrStmt], locals: &mut HashMap<String, u32>) {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { name, value } => {
                if !locals.contains_key(name) {
                    let id = locals.len() as u32;
                    locals.insert(name.clone(), id);
                }
                collect_expr_locals(value, locals);
            }
            IrStmt::Assign { target, value } | IrStmt::ListPush { target, value } => {
                if !locals.contains_key(target) {
                    let id = locals.len() as u32;
                    locals.insert(target.clone(), id);
                }
                collect_expr_locals(value, locals);
            }
            IrStmt::While { condition, body } => {
                collect_expr_locals(condition, locals);
                collect_block_locals(body, locals);
            }
            IrStmt::Expr(e) | IrStmt::Assert { condition: e, .. } => {
                collect_expr_locals(e, locals);
            }
            IrStmt::Return(Some(e)) => collect_expr_locals(e, locals),
            _ => {}
        }
    }
}

fn collect_expr_locals(expr: &IrExpr, locals: &mut HashMap<String, u32>) {
    match expr {
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expr_locals(condition, locals);
            collect_block_locals(then_branch, locals);
            if let Some(eb) = else_branch {
                collect_block_locals(eb, locals);
            }
        }
        IrExpr::Block(stmts) => collect_block_locals(stmts, locals),
        IrExpr::Binary { left, right, .. } => {
            collect_expr_locals(left, locals);
            collect_expr_locals(right, locals);
        }
        IrExpr::Unary { operand, .. } => collect_expr_locals(operand, locals),
        IrExpr::Call { args, .. } | IrExpr::EnumInit { args, .. } => {
            for a in args {
                collect_expr_locals(a, locals);
            }
        }
        IrExpr::Match { target, arms } => {
            collect_expr_locals(target, locals);
            for arm in arms {
                collect_pattern_locals(&arm.pattern, locals);
                collect_block_locals(&arm.body, locals);
            }
        }
        IrExpr::ListLiteral(elems) => {
            for e in elems {
                collect_expr_locals(e, locals);
            }
        }
        IrExpr::StructInit { fields, .. } => {
            for (_, e) in fields {
                collect_expr_locals(e, locals);
            }
        }
        IrExpr::Index { base, index } => {
            collect_expr_locals(base, locals);
            collect_expr_locals(index, locals);
        }
        IrExpr::FieldAccess { base, .. } => collect_expr_locals(base, locals),
        _ => {}
    }
}

fn infer_expr_kind(expr: &IrExpr, state: &FnEmitState<'_>) -> WasmValKind {
    match expr {
        IrExpr::Literal(Literal::Int(_)) => WasmValKind::Int,
        IrExpr::Literal(Literal::Float(_)) => WasmValKind::Float,
        IrExpr::Literal(Literal::Bool(_)) => WasmValKind::Bool,
        IrExpr::Literal(Literal::String(_)) => WasmValKind::String,
        IrExpr::Var(n) | IrExpr::Move(n) => state
            .local_kinds
            .get(n)
            .cloned()
            .unwrap_or(WasmValKind::Unknown),
        IrExpr::ListLiteral(_) => WasmValKind::List,
        IrExpr::StructInit { name, .. } => WasmValKind::Struct(name.clone()),
        IrExpr::EnumInit { enum_name, .. } => WasmValKind::Enum(enum_name.clone()),
        IrExpr::FieldAccess { base, field } => {
            if field == "length" {
                return WasmValKind::Int;
            }
            if let WasmValKind::Struct(sname) = infer_expr_kind(base, state)
                && let Some(k) = state.ctx.struct_field_kinds.get(&(sname, field.clone()))
            {
                return k.clone();
            }
            WasmValKind::Unknown
        }
        IrExpr::Unary { op, operand } => match op {
            UnaryOp::Neg => {
                if infer_expr_kind(operand, state) == WasmValKind::Float {
                    WasmValKind::Float
                } else {
                    WasmValKind::Int
                }
            }
            UnaryOp::Not => WasmValKind::Bool,
        },
        IrExpr::Binary { op, left, right } => {
            let lk = infer_expr_kind(left, state);
            let rk = infer_expr_kind(right, state);
            match op {
                BinaryOp::Add => {
                    if lk == WasmValKind::String || rk == WasmValKind::String {
                        WasmValKind::String
                    } else if lk == WasmValKind::Float || rk == WasmValKind::Float {
                        WasmValKind::Float
                    } else {
                        WasmValKind::Int
                    }
                }
                BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                    if lk == WasmValKind::Float || rk == WasmValKind::Float {
                        WasmValKind::Float
                    } else {
                        WasmValKind::Int
                    }
                }
                BinaryOp::Eq
                | BinaryOp::Neq
                | BinaryOp::Lt
                | BinaryOp::Gt
                | BinaryOp::Lte
                | BinaryOp::Gte
                | BinaryOp::And
                | BinaryOp::Or => WasmValKind::Bool,
                _ => WasmValKind::Int,
            }
        }
        IrExpr::Call { callee, .. } => {
            if let IrExpr::Var(n) | IrExpr::Move(n) = callee.as_ref() {
                match n.as_str() {
                    "len" | "str_len" | "list_len" | "to_int" => return WasmValKind::Int,
                    "to_float" => return WasmValKind::Float,
                    "host_call" => return WasmValKind::String,
                    _ => {}
                }
                if let Some(k) = state.ctx.fn_ret_kinds.get(n) {
                    return k.clone();
                }
            }
            WasmValKind::Unknown
        }
        IrExpr::If { then_branch, .. } => {
            if let Some(IrStmt::Expr(last)) = then_branch.last() {
                infer_expr_kind(last, state)
            } else {
                WasmValKind::Unknown
            }
        }
        IrExpr::Match { arms, .. } => {
            if let Some(arm) = arms.first()
                && let Some(IrStmt::Expr(last)) = arm.body.last()
            {
                return infer_expr_kind(last, state);
            }
            WasmValKind::Unknown
        }
        IrExpr::Block(stmts) => {
            if let Some(IrStmt::Expr(last)) = stmts.last() {
                infer_expr_kind(last, state)
            } else {
                WasmValKind::Unknown
            }
        }
        _ => WasmValKind::Unknown,
    }
}

/// Emits deterministic fuel accounting:
/// `__nokyma_steps += 1; if __nokyma_steps > __nokyma_max_steps { unreachable }`
fn emit_fuel_tick(out: &mut Vec<u8>) {
    out.push(0x23);
    write_uleb128(out, GLOBAL_STEPS as u64);
    out.push(0x42);
    write_sleb128(out, 1);
    out.push(0x7c);
    out.push(0x24);
    write_uleb128(out, GLOBAL_STEPS as u64);

    out.push(0x23);
    write_uleb128(out, GLOBAL_STEPS as u64);
    out.push(0x23);
    write_uleb128(out, GLOBAL_MAX_STEPS as u64);
    out.push(0x56);
    out.push(0x04);
    out.push(0x40);
    out.push(0x00);
    out.push(0x0b);
}

fn emit_block(
    stmts: &[IrStmt],
    state: &mut FnEmitState<'_>,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { name, value } => {
                let kind = infer_expr_kind(value, state);
                if kind != WasmValKind::Unknown {
                    state.local_kinds.insert(name.clone(), kind);
                }
                emit_expr(value, state, out)?;
                let idx = *state
                    .locals
                    .get(name)
                    .ok_or_else(|| format!("WASM emitter: unknown local '{}'", name))?;
                out.push(0x21);
                write_uleb128(out, idx as u64);
            }
            IrStmt::Assign { target, value } => {
                let kind = infer_expr_kind(value, state);
                if kind != WasmValKind::Unknown {
                    state.local_kinds.insert(target.clone(), kind);
                }
                emit_expr(value, state, out)?;
                let idx = *state
                    .locals
                    .get(target)
                    .ok_or_else(|| format!("WASM emitter: unknown local '{}'", target))?;
                out.push(0x21);
                write_uleb128(out, idx as u64);
            }
            IrStmt::ListPush { target, value } => {
                let idx = *state
                    .locals
                    .get(target)
                    .ok_or_else(|| format!("WASM emitter: unknown list local '{}'", target))?;
                out.push(0x20);
                write_uleb128(out, idx as u64);
                emit_expr(value, state, out)?;
                out.push(0x10);
                write_uleb128(out, state.ctx.fn_list_push as u64);
                out.push(0x21);
                write_uleb128(out, idx as u64);
            }
            IrStmt::Return(Some(e)) => {
                emit_expr(e, state, out)?;
                out.push(0x0f);
            }
            IrStmt::Return(None) => {
                out.push(0x42);
                write_sleb128(out, 0);
                out.push(0x0f);
            }
            IrStmt::While { condition, body } => {
                out.push(0x02);
                out.push(0x40);
                out.push(0x03);
                out.push(0x40);
                state.block_depth += 2;
                let loop_depth = state.block_depth;
                state.loop_depths.push(loop_depth);

                emit_expr(condition, state, out)?;
                out.push(0x50);
                out.push(0x0d);
                write_uleb128(out, 1);
                emit_fuel_tick(out);
                emit_block(body, state, out)?;
                out.push(0x0c);
                write_uleb128(out, 0);

                state.loop_depths.pop();
                state.block_depth -= 2;
                out.push(0x0b);
                out.push(0x0b);
            }
            IrStmt::Break => {
                let Some(&ld) = state.loop_depths.last() else {
                    return Err("WASM emitter: break outside loop".into());
                };
                let rel = (state.block_depth - ld) + 1;
                out.push(0x0c);
                write_uleb128(out, rel as u64);
            }
            IrStmt::Continue => {
                let Some(&ld) = state.loop_depths.last() else {
                    return Err("WASM emitter: continue outside loop".into());
                };
                let rel = state.block_depth - ld;
                out.push(0x0c);
                write_uleb128(out, rel as u64);
            }
            IrStmt::Assert { condition, .. } => {
                emit_expr(condition, state, out)?;
                out.push(0x50);
                out.push(0x04);
                out.push(0x40);
                out.push(0x00);
                out.push(0x0b);
            }
            IrStmt::Expr(e) => {
                emit_expr(e, state, out)?;
                out.push(0x1a);
            }
            IrStmt::Dup(_) | IrStmt::Drop(_) => {}
            other => {
                return Err(format!(
                    "WASM emitter: statement {:?} not supported in pure deterministic WASM target",
                    std::mem::discriminant(other)
                ));
            }
        }
    }
    Ok(())
}

fn emit_pattern_check(
    pat: &IrPattern,
    val_local: u32,
    state: &FnEmitState<'_>,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    match pat {
        IrPattern::Wildcard | IrPattern::Variable(_) => {
            out.push(0x41); // i32.const 1
            write_sleb128(out, 1);
        }
        IrPattern::Literal(Literal::Int(n)) => {
            out.push(0x20);
            write_uleb128(out, val_local as u64);
            out.push(0x42);
            write_sleb128(out, *n);
            out.push(0x51); // i64.eq -> i32
        }
        IrPattern::Literal(Literal::Float(f)) => {
            out.push(0x20);
            write_uleb128(out, val_local as u64);
            out.push(0xbf); // f64.reinterpret_i64
            out.push(0x42);
            write_sleb128(out, f.to_bits() as i64);
            out.push(0xbf);
            out.push(0x61); // f64.eq -> i32
        }
        IrPattern::Literal(Literal::Bool(b)) => {
            out.push(0x20);
            write_uleb128(out, val_local as u64);
            out.push(0x42);
            write_sleb128(out, if *b { 1 } else { 0 });
            out.push(0x51);
        }
        IrPattern::Literal(Literal::String(s)) => {
            let ptr = *state
                .ctx
                .string_ptrs
                .get(s)
                .ok_or_else(|| format!("WASM emitter: uninterned pattern string {:?}", s))?;
            out.push(0x20);
            write_uleb128(out, val_local as u64);
            out.push(0x42);
            write_sleb128(out, ptr as i64);
            out.push(0x10);
            write_uleb128(out, state.ctx.fn_str_eq as u64);
            out.push(0xa7); // i32.wrap_i64
        }
        IrPattern::Variant { variant, .. } => {
            let tag = *state
                .ctx
                .variant_tags
                .get(variant)
                .ok_or_else(|| format!("WASM emitter: unknown variant '{}'", variant))?;
            out.push(0x20);
            write_uleb128(out, val_local as u64);
            out.push(0xa7); // i32.wrap_i64
            out.push(0x28); // i32.load align=2 offset=0
            write_uleb128(out, 2);
            write_uleb128(out, 0);
            out.push(0x41); // i32.const tag
            write_sleb128(out, tag as i64);
            out.push(0x46); // i32.eq
        }
    }
    Ok(())
}

fn emit_pattern_bind(
    pat: &IrPattern,
    val_local: u32,
    state: &FnEmitState<'_>,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    match pat {
        IrPattern::Variable(name) => {
            let idx = *state
                .locals
                .get(name)
                .ok_or_else(|| format!("WASM emitter: unknown pattern local '{}'", name))?;
            out.push(0x20);
            write_uleb128(out, val_local as u64);
            out.push(0x21);
            write_uleb128(out, idx as u64);
        }
        IrPattern::Variant { subpatterns, .. } => {
            for (i, sp) in subpatterns.iter().enumerate() {
                if let IrPattern::Variable(name) = sp {
                    let idx = *state
                        .locals
                        .get(name)
                        .ok_or_else(|| format!("WASM emitter: unknown pattern local '{}'", name))?;
                    out.push(0x20);
                    write_uleb128(out, val_local as u64);
                    out.push(0xa7); // i32.wrap_i64
                    out.push(0x29); // i64.load align=3 offset=(8 + i*8)
                    write_uleb128(out, 3);
                    write_uleb128(out, (8 + i * 8) as u64);
                    out.push(0x21);
                    write_uleb128(out, idx as u64);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn emit_expr(expr: &IrExpr, state: &mut FnEmitState<'_>, out: &mut Vec<u8>) -> Result<(), String> {
    match expr {
        IrExpr::Literal(Literal::Int(n)) => {
            out.push(0x42);
            write_sleb128(out, *n);
        }
        IrExpr::Literal(Literal::Float(f)) => {
            out.push(0x42);
            write_sleb128(out, f.to_bits() as i64);
        }
        IrExpr::Literal(Literal::Bool(b)) => {
            out.push(0x42);
            write_sleb128(out, if *b { 1 } else { 0 });
        }
        IrExpr::Literal(Literal::String(s)) => {
            let ptr = *state
                .ctx
                .string_ptrs
                .get(s)
                .ok_or_else(|| format!("WASM emitter: uninterned string literal {:?}", s))?;
            out.push(0x42);
            write_sleb128(out, ptr as i64);
        }
        IrExpr::Var(name) | IrExpr::Move(name) => {
            let idx = *state
                .locals
                .get(name)
                .ok_or_else(|| format!("WASM emitter: unknown variable '{}'", name))?;
            out.push(0x20);
            write_uleb128(out, idx as u64);
        }
        IrExpr::EnumInit { variant, args, .. } => {
            let tag = *state
                .ctx
                .variant_tags
                .get(variant)
                .ok_or_else(|| format!("WASM emitter: unknown variant '{}'", variant))?;
            for a in args {
                emit_expr(a, state, out)?;
            }
            let total_bytes = (8 + args.len() * 8) as u32;
            out.push(0x41);
            write_sleb128(out, total_bytes as i64);
            out.push(0x10);
            write_uleb128(out, state.ctx.fn_alloc as u64);
            out.push(0x21);
            write_uleb128(out, state.tmp_ptr_i32 as u64);

            // Store tag @ +0 and arity @ +4
            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0x41);
            write_sleb128(out, tag as i64);
            out.push(0x36);
            write_uleb128(out, 2);
            write_uleb128(out, 0);

            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0x41);
            write_sleb128(out, args.len() as i64);
            out.push(0x36);
            write_uleb128(out, 2);
            write_uleb128(out, 4);

            for i in (0..args.len()).rev() {
                out.push(0x21);
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x20);
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x37);
                write_uleb128(out, 3);
                write_uleb128(out, (8 + i * 8) as u64);
            }

            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0xad);
        }
        IrExpr::Match { target, arms } => {
            emit_expr(target, state, out)?;
            out.push(0x21);
            write_uleb128(out, state.tmp_match_i64 as u64);

            out.push(0x02); // block (result i64) $match_done
            out.push(VALTYPE_I64);
            state.block_depth += 1;

            for arm in arms {
                emit_pattern_check(&arm.pattern, state.tmp_match_i64, state, out)?;
                out.push(0x04); // if (void)
                out.push(0x40);
                state.block_depth += 1;
                emit_pattern_bind(&arm.pattern, state.tmp_match_i64, state, out)?;
                emit_block_expr(&arm.body, state, out)?;
                out.push(0x0c); // br 1 ($match_done)
                write_uleb128(out, 1);
                state.block_depth -= 1;
                out.push(0x0b); // end if
            }

            out.push(0x00); // unreachable (exhaustive match trap)
            state.block_depth -= 1;
            out.push(0x0b); // end block
        }
        IrExpr::ListLiteral(elems) => {
            for e in elems {
                emit_expr(e, state, out)?;
            }
            let len = elems.len() as u32;
            let cap = len.max(4);
            let total_bytes = 8 + cap * 8;
            out.push(0x41);
            write_sleb128(out, total_bytes as i64);
            out.push(0x10);
            write_uleb128(out, state.ctx.fn_alloc as u64);
            out.push(0x21);
            write_uleb128(out, state.tmp_ptr_i32 as u64);

            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0x41);
            write_sleb128(out, len as i64);
            out.push(0x36);
            write_uleb128(out, 2);
            write_uleb128(out, 0);

            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0x41);
            write_sleb128(out, cap as i64);
            out.push(0x36);
            write_uleb128(out, 2);
            write_uleb128(out, 4);

            for i in (0..elems.len()).rev() {
                out.push(0x21);
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x20);
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x37);
                write_uleb128(out, 3);
                write_uleb128(out, (8 + i * 8) as u64);
            }

            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0xad);
        }
        IrExpr::Index { base, index } => {
            emit_expr(base, state, out)?;
            emit_expr(index, state, out)?;
            out.push(0x10);
            write_uleb128(out, state.ctx.fn_list_get as u64);
        }
        IrExpr::StructInit { name, fields } => {
            let layout = state
                .ctx
                .struct_layouts
                .get(name)
                .ok_or_else(|| format!("WASM emitter: unknown struct layout '{}'", name))?;
            let field_map: HashMap<&str, &IrExpr> =
                fields.iter().map(|(k, v)| (k.as_str(), v)).collect();
            for fname in layout {
                if let Some(fexpr) = field_map.get(fname.as_str()) {
                    emit_expr(fexpr, state, out)?;
                } else {
                    out.push(0x42);
                    write_sleb128(out, 0);
                }
            }
            let total_bytes = (layout.len().max(1) * 8) as u32;
            out.push(0x41);
            write_sleb128(out, total_bytes as i64);
            out.push(0x10);
            write_uleb128(out, state.ctx.fn_alloc as u64);
            out.push(0x21);
            write_uleb128(out, state.tmp_ptr_i32 as u64);

            for i in (0..layout.len()).rev() {
                out.push(0x21);
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x20);
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x37);
                write_uleb128(out, 3);
                write_uleb128(out, (i * 8) as u64);
            }

            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0xad);
        }
        IrExpr::FieldAccess { base, field } => {
            let base_kind = infer_expr_kind(base, state);
            emit_expr(base, state, out)?;
            out.push(0xa7);

            if let WasmValKind::Struct(ref sname) = base_kind
                && let Some(layout) = state.ctx.struct_layouts.get(sname)
                && let Some(fidx) = layout.iter().position(|f| f == field)
            {
                out.push(0x29);
                write_uleb128(out, 3);
                write_uleb128(out, (fidx * 8) as u64);
                return Ok(());
            }

            if field == "length" {
                out.push(0x28);
                write_uleb128(out, 2);
                write_uleb128(out, 0);
                out.push(0xad);
                return Ok(());
            }

            let matching: Vec<usize> = state
                .ctx
                .struct_layouts
                .values()
                .filter_map(|layout| layout.iter().position(|f| f == field))
                .collect();
            if matching.len() == 1 {
                out.push(0x29);
                write_uleb128(out, 3);
                write_uleb128(out, (matching[0] * 8) as u64);
                return Ok(());
            }

            return Err(format!(
                "WASM emitter: cannot resolve field '{}' on value of kind {:?}",
                field, base_kind
            ));
        }
        IrExpr::Unary { op, operand } => match op {
            UnaryOp::Neg => {
                if infer_expr_kind(operand, state) == WasmValKind::Float {
                    emit_expr(operand, state, out)?;
                    out.push(0xbf); // f64.reinterpret_i64
                    out.push(0x9a); // f64.neg
                    out.push(0xbd); // i64.reinterpret_f64
                } else {
                    out.push(0x42);
                    write_sleb128(out, 0);
                    emit_expr(operand, state, out)?;
                    out.push(0x7d);
                }
            }
            UnaryOp::Not => {
                emit_expr(operand, state, out)?;
                out.push(0x50);
                out.push(0xad);
            }
        },
        IrExpr::Binary { op, left, right } => {
            let lkind = infer_expr_kind(left, state);
            let rkind = infer_expr_kind(right, state);
            let is_str = lkind == WasmValKind::String || rkind == WasmValKind::String;
            let is_float = lkind == WasmValKind::Float || rkind == WasmValKind::Float;

            if is_float {
                emit_expr(left, state, out)?;
                out.push(0xbf); // f64.reinterpret_i64
                emit_expr(right, state, out)?;
                out.push(0xbf); // f64.reinterpret_i64
                match op {
                    BinaryOp::Add => {
                        out.push(0xa0); // f64.add
                        out.push(0xbd); // i64.reinterpret_f64
                    }
                    BinaryOp::Sub => {
                        out.push(0xa1); // f64.sub
                        out.push(0xbd);
                    }
                    BinaryOp::Mul => {
                        out.push(0xa2); // f64.mul
                        out.push(0xbd);
                    }
                    BinaryOp::Div => {
                        out.push(0xa3); // f64.div
                        out.push(0xbd);
                    }
                    BinaryOp::Eq => {
                        out.push(0x61); // f64.eq
                        out.push(0xad);
                    }
                    BinaryOp::Neq => {
                        out.push(0x62); // f64.ne
                        out.push(0xad);
                    }
                    BinaryOp::Lt => {
                        out.push(0x63); // f64.lt
                        out.push(0xad);
                    }
                    BinaryOp::Gt => {
                        out.push(0x64); // f64.gt
                        out.push(0xad);
                    }
                    BinaryOp::Lte => {
                        out.push(0x65); // f64.le
                        out.push(0xad);
                    }
                    BinaryOp::Gte => {
                        out.push(0x66); // f64.ge
                        out.push(0xad);
                    }
                    _ => {
                        return Err(format!(
                            "WASM emitter: unsupported float binary op {:?}",
                            op
                        ));
                    }
                }
                return Ok(());
            }

            emit_expr(left, state, out)?;
            emit_expr(right, state, out)?;
            match op {
                BinaryOp::Add if is_str => {
                    out.push(0x10);
                    write_uleb128(out, state.ctx.fn_str_concat as u64);
                }
                BinaryOp::Eq if is_str => {
                    out.push(0x10);
                    write_uleb128(out, state.ctx.fn_str_eq as u64);
                }
                BinaryOp::Neq if is_str => {
                    out.push(0x10);
                    write_uleb128(out, state.ctx.fn_str_eq as u64);
                    out.push(0x50);
                    out.push(0xad);
                }
                BinaryOp::Add => out.push(0x7c),
                BinaryOp::Sub => out.push(0x7d),
                BinaryOp::Mul => out.push(0x7e),
                BinaryOp::Div => out.push(0x7f),
                BinaryOp::Mod => out.push(0x81),
                BinaryOp::Eq => {
                    out.push(0x51);
                    out.push(0xad);
                }
                BinaryOp::Neq => {
                    out.push(0x52);
                    out.push(0xad);
                }
                BinaryOp::Lt => {
                    out.push(0x53);
                    out.push(0xad);
                }
                BinaryOp::Gt => {
                    out.push(0x55);
                    out.push(0xad);
                }
                BinaryOp::Lte => {
                    out.push(0x57);
                    out.push(0xad);
                }
                BinaryOp::Gte => {
                    out.push(0x59);
                    out.push(0xad);
                }
                BinaryOp::And => out.push(0x83),
                BinaryOp::Or => out.push(0x84),
            }
        }
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            emit_expr(condition, state, out)?;
            out.push(0x42);
            write_sleb128(out, 0);
            out.push(0x52);
            out.push(0x04);
            out.push(VALTYPE_I64);
            state.block_depth += 1;
            emit_block_expr(then_branch, state, out)?;
            out.push(0x05);
            if let Some(eb) = else_branch {
                emit_block_expr(eb, state, out)?;
            } else {
                out.push(0x42);
                write_sleb128(out, 0);
            }
            state.block_depth -= 1;
            out.push(0x0b);
        }
        IrExpr::Block(stmts) => {
            emit_block_expr(stmts, state, out)?;
        }
        IrExpr::Call { callee, args } => {
            let fn_name = match callee.as_ref() {
                IrExpr::Var(n) | IrExpr::Move(n) => n.as_str(),
                _ => {
                    return Err("WASM emitter: indirect function calls not supported".into());
                }
            };
            if fn_name == "assert" {
                let cond = args
                    .first()
                    .ok_or_else(|| "WASM emitter: assert requires condition".to_string())?;
                emit_expr(cond, state, out)?;
                out.push(0x50);
                out.push(0x04);
                out.push(0x40);
                out.push(0x00);
                out.push(0x0b);
                out.push(0x42);
                write_sleb128(out, 0);
                return Ok(());
            }
            if matches!(fn_name, "len" | "str_len" | "list_len") && args.len() == 1 {
                emit_expr(&args[0], state, out)?;
                out.push(0xa7);
                out.push(0x28);
                write_uleb128(out, 2);
                write_uleb128(out, 0);
                out.push(0xad);
                return Ok(());
            }
            if fn_name == "to_float" && args.len() == 1 {
                let ak = infer_expr_kind(&args[0], state);
                emit_expr(&args[0], state, out)?;
                if ak != WasmValKind::Float {
                    out.push(0xb9); // f64.convert_i64_s
                    out.push(0xbd); // i64.reinterpret_f64
                }
                return Ok(());
            }
            if fn_name == "to_int" && args.len() == 1 {
                let ak = infer_expr_kind(&args[0], state);
                emit_expr(&args[0], state, out)?;
                if ak == WasmValKind::Float {
                    out.push(0xbf); // f64.reinterpret_i64
                    out.push(0xb0); // i64.trunc_f64_s
                }
                return Ok(());
            }
            if (fn_name == "host_log" || fn_name == "print") && args.len() == 1 {
                if !state.ctx.enable_host_imports {
                    return Err(format!(
                        "WASM emitter: '{}' requires --wasm-host (enable_host_imports=true)",
                        fn_name
                    ));
                }
                emit_expr(&args[0], state, out)?;
                out.push(0xa7); // i32.wrap_i64
                out.push(0x21); // local.set tmp_ptr_i32
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                // ptr + 4
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x41);
                write_sleb128(out, 4);
                out.push(0x6a);
                // len = i32.load(ptr)
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x28);
                write_uleb128(out, 2);
                write_uleb128(out, 0);
                // call env.nk_host_log
                out.push(0x10);
                write_uleb128(out, state.ctx.fn_host_log as u64);
                // Unit(0)
                out.push(0x42);
                write_sleb128(out, 0);
                return Ok(());
            }
            if fn_name == "host_call" && args.len() == 2 {
                if !state.ctx.enable_host_imports {
                    return Err(
                        "WASM emitter: 'host_call' requires --wasm-host (enable_host_imports=true)"
                            .into(),
                    );
                }
                emit_expr(&args[0], state, out)?;
                out.push(0xa7);
                out.push(0x21);
                write_uleb128(out, state.tmp_ptr_i32 as u64);

                emit_expr(&args[1], state, out)?;
                out.push(0xa7);
                out.push(0x21);
                write_uleb128(out, state.tmp_ptr2_i32 as u64);

                // op_ptr + 4, op_len
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x41);
                write_sleb128(out, 4);
                out.push(0x6a);
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x28);
                write_uleb128(out, 2);
                write_uleb128(out, 0);

                // arg_ptr + 4, arg_len
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr2_i32 as u64);
                out.push(0x41);
                write_sleb128(out, 4);
                out.push(0x6a);
                out.push(0x20);
                write_uleb128(out, state.tmp_ptr2_i32 as u64);
                out.push(0x28);
                write_uleb128(out, 2);
                write_uleb128(out, 0);

                // call env.nk_host_call -> i32 ptr to [len: u32][utf8]
                out.push(0x10);
                write_uleb128(out, state.ctx.fn_host_call as u64);
                out.push(0xad); // i64.extend_i32_u
                return Ok(());
            }
            for a in args {
                emit_expr(a, state, out)?;
            }
            if let Some(&fn_idx) = state.ctx.fn_indices.get(fn_name) {
                out.push(0x10);
                write_uleb128(out, fn_idx as u64);
            } else {
                return Err(format!(
                    "WASM emitter: unsupported external/stdlib call '{}' (pure deterministic WASM has zero ambient capabilities)",
                    fn_name
                ));
            }
        }
        other => {
            return Err(format!(
                "WASM emitter: expression {:?} not supported in pure deterministic WASM target",
                std::mem::discriminant(other)
            ));
        }
    }
    Ok(())
}

fn emit_block_expr(
    stmts: &[IrStmt],
    state: &mut FnEmitState<'_>,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    if let Some((last, prefix)) = stmts.split_last() {
        emit_block(prefix, state, out)?;
        match last {
            IrStmt::Expr(e) => emit_expr(e, state, out)?,
            IrStmt::Return(Some(e)) => {
                emit_expr(e, state, out)?;
                out.push(0x0f);
                out.push(0x42);
                write_sleb128(out, 0);
            }
            _ => {
                emit_block(std::slice::from_ref(last), state, out)?;
                out.push(0x42);
                write_sleb128(out, 0);
            }
        }
    } else {
        out.push(0x42);
        write_sleb128(out, 0);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Internal Linear-Memory Runtime Helpers (Pure WASM 1.0 MVP)
// ---------------------------------------------------------------------------

fn emit_helper_alloc() -> Vec<u8> {
    let mut b = Vec::new();
    write_uleb128(&mut b, 1);
    write_uleb128(&mut b, 4);
    b.push(VALTYPE_I32);

    b.push(0x23);
    write_uleb128(&mut b, GLOBAL_HEAP_PTR as u64);
    b.push(0x21);
    write_uleb128(&mut b, 1);

    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0x20);
    write_uleb128(&mut b, 0);
    b.push(0x6a);
    b.push(0x41);
    write_sleb128(&mut b, 7);
    b.push(0x6a);
    b.push(0x41);
    write_sleb128(&mut b, -8);
    b.push(0x71);
    b.push(0x21);
    write_uleb128(&mut b, 2);

    // Fail-closed unified memory budget check: if new_ptr > __nokyma_max_memory_bytes { unreachable }
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x23);
    write_uleb128(&mut b, GLOBAL_MAX_MEMORY_BYTES as u64);
    b.push(0x4b); // i32.gt_u
    b.push(0x04); // if
    b.push(0x40);
    b.push(0x00); // unreachable
    b.push(0x0b); // end

    b.push(0x3f);
    b.push(0x00);
    b.push(0x41);
    write_sleb128(&mut b, 16);
    b.push(0x74);
    b.push(0x21);
    write_uleb128(&mut b, 3);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x4b);
    b.push(0x04);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x6b);
    b.push(0x41);
    write_sleb128(&mut b, 65535);
    b.push(0x6a);
    b.push(0x41);
    write_sleb128(&mut b, 16);
    b.push(0x76);
    b.push(0x21);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x40);
    b.push(0x00);
    b.push(0x41);
    write_sleb128(&mut b, -1);
    b.push(0x46);
    b.push(0x04);
    b.push(0x40);
    b.push(0x00);
    b.push(0x0b);
    b.push(0x0b);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x24);
    write_uleb128(&mut b, GLOBAL_HEAP_PTR as u64);

    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0x0b);
    b
}

fn emit_helper_str_concat(fn_alloc: u32) -> Vec<u8> {
    let mut b = Vec::new();
    write_uleb128(&mut b, 1);
    write_uleb128(&mut b, 6);
    b.push(VALTYPE_I32);

    b.push(0x20);
    write_uleb128(&mut b, 0);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 2);

    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 3);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x28);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 4);

    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x28);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 5);

    b.push(0x41);
    write_sleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x6a);
    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x6a);
    b.push(0x10);
    write_uleb128(&mut b, fn_alloc as u64);
    b.push(0x21);
    write_uleb128(&mut b, 6);

    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x6a);
    b.push(0x36);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);

    b.push(0x41);
    write_sleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 7);
    b.push(0x02);
    b.push(0x40);
    b.push(0x03);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x4f);
    b.push(0x0d);
    write_uleb128(&mut b, 1);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x6a);
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x6a);
    b.push(0x2d);
    write_uleb128(&mut b, 0);
    write_uleb128(&mut b, 4);
    b.push(0x3a);
    write_uleb128(&mut b, 0);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x41);
    write_sleb128(&mut b, 1);
    b.push(0x6a);
    b.push(0x21);
    write_uleb128(&mut b, 7);
    b.push(0x0c);
    write_uleb128(&mut b, 0);
    b.push(0x0b);
    b.push(0x0b);

    b.push(0x41);
    write_sleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 7);
    b.push(0x02);
    b.push(0x40);
    b.push(0x03);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x4f);
    b.push(0x0d);
    write_uleb128(&mut b, 1);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x6a);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x6a);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x6a);
    b.push(0x2d);
    write_uleb128(&mut b, 0);
    write_uleb128(&mut b, 4);
    b.push(0x3a);
    write_uleb128(&mut b, 0);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x41);
    write_sleb128(&mut b, 1);
    b.push(0x6a);
    b.push(0x21);
    write_uleb128(&mut b, 7);
    b.push(0x0c);
    write_uleb128(&mut b, 0);
    b.push(0x0b);
    b.push(0x0b);

    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0xad);
    b.push(0x0b);
    b
}

fn emit_helper_str_eq() -> Vec<u8> {
    let mut b = Vec::new();
    write_uleb128(&mut b, 1);
    write_uleb128(&mut b, 5);
    b.push(VALTYPE_I32);

    b.push(0x20);
    write_uleb128(&mut b, 0);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 2);

    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 3);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x28);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 4);

    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x28);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 5);

    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x47);
    b.push(0x04);
    b.push(0x40);
    b.push(0x42);
    write_sleb128(&mut b, 0);
    b.push(0x0f);
    b.push(0x0b);

    b.push(0x41);
    write_sleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 6);
    b.push(0x02);
    b.push(0x40);
    b.push(0x03);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x4f);
    b.push(0x0d);
    write_uleb128(&mut b, 1);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x6a);
    b.push(0x2d);
    write_uleb128(&mut b, 0);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x6a);
    b.push(0x2d);
    write_uleb128(&mut b, 0);
    write_uleb128(&mut b, 4);
    b.push(0x47);
    b.push(0x04);
    b.push(0x40);
    b.push(0x42);
    write_sleb128(&mut b, 0);
    b.push(0x0f);
    b.push(0x0b);

    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x41);
    write_sleb128(&mut b, 1);
    b.push(0x6a);
    b.push(0x21);
    write_uleb128(&mut b, 6);
    b.push(0x0c);
    write_uleb128(&mut b, 0);
    b.push(0x0b);
    b.push(0x0b);

    b.push(0x42);
    write_sleb128(&mut b, 1);
    b.push(0x0b);
    b
}

fn emit_helper_list_get() -> Vec<u8> {
    let mut b = Vec::new();
    write_uleb128(&mut b, 1);
    write_uleb128(&mut b, 3);
    b.push(VALTYPE_I32);

    b.push(0x20);
    write_uleb128(&mut b, 0);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 2);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x28);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 3);

    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0x42);
    write_sleb128(&mut b, 0);
    b.push(0x53);
    b.push(0x04);
    b.push(0x40);
    b.push(0x00);
    b.push(0x0b);

    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 4);

    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x4f);
    b.push(0x04);
    b.push(0x40);
    b.push(0x00);
    b.push(0x0b);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x41);
    write_sleb128(&mut b, 3);
    b.push(0x74);
    b.push(0x6a);
    b.push(0x29);
    write_uleb128(&mut b, 3);
    write_uleb128(&mut b, 8);
    b.push(0x0b);
    b
}

fn emit_helper_list_push(fn_alloc: u32) -> Vec<u8> {
    let mut b = Vec::new();
    write_uleb128(&mut b, 1);
    write_uleb128(&mut b, 6);
    b.push(VALTYPE_I32);

    b.push(0x20);
    write_uleb128(&mut b, 0);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 2);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x28);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 3);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x28);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 4);
    b.push(0x21);
    write_uleb128(&mut b, 4);

    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x4f);
    b.push(0x04);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x41);
    write_sleb128(&mut b, 2);
    b.push(0x6c);
    b.push(0x21);
    write_uleb128(&mut b, 6);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x41);
    write_sleb128(&mut b, 4);
    b.push(0x49);
    b.push(0x04);
    b.push(0x40);
    b.push(0x41);
    write_sleb128(&mut b, 4);
    b.push(0x21);
    write_uleb128(&mut b, 6);
    b.push(0x0b);

    b.push(0x41);
    write_sleb128(&mut b, 8);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x41);
    write_sleb128(&mut b, 3);
    b.push(0x74);
    b.push(0x6a);
    b.push(0x10);
    write_uleb128(&mut b, fn_alloc as u64);
    b.push(0x21);
    write_uleb128(&mut b, 5);

    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x36);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 4);

    b.push(0x41);
    write_sleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 7);
    b.push(0x02);
    b.push(0x40);
    b.push(0x03);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x4f);
    b.push(0x0d);
    write_uleb128(&mut b, 1);

    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x41);
    write_sleb128(&mut b, 3);
    b.push(0x74);
    b.push(0x6a);
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x41);
    write_sleb128(&mut b, 3);
    b.push(0x74);
    b.push(0x6a);
    b.push(0x29);
    write_uleb128(&mut b, 3);
    write_uleb128(&mut b, 8);
    b.push(0x37);
    write_uleb128(&mut b, 3);
    write_uleb128(&mut b, 8);

    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x41);
    write_sleb128(&mut b, 1);
    b.push(0x6a);
    b.push(0x21);
    write_uleb128(&mut b, 7);
    b.push(0x0c);
    write_uleb128(&mut b, 0);
    b.push(0x0b);
    b.push(0x0b);

    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x21);
    write_uleb128(&mut b, 2);
    b.push(0x0b);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x41);
    write_sleb128(&mut b, 3);
    b.push(0x74);
    b.push(0x6a);
    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0x37);
    write_uleb128(&mut b, 3);
    write_uleb128(&mut b, 8);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x41);
    write_sleb128(&mut b, 1);
    b.push(0x6a);
    b.push(0x36);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);

    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0xad);
    b.push(0x0b);
    b
}

fn write_section(out: &mut Vec<u8>, sec_id: u8, payload: &[u8]) {
    out.push(sec_id);
    write_uleb128(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

fn write_name(out: &mut Vec<u8>, s: &str) {
    write_uleb128(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn write_uleb128(out: &mut Vec<u8>, mut val: u64) {
    loop {
        let mut byte = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

fn write_sleb128(out: &mut Vec<u8>, mut val: i64) {
    loop {
        let mut byte = (val & 0x7f) as u8;
        val >>= 7;
        let done = (val == 0 && (byte & 0x40) == 0) || (val == -1 && (byte & 0x40) != 0);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}
