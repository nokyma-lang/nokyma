//! Deterministic WebAssembly 1.0 MVP binary emitter (`nokymac build --target wasm`, `#182`).
//!
//! Emits standalone `.wasm` binaries directly from Nokyma `IrModule` with ZERO external
//! dependencies and ZERO ambient capabilities, enforcing deterministic `max_steps` fuel
//! metering via an exported mutable global (`__nokyma_steps`) that traps (`unreachable`)
//! identically to `BytecodeVm` when the step budget is exceeded.

use crate::frontend::ast::{BinaryOp, Literal, UnaryOp};
use crate::ir::{IrExpr, IrFunction, IrModule, IrStmt};
use std::collections::HashMap;

const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6d];
const WASM_VERSION: [u8; 4] = [0x01, 0x00, 0x00, 0x00];

const VALTYPE_I64: u8 = 0x7e;
const SEC_TYPE: u8 = 1;
const SEC_FUNCTION: u8 = 3;
const SEC_GLOBAL: u8 = 6;
const SEC_EXPORT: u8 = 7;
const SEC_CODE: u8 = 10;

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

/// Compiles a pure integer/boolean/control-flow `IrModule` into a valid standalone `.wasm` binary.
pub fn emit_wasm_binary(module: &IrModule, opts: &WasmEmitOptions) -> Result<Vec<u8>, String> {
    if module.functions.is_empty() {
        return Err("WASM emitter: module contains no functions".into());
    }

    let mut fn_indices: HashMap<String, u32> = HashMap::new();
    for (idx, f) in module.functions.iter().enumerate() {
        fn_indices.insert(f.name.clone(), idx as u32);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&WASM_MAGIC);
    out.extend_from_slice(&WASM_VERSION);

    // 1. Type section: one function signature per function (all values lowered as i64)
    let mut type_sec = Vec::new();
    write_uleb128(&mut type_sec, module.functions.len() as u64);
    for f in &module.functions {
        type_sec.push(0x60); // func type
        write_uleb128(&mut type_sec, f.params.len() as u64);
        type_sec.extend(std::iter::repeat_n(VALTYPE_I64, f.params.len()));
        // Always return 1 i64 result (Unit -> 0)
        type_sec.push(1);
        type_sec.push(VALTYPE_I64);
    }
    write_section(&mut out, SEC_TYPE, &type_sec);

    // 2. Function section: maps func i -> type i
    let mut func_sec = Vec::new();
    write_uleb128(&mut func_sec, module.functions.len() as u64);
    for i in 0..module.functions.len() {
        write_uleb128(&mut func_sec, i as u64);
    }
    write_section(&mut out, SEC_FUNCTION, &func_sec);

    // 3. Global section:
    //    global 0: mut i64 = 0 (__nokyma_steps)
    //    global 1: const i64 = max_steps (__nokyma_max_steps)
    let mut glob_sec = Vec::new();
    write_uleb128(&mut glob_sec, 2);
    // global 0 (mut i64 = 0)
    glob_sec.push(VALTYPE_I64);
    glob_sec.push(0x01); // mutable
    glob_sec.push(0x42); // i64.const
    write_sleb128(&mut glob_sec, 0);
    glob_sec.push(0x0b); // end
    // global 1 (const i64 = max_steps)
    glob_sec.push(VALTYPE_I64);
    glob_sec.push(0x00); // immutable
    glob_sec.push(0x42); // i64.const
    write_sleb128(&mut glob_sec, opts.max_steps as i64);
    glob_sec.push(0x0b); // end
    write_section(&mut out, SEC_GLOBAL, &glob_sec);

    // 4. Export section: export all functions + __nokyma_steps global
    let mut exp_sec = Vec::new();
    write_uleb128(&mut exp_sec, (module.functions.len() + 1) as u64);
    for (idx, f) in module.functions.iter().enumerate() {
        write_name(&mut exp_sec, &f.name);
        exp_sec.push(0x00); // func export
        write_uleb128(&mut exp_sec, idx as u64);
    }
    write_name(&mut exp_sec, "__nokyma_steps");
    exp_sec.push(0x03); // global export
    write_uleb128(&mut exp_sec, 0);
    write_section(&mut out, SEC_EXPORT, &exp_sec);

    // 5. Code section
    let mut code_sec = Vec::new();
    write_uleb128(&mut code_sec, module.functions.len() as u64);
    for f in &module.functions {
        let body = emit_function_body(f, &fn_indices)?;
        write_uleb128(&mut code_sec, body.len() as u64);
        code_sec.extend_from_slice(&body);
    }
    write_section(&mut out, SEC_CODE, &code_sec);

    Ok(out)
}

fn emit_function_body(
    f: &IrFunction,
    fn_indices: &HashMap<String, u32>,
) -> Result<Vec<u8>, String> {
    let mut locals: HashMap<String, u32> = HashMap::new();
    for (i, p) in f.params.iter().enumerate() {
        locals.insert(p.name.clone(), i as u32);
    }
    collect_block_locals(&f.body, &mut locals);
    let extra_locals = locals.len().saturating_sub(f.params.len());

    let mut instrs = Vec::new();
    // Charge 1 step on function entry
    emit_fuel_tick(&mut instrs);
    emit_block(&f.body, &locals, fn_indices, &mut instrs)?;
    // Fallback return 0 if block falls through
    instrs.push(0x42); // i64.const 0
    write_sleb128(&mut instrs, 0);
    instrs.push(0x0b); // end function

    let mut body = Vec::new();
    if extra_locals > 0 {
        write_uleb128(&mut body, 1); // 1 local decl group
        write_uleb128(&mut body, extra_locals as u64);
        body.push(VALTYPE_I64);
    } else {
        write_uleb128(&mut body, 0);
    }
    body.extend_from_slice(&instrs);
    Ok(body)
}

fn collect_block_locals(stmts: &[IrStmt], locals: &mut HashMap<String, u32>) {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { name, value, .. } => {
                if !locals.contains_key(name) {
                    let id = locals.len() as u32;
                    locals.insert(name.clone(), id);
                }
                collect_expr_locals(value, locals);
            }
            IrStmt::Assign { target, value } => {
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
        _ => {}
    }
}

/// Emits deterministic fuel accounting:
/// `__nokyma_steps += 1; if __nokyma_steps > __nokyma_max_steps { unreachable }`
fn emit_fuel_tick(out: &mut Vec<u8>) {
    out.push(0x23); // global.get 0
    write_uleb128(out, 0);
    out.push(0x42); // i64.const 1
    write_sleb128(out, 1);
    out.push(0x7c); // i64.add
    out.push(0x24); // global.set 0
    write_uleb128(out, 0);

    out.push(0x23); // global.get 0
    write_uleb128(out, 0);
    out.push(0x23); // global.get 1 (max_steps)
    write_uleb128(out, 1);
    out.push(0x56); // i64.gt_u
    out.push(0x04); // if (void)
    out.push(0x40);
    out.push(0x00); // unreachable (deterministic fuel trap)
    out.push(0x0b); // end if
}

fn emit_block(
    stmts: &[IrStmt],
    locals: &HashMap<String, u32>,
    fn_indices: &HashMap<String, u32>,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { name, value, .. } => {
                emit_expr(value, locals, fn_indices, out)?;
                let idx = *locals
                    .get(name)
                    .ok_or_else(|| format!("WASM emitter: unknown local '{}'", name))?;
                out.push(0x21); // local.set
                write_uleb128(out, idx as u64);
            }
            IrStmt::Assign { target, value } => {
                emit_expr(value, locals, fn_indices, out)?;
                let idx = *locals
                    .get(target)
                    .ok_or_else(|| format!("WASM emitter: unknown local '{}'", target))?;
                out.push(0x21); // local.set
                write_uleb128(out, idx as u64);
            }
            IrStmt::Return(Some(e)) => {
                emit_expr(e, locals, fn_indices, out)?;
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
                emit_expr(condition, locals, fn_indices, out)?;
                out.push(0x50); // i64.eqz -> i32 (1 if cond == 0)
                out.push(0x0d); // br_if 1 ($break)
                write_uleb128(out, 1);
                emit_fuel_tick(out);
                emit_block(body, locals, fn_indices, out)?;
                out.push(0x0c); // br 0 ($cont)
                write_uleb128(out, 0);
                out.push(0x0b); // end loop
                out.push(0x0b); // end block
            }
            IrStmt::Assert { condition, .. } => {
                emit_expr(condition, locals, fn_indices, out)?;
                out.push(0x50); // i64.eqz
                out.push(0x04); // if (void)
                out.push(0x40);
                out.push(0x00); // unreachable
                out.push(0x0b); // end if
            }
            IrStmt::Expr(e) => {
                emit_expr(e, locals, fn_indices, out)?;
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

fn emit_expr(
    expr: &IrExpr,
    locals: &HashMap<String, u32>,
    fn_indices: &HashMap<String, u32>,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    match expr {
        IrExpr::Literal(Literal::Int(n)) => {
            out.push(0x42); // i64.const
            write_sleb128(out, *n);
        }
        IrExpr::Literal(Literal::Bool(b)) => {
            out.push(0x42);
            write_sleb128(out, if *b { 1 } else { 0 });
        }
        IrExpr::Var(name) | IrExpr::Move(name) => {
            let idx = *locals
                .get(name)
                .ok_or_else(|| format!("WASM emitter: unknown variable '{}'", name))?;
            out.push(0x20); // local.get
            write_uleb128(out, idx as u64);
        }
        IrExpr::Unary { op, operand } => match op {
            UnaryOp::Neg => {
                out.push(0x42);
                write_sleb128(out, 0);
                emit_expr(operand, locals, fn_indices, out)?;
                out.push(0x7d); // i64.sub
            }
            UnaryOp::Not => {
                emit_expr(operand, locals, fn_indices, out)?;
                out.push(0x50); // i64.eqz -> i32
                out.push(0xad); // i64.extend_i32_u
            }
        },
        IrExpr::Binary { op, left, right } => {
            emit_expr(left, locals, fn_indices, out)?;
            emit_expr(right, locals, fn_indices, out)?;
            match op {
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
            emit_expr(condition, locals, fn_indices, out)?;
            out.push(0x42);
            write_sleb128(out, 0);
            out.push(0x52); // i64.ne -> i32
            out.push(0x04); // if (result i64)
            out.push(VALTYPE_I64);
            emit_block_expr(then_branch, locals, fn_indices, out)?;
            out.push(0x05); // else
            if let Some(eb) = else_branch {
                emit_block_expr(eb, locals, fn_indices, out)?;
            } else {
                out.push(0x42);
                write_sleb128(out, 0);
            }
            out.push(0x0b); // end if
        }
        IrExpr::Block(stmts) => {
            emit_block_expr(stmts, locals, fn_indices, out)?;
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
                emit_expr(cond, locals, fn_indices, out)?;
                out.push(0x50); // i64.eqz
                out.push(0x04); // if (void)
                out.push(0x40);
                out.push(0x00); // unreachable
                out.push(0x0b); // end if
                out.push(0x42); // push Unit(0)
                write_sleb128(out, 0);
                return Ok(());
            }
            for a in args {
                emit_expr(a, locals, fn_indices, out)?;
            }
            if let Some(&fn_idx) = fn_indices.get(fn_name) {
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
    locals: &HashMap<String, u32>,
    fn_indices: &HashMap<String, u32>,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    if let Some((last, prefix)) = stmts.split_last() {
        emit_block(prefix, locals, fn_indices, out)?;
        match last {
            IrStmt::Expr(e) => emit_expr(e, locals, fn_indices, out)?,
            IrStmt::Return(Some(e)) => {
                emit_expr(e, locals, fn_indices, out)?;
                out.push(0x0f);
                out.push(0x42);
                write_sleb128(out, 0);
            }
            _ => {
                emit_block(std::slice::from_ref(last), locals, fn_indices, out)?;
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
