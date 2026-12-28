//! Deterministic WebAssembly 1.0 MVP binary emitter (`nokymac build --target wasm`, `#182`, `#217`).
//!
//! Emits standalone `.wasm` binaries directly from Nokyma `IrModule` with ZERO external
//! dependencies and ZERO ambient capabilities, enforcing deterministic `max_steps` fuel
//! metering via an exported mutable global (`__nokyma_steps`) that traps (`unreachable`)
//! identically to `BytecodeVm` when the step budget is exceeded.
//!
//! ## Linear Memory ABI (`#217`)
//!
//! All values in parameters, locals, and returns are lowered uniformly as `i64`:
//! - `Int` / `Bool`: signed 64-bit integer / `0 | 1`
//! - `String` pointer (`>= 1024`): `[len: u32 LE @ +0][utf8 bytes @ +4..]`
//! - `List` pointer (`>= 1024`): `[len: u32 LE @ +0][cap: u32 LE @ +4][elem_i: i64 @ +8 + i*8]`
//! - `struct` pointer (`>= 1024`): `[field_0: i64 @ +0][field_1: i64 @ +8]...`
//!
//! Exports:
//! - All user functions `(i64, ...) -> i64`
//! - `memory` (linear memory, 4 initial pages, max 256 pages = 16 MiB)
//! - `__nokyma_steps` (mutable `i64` fuel counter)
//! - `__nokyma_heap_ptr` (mutable `i32` bump-allocator cursor)

use crate::frontend::ast::{BinaryOp, Literal, UnaryOp};
use crate::ir::{IrExpr, IrFunction, IrModule, IrStmt, IrType};
use std::collections::HashMap;

const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6d];
const WASM_VERSION: [u8; 4] = [0x01, 0x00, 0x00, 0x00];

const VALTYPE_I32: u8 = 0x7f;
const VALTYPE_I64: u8 = 0x7e;

const SEC_TYPE: u8 = 1;
const SEC_FUNCTION: u8 = 3;
const SEC_MEMORY: u8 = 5;
const SEC_GLOBAL: u8 = 6;
const SEC_EXPORT: u8 = 7;
const SEC_CODE: u8 = 10;
const SEC_DATA: u8 = 11;

const DATA_BASE_ADDR: u32 = 1024;
const INITIAL_MEM_PAGES: u32 = 4; // 256 KiB
const MAX_MEM_PAGES: u32 = 256; // 16 MiB

const GLOBAL_STEPS: u32 = 0;
const GLOBAL_MAX_STEPS: u32 = 1;
const GLOBAL_HEAP_PTR: u32 = 2;

/// Options controlling deterministic WASM compilation and resource budgets.
#[derive(Debug, Clone)]
pub struct WasmEmitOptions {
    pub max_steps: u64,
}

impl Default for WasmEmitOptions {
    fn default() -> Self {
        Self {
            max_steps: 1_000_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WasmValKind {
    Int,
    Bool,
    String,
    List,
    Struct(String),
    Unknown,
}

struct ModuleContext {
    fn_indices: HashMap<String, u32>,
    fn_ret_kinds: HashMap<String, WasmValKind>,
    string_ptrs: HashMap<String, u32>,
    struct_layouts: HashMap<String, Vec<String>>,
    struct_field_kinds: HashMap<(String, String), WasmValKind>,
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
    tmp_ptr_i32: u32,
    loop_depths: Vec<u32>,
    block_depth: u32,
}

/// Compiles a deterministic `IrModule` (scalars, `String`, `List`, `struct`, control flow)
/// into a valid standalone `.wasm` binary with linear memory and fuel metering.
pub fn emit_wasm_binary(module: &IrModule, opts: &WasmEmitOptions) -> Result<Vec<u8>, String> {
    if module.functions.is_empty() {
        return Err("WASM emitter: module contains no functions".into());
    }

    let n_user = module.functions.len() as u32;
    let mut fn_indices: HashMap<String, u32> = HashMap::new();
    let mut fn_ret_kinds: HashMap<String, WasmValKind> = HashMap::new();
    for (idx, f) in module.functions.iter().enumerate() {
        fn_indices.insert(f.name.clone(), idx as u32);
        fn_ret_kinds.insert(f.name.clone(), ir_type_to_kind(&f.return_type));
    }

    // Collect static string literals and struct layouts across the module.
    let mut string_ptrs: HashMap<String, u32> = HashMap::new();
    let mut data_bytes: Vec<u8> = Vec::new();
    let mut struct_layouts: HashMap<String, Vec<String>> = HashMap::new();
    let mut struct_field_kinds: HashMap<(String, String), WasmValKind> = HashMap::new();

    for f in &module.functions {
        collect_module_metadata_stmts(
            &f.body,
            &mut string_ptrs,
            &mut data_bytes,
            &mut struct_layouts,
            &mut struct_field_kinds,
        );
    }

    let initial_heap_ptr = align8(DATA_BASE_ADDR + data_bytes.len() as u32);

    let ctx = ModuleContext {
        fn_indices,
        fn_ret_kinds,
        string_ptrs,
        struct_layouts,
        struct_field_kinds,
        fn_alloc: n_user,
        fn_str_concat: n_user + 1,
        fn_str_eq: n_user + 2,
        fn_list_get: n_user + 3,
        fn_list_push: n_user + 4,
    };

    let helper_count: u32 = 5;
    let total_funcs = n_user + helper_count;

    let mut out = Vec::new();
    out.extend_from_slice(&WASM_MAGIC);
    out.extend_from_slice(&WASM_VERSION);

    // 1. Type section:
    //    0..n_user-1: user function signatures (i64, ...) -> i64
    //    n_user + 0: $__nk_alloc (i32) -> i32
    //    n_user + 1: $__nk_str_concat (i64, i64) -> i64
    //    n_user + 2: $__nk_str_eq (i64, i64) -> i64
    //    n_user + 3: $__nk_list_get (i64, i64) -> i64
    //    n_user + 4: $__nk_list_push (i64, i64) -> i64
    let mut type_sec = Vec::new();
    write_uleb128(&mut type_sec, total_funcs as u64);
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
    write_section(&mut out, SEC_TYPE, &type_sec);

    // 2. Function section: func i -> type i
    let mut func_sec = Vec::new();
    write_uleb128(&mut func_sec, total_funcs as u64);
    for i in 0..total_funcs {
        write_uleb128(&mut func_sec, i as u64);
    }
    write_section(&mut out, SEC_FUNCTION, &func_sec);

    // 3. Memory section: 1 memory (min=INITIAL_MEM_PAGES, max=MAX_MEM_PAGES)
    let mut mem_sec = Vec::new();
    write_uleb128(&mut mem_sec, 1);
    mem_sec.push(0x01); // limits with max
    write_uleb128(&mut mem_sec, INITIAL_MEM_PAGES as u64);
    write_uleb128(&mut mem_sec, MAX_MEM_PAGES as u64);
    write_section(&mut out, SEC_MEMORY, &mem_sec);

    // 4. Global section:
    //    global 0: mut i64 = 0 (__nokyma_steps)
    //    global 1: const i64 = max_steps (__nokyma_max_steps)
    //    global 2: mut i32 = initial_heap_ptr (__nokyma_heap_ptr)
    let mut glob_sec = Vec::new();
    write_uleb128(&mut glob_sec, 3);
    // global 0
    glob_sec.push(VALTYPE_I64);
    glob_sec.push(0x01);
    glob_sec.push(0x42);
    write_sleb128(&mut glob_sec, 0);
    glob_sec.push(0x0b);
    // global 1
    glob_sec.push(VALTYPE_I64);
    glob_sec.push(0x00);
    glob_sec.push(0x42);
    write_sleb128(&mut glob_sec, opts.max_steps as i64);
    glob_sec.push(0x0b);
    // global 2
    glob_sec.push(VALTYPE_I32);
    glob_sec.push(0x01);
    glob_sec.push(0x41); // i32.const
    write_sleb128(&mut glob_sec, initial_heap_ptr as i64);
    glob_sec.push(0x0b);
    write_section(&mut out, SEC_GLOBAL, &glob_sec);

    // 5. Export section: all user functions + memory + __nokyma_steps + __nokyma_heap_ptr
    let mut exp_sec = Vec::new();
    write_uleb128(&mut exp_sec, (module.functions.len() + 3) as u64);
    for (idx, f) in module.functions.iter().enumerate() {
        write_name(&mut exp_sec, &f.name);
        exp_sec.push(0x00); // func
        write_uleb128(&mut exp_sec, idx as u64);
    }
    write_name(&mut exp_sec, "memory");
    exp_sec.push(0x02); // memory
    write_uleb128(&mut exp_sec, 0);
    write_name(&mut exp_sec, "__nokyma_steps");
    exp_sec.push(0x03); // global
    write_uleb128(&mut exp_sec, GLOBAL_STEPS as u64);
    write_name(&mut exp_sec, "__nokyma_heap_ptr");
    exp_sec.push(0x03); // global
    write_uleb128(&mut exp_sec, GLOBAL_HEAP_PTR as u64);
    write_section(&mut out, SEC_EXPORT, &exp_sec);

    // 6. Code section: user functions + 5 runtime helpers
    let mut code_sec = Vec::new();
    write_uleb128(&mut code_sec, total_funcs as u64);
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

    // 7. Data section: active segment at DATA_BASE_ADDR for static string literals
    if !data_bytes.is_empty() {
        let mut data_sec = Vec::new();
        write_uleb128(&mut data_sec, 1); // 1 segment
        write_uleb128(&mut data_sec, 0); // memory 0 (active)
        data_sec.push(0x41); // i32.const DATA_BASE_ADDR
        write_sleb128(&mut data_sec, DATA_BASE_ADDR as i64);
        data_sec.push(0x0b); // end offset expr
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
            "Bool" => WasmValKind::Bool,
            "String" => WasmValKind::String,
            n if n == "List" || n.starts_with("List<") || n.starts_with('[') => WasmValKind::List,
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
    while data_bytes.len() % 8 != 0 {
        data_bytes.push(0);
    }
    string_ptrs.insert(s.to_string(), ptr);
}

fn collect_module_metadata_stmts(
    stmts: &[IrStmt],
    string_ptrs: &mut HashMap<String, u32>,
    data_bytes: &mut Vec<u8>,
    struct_layouts: &mut HashMap<String, Vec<String>>,
    struct_field_kinds: &mut HashMap<(String, String), WasmValKind>,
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
                );
            }
            IrStmt::Return(Some(e)) => {
                collect_module_metadata_expr(
                    e,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                );
            }
            IrStmt::While { condition, body } => {
                collect_module_metadata_expr(
                    condition,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                );
                collect_module_metadata_stmts(
                    body,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
                );
            }
            IrStmt::Sync(body) => {
                collect_module_metadata_stmts(
                    body,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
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
            );
            collect_module_metadata_expr(
                index,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
            );
        }
        IrExpr::FieldAccess { base, .. } => {
            collect_module_metadata_expr(
                base,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
            );
        }
        IrExpr::Binary { left, right, .. } => {
            collect_module_metadata_expr(
                left,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
            );
            collect_module_metadata_expr(
                right,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
            );
        }
        IrExpr::Unary { operand, .. } => {
            collect_module_metadata_expr(
                operand,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
            );
        }
        IrExpr::Call { callee, args } => {
            collect_module_metadata_expr(
                callee,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
            );
            for a in args {
                collect_module_metadata_expr(
                    a,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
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
            );
            collect_module_metadata_stmts(
                then_branch,
                string_ptrs,
                data_bytes,
                struct_layouts,
                struct_field_kinds,
            );
            if let Some(eb) = else_branch {
                collect_module_metadata_stmts(
                    eb,
                    string_ptrs,
                    data_bytes,
                    struct_layouts,
                    struct_field_kinds,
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
            );
        }
        _ => {}
    }
}

fn quick_expr_kind(expr: &IrExpr) -> WasmValKind {
    match expr {
        IrExpr::Literal(Literal::Int(_)) => WasmValKind::Int,
        IrExpr::Literal(Literal::Bool(_)) => WasmValKind::Bool,
        IrExpr::Literal(Literal::String(_)) => WasmValKind::String,
        IrExpr::ListLiteral(_) => WasmValKind::List,
        IrExpr::StructInit { name, .. } => WasmValKind::Struct(name.clone()),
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
    // Reserve 1 extra i64 scratch local (tmp_val_i64) and 1 i32 scratch local (tmp_ptr_i32)
    let tmp_val_i64 = locals.len() as u32;
    let tmp_ptr_i32 = tmp_val_i64 + 1;

    let mut state = FnEmitState {
        ctx,
        locals,
        local_kinds,
        tmp_val_i64,
        tmp_ptr_i32,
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
    // 2 local declaration groups: (user_i64_extras + 1) of i64, and 1 of i32
    write_uleb128(&mut body, 2);
    write_uleb128(&mut body, (user_i64_extras + 1) as u64);
    body.push(VALTYPE_I64);
    write_uleb128(&mut body, 1);
    body.push(VALTYPE_I32);
    body.extend_from_slice(&instrs);
    Ok(body)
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
        IrExpr::Call { args, .. } => {
            for a in args {
                collect_expr_locals(a, locals);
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
        IrExpr::Literal(Literal::Bool(_)) => WasmValKind::Bool,
        IrExpr::Literal(Literal::String(_)) => WasmValKind::String,
        IrExpr::Var(n) | IrExpr::Move(n) => state
            .local_kinds
            .get(n)
            .cloned()
            .unwrap_or(WasmValKind::Unknown),
        IrExpr::ListLiteral(_) => WasmValKind::List,
        IrExpr::StructInit { name, .. } => WasmValKind::Struct(name.clone()),
        IrExpr::FieldAccess { base, field } => {
            if field == "length" {
                return WasmValKind::Int;
            }
            if let WasmValKind::Struct(sname) = infer_expr_kind(base, state) {
                if let Some(k) = state.ctx.struct_field_kinds.get(&(sname, field.clone())) {
                    return k.clone();
                }
            }
            WasmValKind::Unknown
        }
        IrExpr::Binary { op, left, right } => match op {
            BinaryOp::Add => {
                if infer_expr_kind(left, state) == WasmValKind::String
                    || infer_expr_kind(right, state) == WasmValKind::String
                {
                    WasmValKind::String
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
        },
        IrExpr::Call { callee, .. } => {
            if let IrExpr::Var(n) | IrExpr::Move(n) = callee.as_ref() {
                if n == "len" {
                    return WasmValKind::Int;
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
    out.push(0x23); // global.get 0
    write_uleb128(out, GLOBAL_STEPS as u64);
    out.push(0x42); // i64.const 1
    write_sleb128(out, 1);
    out.push(0x7c); // i64.add
    out.push(0x24); // global.set 0
    write_uleb128(out, GLOBAL_STEPS as u64);

    out.push(0x23); // global.get 0
    write_uleb128(out, GLOBAL_STEPS as u64);
    out.push(0x23); // global.get 1 (max_steps)
    write_uleb128(out, GLOBAL_MAX_STEPS as u64);
    out.push(0x56); // i64.gt_u
    out.push(0x04); // if (void)
    out.push(0x40);
    out.push(0x00); // unreachable (deterministic fuel trap)
    out.push(0x0b); // end if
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
                out.push(0x21); // local.set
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
                out.push(0x21); // local.set
                write_uleb128(out, idx as u64);
            }
            IrStmt::ListPush { target, value } => {
                let idx = *state
                    .locals
                    .get(target)
                    .ok_or_else(|| format!("WASM emitter: unknown list local '{}'", target))?;
                out.push(0x20); // local.get target
                write_uleb128(out, idx as u64);
                emit_expr(value, state, out)?;
                out.push(0x10); // call $__nk_list_push
                write_uleb128(out, state.ctx.fn_list_push as u64);
                out.push(0x21); // local.set target (may have reallocated)
                write_uleb128(out, idx as u64);
            }
            IrStmt::Return(Some(e)) => {
                emit_expr(e, state, out)?;
                out.push(0x0f); // return
            }
            IrStmt::Return(None) => {
                out.push(0x42);
                write_sleb128(out, 0);
                out.push(0x0f);
            }
            IrStmt::While { condition, body } => {
                // block $break { loop $cont { if (!cond) br $break; fuel_tick; body; br $cont } }
                out.push(0x02); // block (void)
                out.push(0x40);
                out.push(0x03); // loop (void)
                out.push(0x40);
                state.block_depth += 2;
                let loop_depth = state.block_depth;
                state.loop_depths.push(loop_depth);

                emit_expr(condition, state, out)?;
                out.push(0x50); // i64.eqz -> i32
                out.push(0x0d); // br_if 1 ($break)
                write_uleb128(out, 1);
                emit_fuel_tick(out);
                emit_block(body, state, out)?;
                out.push(0x0c); // br 0 ($cont)
                write_uleb128(out, 0);

                state.loop_depths.pop();
                state.block_depth -= 2;
                out.push(0x0b); // end loop
                out.push(0x0b); // end block
            }
            IrStmt::Break => {
                let Some(&ld) = state.loop_depths.last() else {
                    return Err("WASM emitter: break outside loop".into());
                };
                let rel = (state.block_depth - ld) + 1;
                out.push(0x0c); // br $break
                write_uleb128(out, rel as u64);
            }
            IrStmt::Continue => {
                let Some(&ld) = state.loop_depths.last() else {
                    return Err("WASM emitter: continue outside loop".into());
                };
                let rel = state.block_depth - ld;
                out.push(0x0c); // br $cont
                write_uleb128(out, rel as u64);
            }
            IrStmt::Assert { condition, .. } => {
                emit_expr(condition, state, out)?;
                out.push(0x50); // i64.eqz
                out.push(0x04); // if (void)
                out.push(0x40);
                out.push(0x00); // unreachable
                out.push(0x0b); // end if
            }
            IrStmt::Expr(e) => {
                emit_expr(e, state, out)?;
                out.push(0x1a); // drop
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

fn emit_expr(expr: &IrExpr, state: &mut FnEmitState<'_>, out: &mut Vec<u8>) -> Result<(), String> {
    match expr {
        IrExpr::Literal(Literal::Int(n)) => {
            out.push(0x42); // i64.const
            write_sleb128(out, *n);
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
            out.push(0x42); // i64.const ptr
            write_sleb128(out, ptr as i64);
        }
        IrExpr::Var(name) | IrExpr::Move(name) => {
            let idx = *state
                .locals
                .get(name)
                .ok_or_else(|| format!("WASM emitter: unknown variable '{}'", name))?;
            out.push(0x20); // local.get
            write_uleb128(out, idx as u64);
        }
        IrExpr::ListLiteral(elems) => {
            for e in elems {
                emit_expr(e, state, out)?;
            }
            let len = elems.len() as u32;
            let cap = len.max(4);
            let total_bytes = 8 + cap * 8;
            out.push(0x41); // i32.const total_bytes
            write_sleb128(out, total_bytes as i64);
            out.push(0x10); // call $__nk_alloc
            write_uleb128(out, state.ctx.fn_alloc as u64);
            out.push(0x21); // local.set tmp_ptr_i32
            write_uleb128(out, state.tmp_ptr_i32 as u64);

            // Store len at +0 and cap at +4
            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0x41);
            write_sleb128(out, len as i64);
            out.push(0x36); // i32.store align=2 offset=0
            write_uleb128(out, 2);
            write_uleb128(out, 0);

            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0x41);
            write_sleb128(out, cap as i64);
            out.push(0x36); // i32.store align=2 offset=4
            write_uleb128(out, 2);
            write_uleb128(out, 4);

            // Pop elements in reverse order into +8 + i*8
            for i in (0..elems.len()).rev() {
                out.push(0x21); // local.set tmp_val_i64
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x20); // local.get tmp_ptr_i32
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x20); // local.get tmp_val_i64
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x37); // i64.store align=3 offset=(8 + i*8)
                write_uleb128(out, 3);
                write_uleb128(out, (8 + i * 8) as u64);
            }

            out.push(0x20); // local.get tmp_ptr_i32
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0xad); // i64.extend_i32_u
        }
        IrExpr::Index { base, index } => {
            emit_expr(base, state, out)?;
            emit_expr(index, state, out)?;
            out.push(0x10); // call $__nk_list_get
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
            // Emit field values in canonical layout order
            for fname in layout {
                if let Some(fexpr) = field_map.get(fname.as_str()) {
                    emit_expr(fexpr, state, out)?;
                } else {
                    out.push(0x42); // i64.const 0 default
                    write_sleb128(out, 0);
                }
            }
            let total_bytes = (layout.len().max(1) * 8) as u32;
            out.push(0x41);
            write_sleb128(out, total_bytes as i64);
            out.push(0x10); // call $__nk_alloc
            write_uleb128(out, state.ctx.fn_alloc as u64);
            out.push(0x21); // local.set tmp_ptr_i32
            write_uleb128(out, state.tmp_ptr_i32 as u64);

            for i in (0..layout.len()).rev() {
                out.push(0x21); // local.set tmp_val_i64
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x20); // local.get tmp_ptr_i32
                write_uleb128(out, state.tmp_ptr_i32 as u64);
                out.push(0x20); // local.get tmp_val_i64
                write_uleb128(out, state.tmp_val_i64 as u64);
                out.push(0x37); // i64.store align=3 offset=(i*8)
                write_uleb128(out, 3);
                write_uleb128(out, (i * 8) as u64);
            }

            out.push(0x20);
            write_uleb128(out, state.tmp_ptr_i32 as u64);
            out.push(0xad); // i64.extend_i32_u
        }
        IrExpr::FieldAccess { base, field } => {
            let base_kind = infer_expr_kind(base, state);
            emit_expr(base, state, out)?;
            out.push(0xa7); // i32.wrap_i64

            // Check struct field first if base is a known struct with that field
            if let WasmValKind::Struct(ref sname) = base_kind {
                if let Some(layout) = state.ctx.struct_layouts.get(sname) {
                    if let Some(fidx) = layout.iter().position(|f| f == field) {
                        out.push(0x29); // i64.load align=3 offset=(fidx*8)
                        write_uleb128(out, 3);
                        write_uleb128(out, (fidx * 8) as u64);
                        return Ok(());
                    }
                }
            }

            // String.length or List.length: both store len: u32 at offset +0
            if field == "length" {
                out.push(0x28); // i32.load align=2 offset=0
                write_uleb128(out, 2);
                write_uleb128(out, 0);
                out.push(0xad); // i64.extend_i32_u
                return Ok(());
            }

            // Fallback: if exactly one struct in the module defines this field name, use its offset
            let matching: Vec<usize> = state
                .ctx
                .struct_layouts
                .values()
                .filter_map(|layout| layout.iter().position(|f| f == field))
                .collect();
            if matching.len() == 1 {
                out.push(0x29); // i64.load align=3 offset=(fidx*8)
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
                out.push(0x42);
                write_sleb128(out, 0);
                emit_expr(operand, state, out)?;
                out.push(0x7d); // i64.sub
            }
            UnaryOp::Not => {
                emit_expr(operand, state, out)?;
                out.push(0x50); // i64.eqz -> i32
                out.push(0xad); // i64.extend_i32_u
            }
        },
        IrExpr::Binary { op, left, right } => {
            let lkind = infer_expr_kind(left, state);
            let rkind = infer_expr_kind(right, state);
            let is_str = lkind == WasmValKind::String || rkind == WasmValKind::String;
            emit_expr(left, state, out)?;
            emit_expr(right, state, out)?;
            match op {
                BinaryOp::Add if is_str => {
                    out.push(0x10); // call $__nk_str_concat
                    write_uleb128(out, state.ctx.fn_str_concat as u64);
                }
                BinaryOp::Eq if is_str => {
                    out.push(0x10); // call $__nk_str_eq
                    write_uleb128(out, state.ctx.fn_str_eq as u64);
                }
                BinaryOp::Neq if is_str => {
                    out.push(0x10); // call $__nk_str_eq
                    write_uleb128(out, state.ctx.fn_str_eq as u64);
                    out.push(0x50); // i64.eqz -> i32
                    out.push(0xad); // i64.extend_i32_u
                }
                BinaryOp::Add => out.push(0x7c), // i64.add
                BinaryOp::Sub => out.push(0x7d), // i64.sub
                BinaryOp::Mul => out.push(0x7e), // i64.mul
                BinaryOp::Div => out.push(0x7f), // i64.div_s
                BinaryOp::Mod => out.push(0x81), // i64.rem_s
                BinaryOp::Eq => {
                    out.push(0x51); // i64.eq -> i32
                    out.push(0xad); // i64.extend_i32_u
                }
                BinaryOp::Neq => {
                    out.push(0x52);
                    out.push(0xad);
                }
                BinaryOp::Lt => {
                    out.push(0x53); // i64.lt_s
                    out.push(0xad);
                }
                BinaryOp::Gt => {
                    out.push(0x55); // i64.gt_s
                    out.push(0xad);
                }
                BinaryOp::Lte => {
                    out.push(0x57); // i64.le_s
                    out.push(0xad);
                }
                BinaryOp::Gte => {
                    out.push(0x59); // i64.ge_s
                    out.push(0xad);
                }
                BinaryOp::And => out.push(0x83), // i64.and
                BinaryOp::Or => out.push(0x84),  // i64.or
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
            out.push(0x52); // i64.ne -> i32
            out.push(0x04); // if (result i64)
            out.push(VALTYPE_I64);
            state.block_depth += 1;
            emit_block_expr(then_branch, state, out)?;
            out.push(0x05); // else
            if let Some(eb) = else_branch {
                emit_block_expr(eb, state, out)?;
            } else {
                out.push(0x42);
                write_sleb128(out, 0);
            }
            state.block_depth -= 1;
            out.push(0x0b); // end if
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
                out.push(0x50); // i64.eqz
                out.push(0x04); // if (void)
                out.push(0x40);
                out.push(0x00); // unreachable
                out.push(0x0b); // end if
                out.push(0x42); // push Unit(0)
                write_sleb128(out, 0);
                return Ok(());
            }
            if fn_name == "len" && args.len() == 1 {
                emit_expr(&args[0], state, out)?;
                out.push(0xa7); // i32.wrap_i64
                out.push(0x28); // i32.load align=2 offset=0
                write_uleb128(out, 2);
                write_uleb128(out, 0);
                out.push(0xad); // i64.extend_i32_u
                return Ok(());
            }
            for a in args {
                emit_expr(a, state, out)?;
            }
            if let Some(&fn_idx) = state.ctx.fn_indices.get(fn_name) {
                out.push(0x10); // call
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

/// `$__nk_alloc(size: i32) -> i32`:
/// 8-byte aligned bump allocator over `__nokyma_heap_ptr` (global 2).
/// Grows linear memory if `end > memory.size * 65536`; traps on OOM.
fn emit_helper_alloc() -> Vec<u8> {
    // param 0: size (i32)
    // local 1: ptr (i32)
    // local 2: end (i32)
    // local 3: cur_bytes (i32)
    // local 4: pages_needed (i32)
    let mut b = Vec::new();
    write_uleb128(&mut b, 1); // 1 local group
    write_uleb128(&mut b, 4); // 4 i32 locals
    b.push(VALTYPE_I32);

    // ptr = global.get GLOBAL_HEAP_PTR
    b.push(0x23);
    write_uleb128(&mut b, GLOBAL_HEAP_PTR as u64);
    b.push(0x21);
    write_uleb128(&mut b, 1);

    // end = (ptr + size + 7) & !7
    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0x20);
    write_uleb128(&mut b, 0);
    b.push(0x6a); // i32.add
    b.push(0x41);
    write_sleb128(&mut b, 7);
    b.push(0x6a); // i32.add
    b.push(0x41);
    write_sleb128(&mut b, -8); // ~7 = -8
    b.push(0x71); // i32.and
    b.push(0x21);
    write_uleb128(&mut b, 2);

    // cur_bytes = memory.size << 16
    b.push(0x3f);
    b.push(0x00);
    b.push(0x41);
    write_sleb128(&mut b, 16);
    b.push(0x74); // i32.shl
    b.push(0x21);
    write_uleb128(&mut b, 3);

    // if (end > cur_bytes) {
    //   pages_needed = ((end - cur_bytes) + 65535) >> 16;
    //   if (memory.grow(pages_needed) == -1) { unreachable }
    // }
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x4b); // i32.gt_u
    b.push(0x04);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x6b); // i32.sub
    b.push(0x41);
    write_sleb128(&mut b, 65535);
    b.push(0x6a); // i32.add
    b.push(0x41);
    write_sleb128(&mut b, 16);
    b.push(0x76); // i32.shr_u
    b.push(0x21);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x40); // memory.grow 0
    b.push(0x00);
    b.push(0x41);
    write_sleb128(&mut b, -1);
    b.push(0x46); // i32.eq
    b.push(0x04);
    b.push(0x40);
    b.push(0x00); // unreachable (OOM)
    b.push(0x0b); // end inner if
    b.push(0x0b); // end outer if

    // global.set GLOBAL_HEAP_PTR = end
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x24);
    write_uleb128(&mut b, GLOBAL_HEAP_PTR as u64);

    // return ptr
    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0x0b); // end func
    b
}

/// `$__nk_str_concat(a: i64, b: i64) -> i64`:
/// Allocates `4 + len_a + len_b`, writes total len, copies bytes of `a` then `b`.
fn emit_helper_str_concat(fn_alloc: u32) -> Vec<u8> {
    // params: 0=a (i64), 1=b (i64)
    // locals (i32): 2=pa, 3=pb, 4=la, 5=lb, 6=out, 7=i
    let mut b = Vec::new();
    write_uleb128(&mut b, 1);
    write_uleb128(&mut b, 6);
    b.push(VALTYPE_I32);

    // pa = i32.wrap_i64(a); pb = i32.wrap_i64(b)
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

    // la = i32.load(pa); lb = i32.load(pb)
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

    // out = alloc(4 + la + lb)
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

    // i32.store(out, la + lb)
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

    // Loop 1: copy la bytes from pa+4+i to out+4+i
    b.push(0x41);
    write_sleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 7); // i = 0
    b.push(0x02);
    b.push(0x40);
    b.push(0x03);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x4f); // i >= la (ge_u)
    b.push(0x0d);
    write_uleb128(&mut b, 1);
    // out[4 + i] = pa[4 + i]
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
    b.push(0x2d); // i32.load8_u align=0 offset=4
    write_uleb128(&mut b, 0);
    write_uleb128(&mut b, 4);
    b.push(0x3a); // i32.store8 align=0 offset=4
    write_uleb128(&mut b, 0);
    write_uleb128(&mut b, 4);
    // i += 1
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

    // Loop 2: copy lb bytes from pb+4+i to out+4+la+i
    b.push(0x41);
    write_sleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 7); // i = 0
    b.push(0x02);
    b.push(0x40);
    b.push(0x03);
    b.push(0x40);
    b.push(0x20);
    write_uleb128(&mut b, 7);
    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x4f); // i >= lb
    b.push(0x0d);
    write_uleb128(&mut b, 1);
    // out[4 + la + i] = pb[4 + i]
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
    // i += 1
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

    // return i64.extend_i32_u(out)
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0xad);
    b.push(0x0b);
    b
}

/// `$__nk_str_eq(a: i64, b: i64) -> i64`:
/// Returns 1 if strings have equal length and identical bytes, else 0.
fn emit_helper_str_eq() -> Vec<u8> {
    // params: 0=a (i64), 1=b (i64)
    // locals (i32): 2=pa, 3=pb, 4=la, 5=lb, 6=i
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

    // if la != lb { return 0 }
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x47); // i32.ne
    b.push(0x04);
    b.push(0x40);
    b.push(0x42);
    write_sleb128(&mut b, 0);
    b.push(0x0f); // return 0
    b.push(0x0b);

    // loop i in 0..la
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
    b.push(0x4f); // i >= la
    b.push(0x0d);
    write_uleb128(&mut b, 1);

    // if pa[4+i] != pb[4+i] { return 0 }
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
    b.push(0x47); // i32.ne
    b.push(0x04);
    b.push(0x40);
    b.push(0x42);
    write_sleb128(&mut b, 0);
    b.push(0x0f);
    b.push(0x0b);

    // i += 1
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

    // return 1
    b.push(0x42);
    write_sleb128(&mut b, 1);
    b.push(0x0b);
    b
}

/// `$__nk_list_get(list: i64, idx: i64) -> i64`:
/// Bounds-checked load of `list[idx]` (traps if `idx < 0 || idx >= len`).
fn emit_helper_list_get() -> Vec<u8> {
    // params: 0=list (i64), 1=idx (i64)
    // locals (i32): 2=ptr, 3=len, 4=i
    let mut b = Vec::new();
    write_uleb128(&mut b, 1);
    write_uleb128(&mut b, 3);
    b.push(VALTYPE_I32);

    // ptr = i32.wrap_i64(list)
    b.push(0x20);
    write_uleb128(&mut b, 0);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 2);

    // len = i32.load(ptr)
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x28);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 0);
    b.push(0x21);
    write_uleb128(&mut b, 3);

    // if idx < 0 { unreachable }
    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0x42);
    write_sleb128(&mut b, 0);
    b.push(0x53); // i64.lt_s
    b.push(0x04);
    b.push(0x40);
    b.push(0x00);
    b.push(0x0b);

    // i = i32.wrap_i64(idx); if i >= len (u) { unreachable }
    b.push(0x20);
    write_uleb128(&mut b, 1);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 4);

    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x4f); // i32.ge_u
    b.push(0x04);
    b.push(0x40);
    b.push(0x00);
    b.push(0x0b);

    // return i64.load(ptr + 8 + i * 8)
    b.push(0x20);
    write_uleb128(&mut b, 2);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x41);
    write_sleb128(&mut b, 3);
    b.push(0x74); // i32.shl (i * 8)
    b.push(0x6a); // ptr + i*8
    b.push(0x29); // i64.load align=3 offset=8
    write_uleb128(&mut b, 3);
    write_uleb128(&mut b, 8);
    b.push(0x0b);
    b
}

/// `$__nk_list_push(list: i64, val: i64) -> i64`:
/// Appends `val` to `list`, growing capacity (2x) if needed, and returns the list pointer.
fn emit_helper_list_push(fn_alloc: u32) -> Vec<u8> {
    // params: 0=list (i64), 1=val (i64)
    // locals (i32): 2=ptr, 3=len, 4=cap, 5=new_ptr, 6=new_cap, 7=i
    let mut b = Vec::new();
    write_uleb128(&mut b, 1);
    write_uleb128(&mut b, 6);
    b.push(VALTYPE_I32);

    // ptr = wrap(list)
    b.push(0x20);
    write_uleb128(&mut b, 0);
    b.push(0xa7);
    b.push(0x21);
    write_uleb128(&mut b, 2);

    // len = i32.load(ptr + 0); cap = i32.load(ptr + 4)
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

    // if len >= cap { grow }
    b.push(0x20);
    write_uleb128(&mut b, 3);
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x4f); // ge_u
    b.push(0x04);
    b.push(0x40);
    // new_cap = if cap < 4 { 4 } else { cap * 2 }
    b.push(0x20);
    write_uleb128(&mut b, 4);
    b.push(0x41);
    write_sleb128(&mut b, 2);
    b.push(0x6c); // cap * 2
    b.push(0x21);
    write_uleb128(&mut b, 6);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x41);
    write_sleb128(&mut b, 4);
    b.push(0x49); // lt_u
    b.push(0x04);
    b.push(0x40);
    b.push(0x41);
    write_sleb128(&mut b, 4);
    b.push(0x21);
    write_uleb128(&mut b, 6);
    b.push(0x0b);

    // new_ptr = alloc(8 + new_cap * 8)
    b.push(0x41);
    write_sleb128(&mut b, 8);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x41);
    write_sleb128(&mut b, 3);
    b.push(0x74); // shl 3
    b.push(0x6a);
    b.push(0x10);
    write_uleb128(&mut b, fn_alloc as u64);
    b.push(0x21);
    write_uleb128(&mut b, 5);

    // store new_cap at new_ptr + 4
    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x20);
    write_uleb128(&mut b, 6);
    b.push(0x36);
    write_uleb128(&mut b, 2);
    write_uleb128(&mut b, 4);

    // copy len i64 elements from ptr+8 to new_ptr+8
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
    b.push(0x4f); // i >= len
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
    b.push(0x29); // i64.load offset=8
    write_uleb128(&mut b, 3);
    write_uleb128(&mut b, 8);
    b.push(0x37); // i64.store offset=8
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

    // ptr = new_ptr
    b.push(0x20);
    write_uleb128(&mut b, 5);
    b.push(0x21);
    write_uleb128(&mut b, 2);
    b.push(0x0b); // end if len >= cap

    // ptr[8 + len*8] = val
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

    // ptr[0] = len + 1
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

    // return i64.extend_i32_u(ptr)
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
