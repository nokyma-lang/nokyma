use super::opcodes::{CompiledFunction, CompiledModule, OpCode};
use crate::ir::{IrExpr, IrFunction, IrModule, IrStmt};
use crate::runtime::vm::concurrency::collect_expr_vars;
use std::collections::HashMap;

pub struct BytecodeCompiler;

impl BytecodeCompiler {
    /// Compila un `IrModule` (ya optimizado con Perceus) a un `CompiledModule` de bytecode plano.
    pub fn compile_module(module: &IrModule) -> Result<CompiledModule, String> {
        Self::compile_with_discard(module, true)
    }

    #[doc(hidden)]
    pub fn compile_with_discard(
        module: &IrModule,
        enabled: bool,
    ) -> Result<CompiledModule, String> {
        let mut function_order = Vec::with_capacity(module.functions.len());
        let mut functions_vec = Vec::with_capacity(module.functions.len());
        let mut fn_index = HashMap::with_capacity(module.functions.len());

        for func in &module.functions {
            let compiled = Self::compile_function(func)?;
            let id = functions_vec.len();
            function_order.push(compiled.name.clone());
            fn_index.insert(compiled.name.clone(), id);
            functions_vec.push(compiled);
        }

        // Resolve direct calls to known user functions into O(1) CallDirect opcodes
        // when the caller uses flat local slots (guaranteeing no local closure variable shadows the callee).
        for func in &mut functions_vec {
            if enabled {
                Self::discard_units(&mut func.code);
            }
            if func.local_count > 0 {
                Self::resolve_direct_calls(&mut func.code, &fn_index);
            }
        }

        let mut functions = HashMap::with_capacity(functions_vec.len());
        for func in &functions_vec {
            functions.insert(func.name.clone(), func.clone());
        }

        Ok(CompiledModule {
            functions,
            function_order,
            functions_vec,
            fn_index,
        })
    }

    // After jump relocation. Keep the original tail intact for other incoming
    // edges and for single stepping across a quota or cancellation boundary.
    fn discard_units(code: &mut [OpCode]) {
        for i in 0..code.len() {
            if !matches!(code[i], OpCode::PushUnit) {
                continue;
            }
            let (pop, extra) = match code.get(i + 1) {
                Some(OpCode::Pop) => (i + 1, 1),
                Some(OpCode::Jump(t)) if matches!(code.get(*t), Some(OpCode::Pop)) => (*t, 2),
                _ => continue,
            };
            code[i] = OpCode::DiscardUnit {
                resume: pop + 1,
                extra,
            };
        }
    }

    fn resolve_direct_calls(code: &mut [OpCode], fn_index: &HashMap<String, usize>) {
        for op in code.iter_mut() {
            match op {
                OpCode::Call { name, arg_count } => {
                    if let Some(&fn_id) = fn_index.get(name.as_str()) {
                        *op = OpCode::CallDirect {
                            fn_id,
                            arg_count: *arg_count,
                        };
                    }
                }
                OpCode::Spawn { chunk, .. } => {
                    Self::resolve_direct_calls(chunk, fn_index);
                }
                _ => {}
            }
        }
    }

    fn compile_function(func: &IrFunction) -> Result<CompiledFunction, String> {
        let mut fc = FunctionCompiler::new();
        fc.compile_block(&func.body, true)?;
        if !matches!(fc.code.last(), Some(OpCode::Return)) {
            fc.emit(OpCode::Return);
        }

        let params: Vec<String> = func.params.iter().map(|p| p.name.clone()).collect();
        let local_count = Self::lower_to_local_slots(&params, &mut fc.code);
        if local_count > 0 {
            Self::optimize_peephole(&mut fc.code);
        }

        Ok(CompiledFunction {
            name: func.name.clone(),
            params,
            is_task: func.is_task,
            local_count,
            code: fc.code,
        })
    }

    /// Peephole fusion pass over local-slot bytecode: fuses hot loop arithmetic and branch patterns
    /// while preserving all jump targets and exact overflow/div-by-zero semantics.
    fn optimize_peephole(code: &mut Vec<OpCode>) {
        use crate::frontend::ast::BinaryOp;
        if code.len() < 4 {
            return;
        }
        // Collect all jump targets so we never fuse across a basic-block boundary.
        let mut jump_targets = std::collections::HashSet::new();
        for op in code.iter() {
            match *op {
                OpCode::Jump(t)
                | OpCode::JumpIfFalse(t)
                | OpCode::JumpIfLocalGeInt(_, _, t)
                | OpCode::JumpIfLocalGeLocal(_, _, t)
                | OpCode::JumpIfLocalLeInt(_, _, t)
                | OpCode::JumpIfLocalGtInt(_, _, t)
                | OpCode::JumpIfLocalGtLocal(_, _, t)
                | OpCode::JumpIfLocalModIntNeqZero(_, _, t)
                | OpCode::TryMatch { fail_jump: t, .. } => {
                    jump_targets.insert(t);
                }
                _ => {}
            }
        }

        let n = code.len();
        let mut out = Vec::with_capacity(n);
        let mut ip_map = vec![0usize; n + 1];
        let mut i = 0usize;

        while i < n {
            ip_map[i] = out.len();

            // 6-op superinstructions:
            // 1) `s = s * m + a` -> MulAddLocalInt(s, m, a)
            // 2) `if (s % k) == 0` -> JumpIfLocalModIntNeqZero(s, k, tgt)
            if i + 5 < n
                && !jump_targets.contains(&(i + 1))
                && !jump_targets.contains(&(i + 2))
                && !jump_targets.contains(&(i + 3))
                && !jump_targets.contains(&(i + 4))
                && !jump_targets.contains(&(i + 5))
            {
                match (
                    &code[i],
                    &code[i + 1],
                    &code[i + 2],
                    &code[i + 3],
                    &code[i + 4],
                    &code[i + 5],
                ) {
                    (
                        OpCode::LoadLocal(s1) | OpCode::MoveLocal(s1),
                        OpCode::PushInt(m),
                        OpCode::Binary(BinaryOp::Mul),
                        OpCode::PushInt(a),
                        OpCode::Binary(BinaryOp::Add),
                        OpCode::StoreLocal(s2),
                    ) if s1 == s2 => {
                        out.push(OpCode::MulAddLocalInt(*s1, *m, *a));
                        for k in 1..=5 {
                            ip_map[i + k] = out.len();
                        }
                        i += 6;
                        continue;
                    }
                    (
                        OpCode::LoadLocal(s),
                        OpCode::PushInt(k),
                        OpCode::Binary(BinaryOp::Mod),
                        OpCode::PushInt(0),
                        OpCode::Binary(BinaryOp::Eq),
                        OpCode::JumpIfFalse(tgt),
                    ) => {
                        out.push(OpCode::JumpIfLocalModIntNeqZero(*s, *k, *tgt));
                        for k_off in 1..=5 {
                            ip_map[i + k_off] = out.len();
                        }
                        i += 6;
                        continue;
                    }
                    _ => {}
                }
            }

            // 4-op superinstructions
            if i + 3 < n
                && !jump_targets.contains(&(i + 1))
                && !jump_targets.contains(&(i + 2))
                && !jump_targets.contains(&(i + 3))
            {
                match (&code[i], &code[i + 1], &code[i + 2], &code[i + 3]) {
                    (
                        OpCode::LoadLocal(s1) | OpCode::MoveLocal(s1),
                        OpCode::PushInt(k),
                        OpCode::Binary(BinaryOp::Add),
                        OpCode::StoreLocal(s2),
                    ) if s1 == s2 => {
                        out.push(OpCode::IncLocal(*s1, *k));
                        ip_map[i + 1] = out.len();
                        ip_map[i + 2] = out.len();
                        ip_map[i + 3] = out.len();
                        i += 4;
                        continue;
                    }
                    (
                        OpCode::LoadLocal(s1) | OpCode::MoveLocal(s1),
                        OpCode::PushInt(k),
                        OpCode::Binary(BinaryOp::Sub),
                        OpCode::StoreLocal(s2),
                    ) if s1 == s2 => {
                        if let Some(neg) = k.checked_neg() {
                            out.push(OpCode::IncLocal(*s1, neg));
                            ip_map[i + 1] = out.len();
                            ip_map[i + 2] = out.len();
                            ip_map[i + 3] = out.len();
                            i += 4;
                            continue;
                        }
                    }
                    (
                        OpCode::LoadLocal(s1) | OpCode::MoveLocal(s1),
                        OpCode::PushInt(k),
                        OpCode::Binary(BinaryOp::Div),
                        OpCode::StoreLocal(s2),
                    ) if s1 == s2 => {
                        out.push(OpCode::DivLocalInt(*s1, *k));
                        ip_map[i + 1] = out.len();
                        ip_map[i + 2] = out.len();
                        ip_map[i + 3] = out.len();
                        i += 4;
                        continue;
                    }
                    (
                        OpCode::LoadLocal(s1) | OpCode::MoveLocal(s1),
                        OpCode::LoadLocal(s2) | OpCode::MoveLocal(s2),
                        OpCode::Binary(BinaryOp::Add),
                        OpCode::StoreLocal(dst),
                    ) if s1 == dst => {
                        out.push(OpCode::AddLocalLocal(*dst, *s2));
                        ip_map[i + 1] = out.len();
                        ip_map[i + 2] = out.len();
                        ip_map[i + 3] = out.len();
                        i += 4;
                        continue;
                    }
                    (
                        OpCode::LoadLocal(s),
                        OpCode::PushInt(k),
                        OpCode::Binary(BinaryOp::Lt),
                        OpCode::JumpIfFalse(tgt),
                    ) => {
                        out.push(OpCode::JumpIfLocalGeInt(*s, *k, *tgt));
                        ip_map[i + 1] = out.len();
                        ip_map[i + 2] = out.len();
                        ip_map[i + 3] = out.len();
                        i += 4;
                        continue;
                    }
                    (
                        OpCode::LoadLocal(a),
                        OpCode::LoadLocal(b),
                        OpCode::Binary(BinaryOp::Lt),
                        OpCode::JumpIfFalse(tgt),
                    ) => {
                        out.push(OpCode::JumpIfLocalGeLocal(*a, *b, *tgt));
                        ip_map[i + 1] = out.len();
                        ip_map[i + 2] = out.len();
                        ip_map[i + 3] = out.len();
                        i += 4;
                        continue;
                    }
                    (
                        OpCode::LoadLocal(s),
                        OpCode::PushInt(k),
                        OpCode::Binary(BinaryOp::Gt),
                        OpCode::JumpIfFalse(tgt),
                    ) => {
                        out.push(OpCode::JumpIfLocalLeInt(*s, *k, *tgt));
                        ip_map[i + 1] = out.len();
                        ip_map[i + 2] = out.len();
                        ip_map[i + 3] = out.len();
                        i += 4;
                        continue;
                    }
                    (
                        OpCode::LoadLocal(s),
                        OpCode::PushInt(k),
                        OpCode::Binary(BinaryOp::Lte),
                        OpCode::JumpIfFalse(tgt),
                    ) => {
                        out.push(OpCode::JumpIfLocalGtInt(*s, *k, *tgt));
                        ip_map[i + 1] = out.len();
                        ip_map[i + 2] = out.len();
                        ip_map[i + 3] = out.len();
                        i += 4;
                        continue;
                    }
                    (
                        OpCode::LoadLocal(a),
                        OpCode::LoadLocal(b),
                        OpCode::Binary(BinaryOp::Lte),
                        OpCode::JumpIfFalse(tgt),
                    ) => {
                        out.push(OpCode::JumpIfLocalGtLocal(*a, *b, *tgt));
                        ip_map[i + 1] = out.len();
                        ip_map[i + 2] = out.len();
                        ip_map[i + 3] = out.len();
                        i += 4;
                        continue;
                    }
                    _ => {}
                }
            }
            out.push(code[i].clone());
            i += 1;
        }
        ip_map[n] = out.len();

        // Remap jump targets to compacted instruction indices.
        for op in &mut out {
            match op {
                OpCode::Jump(t)
                | OpCode::JumpIfFalse(t)
                | OpCode::JumpIfLocalGeInt(_, _, t)
                | OpCode::JumpIfLocalGeLocal(_, _, t)
                | OpCode::JumpIfLocalLeInt(_, _, t)
                | OpCode::JumpIfLocalGtInt(_, _, t)
                | OpCode::JumpIfLocalGtLocal(_, _, t)
                | OpCode::JumpIfLocalModIntNeqZero(_, _, t)
                | OpCode::TryMatch { fail_jump: t, .. }
                    if *t <= n =>
                {
                    *t = ip_map[*t];
                }
                _ => {}
            }
        }
        *code = out;
    }

    fn lower_to_local_slots(params: &[String], code: &mut [OpCode]) -> usize {
        // Always specialize integer and string literals to PushInt(i64) / compile-time interned PushStr(Arc<String>)
        for op in code.iter_mut() {
            match op {
                OpCode::PushConst(crate::frontend::ast::Literal::Int(n)) => {
                    *op = OpCode::PushInt(*n);
                }
                OpCode::PushConst(crate::frontend::ast::Literal::String(s)) => {
                    *op = OpCode::PushStr(crate::runtime::vm::intern_str(s));
                }
                _ => {}
            }
        }

        // Only lower to flat local slots when no dynamic env features are present in this function.
        let mut var_names: std::collections::HashSet<&str> =
            params.iter().map(|s| s.as_str()).collect();
        for op in code.iter() {
            match op {
                OpCode::Spawn { .. }
                | OpCode::TryMatch { .. }
                | OpCode::EndMatchArm
                | OpCode::ListPush(_) => return 0,
                OpCode::StoreLet(n) | OpCode::StoreAssign(n) => {
                    var_names.insert(n.as_str());
                }
                _ => {}
            }
        }
        // If any Call targets a local variable (closure call), keep HashMap env for simplicity.
        for op in code.iter() {
            if let OpCode::Call { name, .. } = op
                && var_names.contains(name.as_str())
            {
                return 0;
            }
        }

        let mut slot_map: HashMap<String, usize> = HashMap::new();
        for p in params {
            let id = slot_map.len();
            slot_map.entry(p.clone()).or_insert(id);
        }
        let mut get_slot = |name: &str| -> usize {
            if let Some(&id) = slot_map.get(name) {
                id
            } else {
                let id = slot_map.len();
                slot_map.insert(name.to_string(), id);
                id
            }
        };

        for op in code.iter_mut() {
            match op {
                OpCode::LoadVar(n) => {
                    let s = get_slot(n);
                    *op = OpCode::LoadLocal(s);
                }
                OpCode::MoveVar(n) => {
                    let s = get_slot(n);
                    *op = OpCode::MoveLocal(s);
                }
                OpCode::StoreLet(n) | OpCode::StoreAssign(n) => {
                    let s = get_slot(n);
                    *op = OpCode::StoreLocal(s);
                }
                OpCode::Drop(n) => {
                    let s = get_slot(n);
                    *op = OpCode::DropLocal(s);
                }
                _ => {}
            }
        }

        slot_map.len()
    }
}

struct LoopContext {
    continue_target: usize,
    break_jumps: Vec<usize>,
    match_depth: usize,
    sync_depth: usize,
}

struct FunctionCompiler {
    code: Vec<OpCode>,
    loop_stack: Vec<LoopContext>,
    match_depth: usize,
    sync_depth: usize,
}

impl FunctionCompiler {
    fn new() -> Self {
        Self {
            code: Vec::new(),
            loop_stack: Vec::new(),
            match_depth: 0,
            sync_depth: 0,
        }
    }

    fn emit(&mut self, op: OpCode) -> usize {
        let idx = self.code.len();
        self.code.push(op);
        idx
    }

    fn patch_jump(&mut self, idx: usize, target: usize) {
        match &mut self.code[idx] {
            OpCode::Jump(t) | OpCode::JumpIfFalse(t) => *t = target,
            OpCode::TryMatch { fail_jump, .. } => *fail_jump = target,
            other => panic!("Intento de parchear instrucción sin salto: {:?}", other),
        }
    }

    /// Compila un bloque de sentencias.
    /// Si `keep_value` es `true`, deja exactamente 1 valor en la pila al finalizar el bloque.
    /// Si `keep_value` es `false`, deja 0 valores netos en la pila.
    fn compile_block(&mut self, stmts: &[IrStmt], keep_value: bool) -> Result<(), String> {
        if stmts.is_empty() {
            if keep_value {
                self.emit(OpCode::PushUnit);
            }
            return Ok(());
        }

        let last_idx = stmts.len() - 1;
        for (i, stmt) in stmts.iter().enumerate() {
            let keep = keep_value && i == last_idx;
            self.compile_stmt(stmt, keep)?;
        }
        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &IrStmt, keep_value: bool) -> Result<(), String> {
        match stmt {
            IrStmt::Let { name, value } => {
                self.compile_expr(value)?;
                self.emit(OpCode::StoreLet(name.clone()));
                if keep_value {
                    self.emit(OpCode::PushUnit);
                }
            }
            IrStmt::Assign { target, value } => {
                self.compile_expr(value)?;
                self.emit(OpCode::StoreAssign(target.clone()));
                if keep_value {
                    self.emit(OpCode::PushUnit);
                }
            }
            IrStmt::ListPush { target, value } => {
                self.compile_expr(value)?;
                self.emit(OpCode::ListPush(target.clone()));
                if keep_value {
                    self.emit(OpCode::PushUnit);
                }
            }
            IrStmt::While { condition, body } => {
                let loop_start = self.code.len();
                self.compile_expr(condition)?;
                let exit_jump = self.emit(OpCode::JumpIfFalse(0));

                self.loop_stack.push(LoopContext {
                    continue_target: loop_start,
                    break_jumps: Vec::new(),
                    match_depth: self.match_depth,
                    sync_depth: self.sync_depth,
                });

                self.compile_block(body, false)?;
                self.emit(OpCode::Jump(loop_start));

                let after_loop = self.code.len();
                self.patch_jump(exit_jump, after_loop);

                if let Some(ctx) = self.loop_stack.pop() {
                    for brk in ctx.break_jumps {
                        self.patch_jump(brk, after_loop);
                    }
                }

                if keep_value {
                    self.emit(OpCode::PushUnit);
                }
            }
            IrStmt::Break => {
                let (unwind_match, unwind_sync) = {
                    let ctx = self.loop_stack.last().ok_or_else(|| {
                        "'break' fuera de un bucle al compilar bytecode".to_string()
                    })?;
                    (
                        self.match_depth.saturating_sub(ctx.match_depth),
                        self.sync_depth.saturating_sub(ctx.sync_depth),
                    )
                };
                for _ in 0..unwind_match {
                    self.emit(OpCode::EndMatchArm);
                }
                for _ in 0..unwind_sync {
                    self.emit(OpCode::ExitSync);
                }
                let jmp_idx = self.emit(OpCode::Jump(0));
                if let Some(ctx) = self.loop_stack.last_mut() {
                    ctx.break_jumps.push(jmp_idx);
                }
            }
            IrStmt::Continue => {
                let (target, unwind_match, unwind_sync) = {
                    let ctx = self.loop_stack.last().ok_or_else(|| {
                        "'continue' fuera de un bucle al compilar bytecode".to_string()
                    })?;
                    (
                        ctx.continue_target,
                        self.match_depth.saturating_sub(ctx.match_depth),
                        self.sync_depth.saturating_sub(ctx.sync_depth),
                    )
                };
                for _ in 0..unwind_match {
                    self.emit(OpCode::EndMatchArm);
                }
                for _ in 0..unwind_sync {
                    self.emit(OpCode::ExitSync);
                }
                self.emit(OpCode::Jump(target));
            }
            IrStmt::Expr(expr) => {
                self.compile_expr(expr)?;
                if !keep_value {
                    self.emit(OpCode::Pop);
                }
            }
            IrStmt::Return(opt_expr) => {
                match opt_expr {
                    Some(expr) => self.compile_expr(expr)?,
                    None => {
                        self.emit(OpCode::PushUnit);
                    }
                }
                for _ in 0..self.match_depth {
                    self.emit(OpCode::EndMatchArm);
                }
                for _ in 0..self.sync_depth {
                    self.emit(OpCode::ExitSync);
                }
                self.emit(OpCode::Return);
            }
            IrStmt::Dup(name) => {
                self.emit(OpCode::Dup(name.clone()));
                if keep_value {
                    self.emit(OpCode::PushUnit);
                }
            }
            IrStmt::Drop(name) => {
                self.emit(OpCode::Drop(name.clone()));
                if keep_value {
                    self.emit(OpCode::PushUnit);
                }
            }
            IrStmt::Assert { condition, message } => {
                self.compile_expr(condition)?;
                self.emit(OpCode::Assert(message.clone()));
                if keep_value {
                    self.emit(OpCode::PushUnit);
                }
            }
            IrStmt::Spawn(expr) => {
                let mut needed: HashMap<String, bool> = HashMap::new();
                collect_expr_vars(expr, &mut needed);
                let mut captures: Vec<(String, bool)> = needed.into_iter().collect();
                captures.sort_by(|a, b| a.0.cmp(&b.0));

                let mut child_compiler = FunctionCompiler::new();
                child_compiler.compile_expr(expr)?;
                child_compiler.emit(OpCode::Return);

                self.emit(OpCode::Spawn {
                    chunk: child_compiler.code,
                    captures,
                });
                if keep_value {
                    self.emit(OpCode::PushUnit);
                }
            }
            IrStmt::Sync(inner) => {
                self.emit(OpCode::EnterSync);
                self.sync_depth += 1;
                self.compile_block(inner, keep_value)?;
                self.sync_depth -= 1;
                self.emit(OpCode::ExitSync);
            }
        }
        Ok(())
    }

    /// Compila una expresión dejando exactamente 1 valor en la cima de la pila.
    fn compile_expr(&mut self, expr: &IrExpr) -> Result<(), String> {
        match expr {
            IrExpr::Literal(lit) => {
                self.emit(OpCode::PushConst(lit.clone()));
            }
            IrExpr::Var(name) => {
                self.emit(OpCode::LoadVar(name.clone()));
            }
            IrExpr::Move(name) => {
                self.emit(OpCode::MoveVar(name.clone()));
            }
            IrExpr::FieldAccess { base, field } => {
                self.compile_expr(base)?;
                self.emit(OpCode::GetField(field.clone()));
            }
            IrExpr::Call { callee, args } => {
                let func_name = match &**callee {
                    IrExpr::Var(n) | IrExpr::Move(n) => n.clone(),
                    _ => {
                        return Err(
                            "Solo soportamos llamadas directas en el compilador de bytecode".into(),
                        );
                    }
                };
                for arg in args {
                    self.compile_expr(arg)?;
                }
                self.emit(OpCode::Call {
                    name: func_name,
                    arg_count: args.len(),
                });
            }
            IrExpr::Unary { op, operand } => {
                self.compile_expr(operand)?;
                self.emit(OpCode::Unary(op.clone()));
            }
            IrExpr::Binary { op, left, right } => {
                self.compile_expr(left)?;
                self.compile_expr(right)?;
                self.emit(OpCode::Binary(op.clone()));
            }
            IrExpr::StructInit { name, fields } => {
                let mut field_names = Vec::with_capacity(fields.len());
                for (field_name, field_expr) in fields {
                    self.compile_expr(field_expr)?;
                    field_names.push(field_name.clone());
                }
                self.emit(OpCode::MakeStruct {
                    name: name.clone(),
                    fields: field_names,
                });
            }
            IrExpr::ListLiteral(elements) => {
                for elem in elements {
                    self.compile_expr(elem)?;
                }
                self.emit(OpCode::MakeList(elements.len()));
            }
            IrExpr::Index { base, index } => {
                self.compile_expr(base)?;
                self.compile_expr(index)?;
                self.emit(OpCode::IndexGet);
            }
            IrExpr::EnumInit {
                enum_name,
                variant,
                args,
            } => {
                for arg in args {
                    self.compile_expr(arg)?;
                }
                self.emit(OpCode::MakeEnum {
                    enum_name: enum_name.clone(),
                    variant: variant.clone(),
                    arg_count: args.len(),
                });
            }
            IrExpr::Block(stmts) => {
                self.compile_block(stmts, true)?;
            }
            IrExpr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.compile_expr(condition)?;
                let jump_to_else = self.emit(OpCode::JumpIfFalse(0));
                self.compile_block(then_branch, true)?;
                let jump_to_end = self.emit(OpCode::Jump(0));

                let else_start = self.code.len();
                self.patch_jump(jump_to_else, else_start);

                if let Some(else_b) = else_branch {
                    self.compile_block(else_b, true)?;
                } else {
                    self.emit(OpCode::PushUnit);
                }

                let end_ip = self.code.len();
                self.patch_jump(jump_to_end, end_ip);
            }
            IrExpr::Match { target, arms } => {
                self.compile_expr(target)?;
                let mut end_jumps = Vec::with_capacity(arms.len());

                for arm in arms {
                    let try_idx = self.emit(OpCode::TryMatch {
                        pattern: arm.pattern.clone(),
                        fail_jump: 0,
                    });
                    self.match_depth += 1;
                    self.compile_block(&arm.body, true)?;
                    self.match_depth -= 1;
                    self.emit(OpCode::EndMatchArm);
                    end_jumps.push(self.emit(OpCode::Jump(0)));

                    let next_arm_ip = self.code.len();
                    self.patch_jump(try_idx, next_arm_ip);
                }

                // Fallback si ninguna rama coincidió: sacamos target y lanzamos Trap
                self.emit(OpCode::Pop);
                self.emit(OpCode::Trap(
                    "Ninguna rama del 'match' coincidió en tiempo de ejecución".into(),
                ));

                let end_ip = self.code.len();
                for jmp in end_jumps {
                    self.patch_jump(jmp, end_ip);
                }
            }
            IrExpr::Closure { fn_name, captures } => {
                for cap in captures {
                    self.emit(OpCode::LoadVar(cap.clone()));
                }
                self.emit(OpCode::MakeClosure {
                    fn_name: fn_name.clone(),
                    capture_count: captures.len(),
                });
            }
        }
        Ok(())
    }
}
