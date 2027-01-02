use super::opcodes::{CompiledModule, OpCode};
use crate::frontend::ast::Literal;
use crate::runtime::vm::{
    BudgetResource, BudgetSnapshot, MemoryStats, ResourceBudget, TrackedList, TrackedMap, Value,
    VmLimits, budget, builtins, concurrency, match_eval, ops,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

type SavedBindings = Vec<(String, Option<Value>)>;

const MAX_TRACE_VARS: usize = 2048;

#[derive(Debug, Clone)]
enum CallFrameId {
    Fn(usize),
    Named(String),
}

/// Máquina Virtual de pila de alto rendimiento (Bytecode VM v1.0+) de Nokyma.
/// Comparte `Value`, `MemoryStats`, `VmLimits`, stdlib y concurrencia Share-Nothing con la VM IR.
pub struct BytecodeVm {
    module: Arc<CompiledModule>,
    env: HashMap<String, Value>,
    env_pool: Vec<HashMap<String, Value>>,
    locals_pool: Vec<Vec<Value>>,
    stack_pool: Vec<Vec<Value>>,
    sync_stack: Vec<Vec<concurrency::TaskHandle>>,
    cancellation: concurrency::CancellationToken,
    match_saved_stack: Vec<SavedBindings>,
    call_stack: Vec<String>,
    call_stack_ids: Vec<CallFrameId>,
    profiling_enabled: bool,
    fn_profiles: HashMap<String, (u64, u128)>,
    #[cfg(feature = "bench-counters")]
    opcode_counts: Option<Box<[u64; super::opcodes::NAMES.len()]>>,
    stats: MemoryStats,
    limits: VmLimits,
    budget: Option<Arc<ResourceBudget>>,
}

impl BytecodeVm {
    pub fn new(module: CompiledModule) -> Self {
        Self::from_shared(Arc::new(module))
    }

    /// Share only immutable bytecode. Each instance owns fresh execution state.
    pub fn from_shared(module: Arc<CompiledModule>) -> Self {
        Self {
            module,
            env: HashMap::new(),
            env_pool: Vec::with_capacity(16),
            locals_pool: Vec::with_capacity(16),
            stack_pool: Vec::with_capacity(16),
            sync_stack: Vec::new(),
            cancellation: concurrency::CancellationToken::new_root(),
            match_saved_stack: Vec::new(),
            call_stack: Vec::new(),
            call_stack_ids: Vec::with_capacity(32),
            profiling_enabled: false,
            fn_profiles: HashMap::new(),
            #[cfg(feature = "bench-counters")]
            opcode_counts: None,
            stats: MemoryStats::default(),
            limits: VmLimits::default(),
            budget: None,
        }
    }

    #[cfg(feature = "bench-counters")]
    pub fn enable_opcode_counts(&mut self) {
        self.opcode_counts = Some(Box::new([0; super::opcodes::NAMES.len()]));
    }

    #[cfg(feature = "bench-counters")]
    pub fn opcode_counts(&self) -> Option<std::collections::BTreeMap<&'static str, u64>> {
        let counts = self.opcode_counts.as_ref()?;
        Some(
            super::opcodes::NAMES
                .iter()
                .copied()
                .zip(counts.iter().copied())
                .filter(|(_, count)| *count > 0)
                .collect(),
        )
    }

    pub fn with_limits(mut self, limits: VmLimits) -> Self {
        self.limits = limits;
        self
    }

    pub fn with_profiling(mut self, enabled: bool) -> Self {
        self.profiling_enabled = enabled;
        self
    }

    fn new_for_thread(
        module: Arc<CompiledModule>,
        env: HashMap<String, Value>,
        limits: VmLimits,
        budget: Option<Arc<ResourceBudget>>,
        cancellation: concurrency::CancellationToken,
    ) -> Self {
        Self {
            module,
            env,
            env_pool: Vec::with_capacity(8),
            locals_pool: Vec::with_capacity(8),
            stack_pool: Vec::with_capacity(8),
            sync_stack: vec![Vec::new()],
            cancellation,
            match_saved_stack: Vec::new(),
            call_stack: Vec::new(),
            call_stack_ids: Vec::with_capacity(16),
            profiling_enabled: false,
            fn_profiles: HashMap::new(),
            #[cfg(feature = "bench-counters")]
            opcode_counts: None,
            stats: MemoryStats::default(),
            limits,
            budget,
        }
    }

    pub fn memory_stats(&self) -> &MemoryStats {
        &self.stats
    }

    /// Returns a snapshot of the aggregate execution resource budget if enabled.
    pub fn budget_snapshot(&self) -> Option<BudgetSnapshot> {
        self.budget.as_ref().map(|b| b.snapshot())
    }

    /// Returns the active call stack (outermost -> innermost) captured on runtime failure.
    pub fn stack_trace(&self) -> &[String] {
        &self.call_stack
    }

    fn materialize_call_stack(&mut self) {
        self.call_stack.clear();
        for frame in &self.call_stack_ids {
            match frame {
                CallFrameId::Fn(id) => {
                    if let Some(f) = self.module.functions_vec.get(*id) {
                        self.call_stack.push(f.name.clone());
                    }
                }
                CallFrameId::Named(n) => self.call_stack.push(n.clone()),
            }
        }
    }

    /// Returns per-function profiling stats `(fn_name, call_count, total_ns)` sorted by descending time.
    pub fn profile_report(&self) -> Vec<(String, u64, u128)> {
        let mut out: Vec<(String, u64, u128)> = self
            .fn_profiles
            .iter()
            .map(|(k, (c, ns))| (k.clone(), *c, *ns))
            .collect();
        out.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        out
    }

    pub fn execute_function(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String> {
        let func = self
            .module
            .functions
            .get(name)
            .cloned()
            .ok_or_else(|| format!("Función '{}' no encontrada en módulo bytecode", name))?;

        self.env.clear();
        self.sync_stack.clear();
        self.sync_stack.push(Vec::new());
        self.cancellation = concurrency::CancellationToken::new_root();
        self.match_saved_stack.clear();
        self.call_stack.clear();
        self.call_stack_ids.clear();
        self.fn_profiles.clear();
        self.stats = MemoryStats::default();
        self.budget = self.limits.max_memory_bytes.map(ResourceBudget::new);
        #[cfg(feature = "bench-counters")]
        if let Some(counts) = &mut self.opcode_counts {
            counts.fill(0);
        }

        let mut root_locals = if func.local_count > 0 {
            let mut v = vec![Value::Unit; func.local_count];
            for (i, val) in args.into_iter().enumerate() {
                if i < v.len() {
                    v[i] = val;
                }
            }
            v
        } else {
            for (i, param) in func.params.iter().enumerate() {
                if let Some(val) = args.get(i) {
                    self.env.insert(param.clone(), val.clone());
                }
            }
            Vec::new()
        };

        if let Some(&fn_id) = self.module.fn_index.get(name) {
            self.call_stack_ids.push(CallFrameId::Fn(fn_id));
        } else {
            self.call_stack_ids
                .push(CallFrameId::Named(name.to_string()));
        }
        let t0 = if self.profiling_enabled {
            Some(Instant::now())
        } else {
            None
        };
        let exec_res = self.run_code(&func.code, &mut root_locals);
        if let Some(start) = t0 {
            let entry = self.fn_profiles.entry(name.to_string()).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += start.elapsed().as_nanos();
        }
        if exec_res.is_err() {
            self.materialize_call_stack();
            for scope in &self.sync_stack {
                concurrency::cancel_all(scope);
            }
            self.cancellation.cancel();
        }
        let mut join_res: Result<concurrency::JoinSummary, concurrency::ExecutionError> =
            Ok(concurrency::JoinSummary::default());
        while let Some(handles) = self.sync_stack.pop() {
            if let Err(e) = concurrency::join_all(handles)
                && join_res.is_ok()
            {
                join_res = Err(e);
            }
        }
        // Release all root frame bindings immediately so live reservations
        // reflect only the returned value (or zero on error/primitive return).
        drop(root_locals);
        self.env.clear();
        self.match_saved_stack.clear();

        let val = match exec_res {
            Ok(value) => value,
            Err(concurrency::ExecutionError::Runtime(error)) => return Err(error),
            Err(concurrency::ExecutionError::Cancelled) => {
                return match join_res {
                    Err(concurrency::ExecutionError::Runtime(error)) => Err(error),
                    _ => Err("Ejecución cancelada".into()),
                };
            }
        };
        if let Err(concurrency::ExecutionError::Runtime(error)) = join_res {
            return Err(error);
        }
        if self.cancellation.is_cancelled() {
            return Err("Ejecución cancelada".into());
        }
        self.call_stack_ids.pop();
        Ok(val)
    }

    fn run_code(
        &mut self,
        code: &[OpCode],
        locals: &mut [Value],
    ) -> Result<Value, concurrency::ExecutionError> {
        let mut stack: Vec<Value> = self
            .stack_pool
            .pop()
            .unwrap_or_else(|| Vec::with_capacity(32));
        stack.clear();
        let mut ip: usize = 0;
        let max_steps = self.limits.max_steps.unwrap_or(u64::MAX);

        while ip < code.len() {
            if (self.stats.steps & 63) == 0 && self.cancellation.is_cancelled() {
                stack.clear();
                self.stack_pool.push(stack);
                return Err(concurrency::ExecutionError::Cancelled);
            }
            self.stats.steps += 1;
            if self.stats.steps > max_steps {
                self.limits.check_steps(self.stats.steps)?;
            }

            #[cfg(feature = "bench-counters")]
            if let Some(counts) = &mut self.opcode_counts {
                // Report logical instructions, including any fused tail.
                let op = match &code[ip] {
                    OpCode::DiscardUnit { .. } => &OpCode::PushUnit,
                    op => op,
                };
                counts[op.index()] += 1;
            }
            match &code[ip] {
                OpCode::PushInt(v) => {
                    stack.push(Value::Int(*v));
                    ip += 1;
                }
                OpCode::PushStr(s) => {
                    self.limits.check_alloc(s.len(), "String")?;
                    stack.push(Value::String(Arc::clone(s)));
                    ip += 1;
                }
                OpCode::PushConst(lit) => {
                    let val = match lit {
                        Literal::Int(v) => Value::Int(*v),
                        Literal::Float(v) => Value::Float(*v),
                        Literal::Bool(v) => Value::Bool(*v),
                        Literal::String(v) => {
                            self.limits.check_alloc(v.len(), "String")?;
                            Value::str(v)
                        }
                    };
                    stack.push(val);
                    ip += 1;
                }
                OpCode::DiscardUnit { resume, extra } => {
                    // The dispatch already charged PUSH_UNIT. A skipped instruction
                    // polls before charging when its preceding step is divisible by 64.
                    let steps = self.stats.steps;
                    if ((steps - 1) & 63) + extra < 64 && max_steps - steps >= *extra {
                        #[cfg(feature = "bench-counters")]
                        if let Some(counts) = &mut self.opcode_counts {
                            counts[OpCode::Pop.index()] += 1;
                            if *extra == 2 {
                                counts[OpCode::Jump(0).index()] += 1;
                            }
                        }
                        self.stats.steps += extra;
                        ip = *resume;
                    } else {
                        stack.push(Value::Unit);
                        ip += 1;
                    }
                }
                OpCode::PushUnit => {
                    stack.push(Value::Unit);
                    ip += 1;
                }
                OpCode::Pop => {
                    stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en POP".to_string())?;
                    ip += 1;
                }
                OpCode::LoadLocal(slot) => {
                    let v = match &locals[*slot] {
                        Value::Int(n) => Value::Int(*n),
                        Value::Bool(b) => Value::Bool(*b),
                        Value::Float(f) => Value::Float(*f),
                        other => other.clone(),
                    };
                    stack.push(v);
                    ip += 1;
                }
                OpCode::MoveLocal(slot) => {
                    self.stats.moves += 1;
                    let val = std::mem::replace(&mut locals[*slot], Value::Unit);
                    stack.push(val);
                    ip += 1;
                }
                OpCode::StoreLocal(slot) => {
                    let val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en STORE_LOCAL".to_string())?;
                    locals[*slot] = val;
                    ip += 1;
                }
                OpCode::DropLocal(slot) => {
                    locals[*slot] = Value::Unit;
                    self.stats.drops += 1;
                    ip += 1;
                }
                OpCode::IncLocal(slot, delta) => {
                    if let Value::Int(n) = &mut locals[*slot] {
                        *n = n.checked_add(*delta).ok_or("Overflow entero en '+'")?;
                    } else {
                        return Err("IncLocal requiere Int".into());
                    }
                    ip += 1;
                }
                OpCode::AddLocalLocal(dst, src) => {
                    match (&locals[*dst], &locals[*src]) {
                        (Value::Int(a), Value::Int(b)) => {
                            let res = a.checked_add(*b).ok_or("Overflow entero en '+'")?;
                            locals[*dst] = Value::Int(res);
                        }
                        (Value::Float(a), Value::Float(b)) => {
                            locals[*dst] = Value::Float(a + b);
                        }
                        (Value::String(a), Value::String(b)) => {
                            let combined = format!("{}{}", a, b);
                            self.limits.check_alloc(combined.len(), "String")?;
                            locals[*dst] = Value::from_string(combined);
                        }
                        _ => return Err("AddLocalLocal requiere tipos compatibles para '+'".into()),
                    }
                    ip += 1;
                }
                OpCode::DivLocalInt(slot, k) => {
                    if *k == 0 {
                        return Err("Division by zero".into());
                    }
                    if let Value::Int(n) = &mut locals[*slot] {
                        *n = n.checked_div(*k).ok_or("Overflow entero en '/'")?;
                    } else {
                        return Err("DivLocalInt requiere Int".into());
                    }
                    ip += 1;
                }
                OpCode::MulAddLocalInt(slot, m, a) => {
                    if let Value::Int(n) = &mut locals[*slot] {
                        let prod = n.checked_mul(*m).ok_or("Overflow entero en '*'")?;
                        *n = prod.checked_add(*a).ok_or("Overflow entero en '+'")?;
                    } else {
                        return Err("MulAddLocalInt requiere Int".into());
                    }
                    ip += 1;
                }
                OpCode::JumpIfLocalGeInt(slot, k, target) => {
                    if let Value::Int(n) = locals[*slot] {
                        if n >= *k {
                            ip = *target;
                        } else {
                            ip += 1;
                        }
                    } else {
                        return Err("JumpIfLocalGeInt requiere Int".into());
                    }
                }
                OpCode::JumpIfLocalGeLocal(a, b, target) => {
                    let is_lt = match (&locals[*a], &locals[*b]) {
                        (Value::Int(va), Value::Int(vb)) => va < vb,
                        (Value::Float(va), Value::Float(vb)) => va < vb,
                        (Value::String(va), Value::String(vb)) => va < vb,
                        (Value::Bool(va), Value::Bool(vb)) => !*va && *vb,
                        _ => {
                            return Err(
                                "JumpIfLocalGeLocal requiere tipos comparables (Ord)".into()
                            );
                        }
                    };
                    if !is_lt {
                        ip = *target;
                    } else {
                        ip += 1;
                    }
                }
                OpCode::JumpIfLocalLeInt(slot, k, target) => {
                    if let Value::Int(n) = locals[*slot] {
                        if n <= *k {
                            ip = *target;
                        } else {
                            ip += 1;
                        }
                    } else {
                        return Err("JumpIfLocalLeInt requiere Int".into());
                    }
                }
                OpCode::JumpIfLocalGtInt(slot, k, target) => {
                    if let Value::Int(n) = locals[*slot] {
                        if n > *k {
                            ip = *target;
                        } else {
                            ip += 1;
                        }
                    } else {
                        return Err("JumpIfLocalGtInt requiere Int".into());
                    }
                }
                OpCode::JumpIfLocalGtLocal(a, b, target) => {
                    let is_le = match (&locals[*a], &locals[*b]) {
                        (Value::Int(va), Value::Int(vb)) => va <= vb,
                        (Value::Float(va), Value::Float(vb)) => va <= vb,
                        (Value::String(va), Value::String(vb)) => va <= vb,
                        (Value::Bool(va), Value::Bool(vb)) => !*va || *vb,
                        _ => {
                            return Err(
                                "JumpIfLocalGtLocal requiere tipos comparables (Ord)".into()
                            );
                        }
                    };
                    if !is_le {
                        ip = *target;
                    } else {
                        ip += 1;
                    }
                }
                OpCode::JumpIfLocalModIntNeqZero(slot, k, target) => {
                    if *k == 0 {
                        return Err("Módulo por cero".into());
                    }
                    if let Value::Int(n) = locals[*slot] {
                        let rem = n.checked_rem(*k).ok_or("Overflow entero en '%'")?;
                        if rem != 0 {
                            ip = *target;
                        } else {
                            ip += 1;
                        }
                    } else {
                        return Err("JumpIfLocalModIntNeqZero requiere Int".into());
                    }
                }
                OpCode::LoadVar(name) => {
                    let val =
                        self.env.get(name).cloned().ok_or_else(|| {
                            format!("Variable no encontrada en BytecodeVM: {}", name)
                        })?;
                    stack.push(val);
                    ip += 1;
                }
                OpCode::MoveVar(name) => {
                    self.stats.moves += 1;
                    let val = self
                        .env
                        .remove(name)
                        .ok_or_else(|| format!("Variable vacía en Move: {}", name))?;
                    stack.push(val);
                    ip += 1;
                }
                OpCode::StoreLet(name) | OpCode::StoreAssign(name) => {
                    let val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en STORE".to_string())?;
                    if let Some(slot) = self.env.get_mut(name) {
                        *slot = val;
                    } else {
                        self.env.insert(name.clone(), val);
                    }
                    ip += 1;
                }
                OpCode::Dup(name) => {
                    self.stats.dups += 1;
                    if self.stats.duped_vars.len() < MAX_TRACE_VARS {
                        self.stats.duped_vars.push(name.clone());
                    }
                    ip += 1;
                }
                OpCode::Drop(name) => {
                    self.env.remove(name);
                    self.stats.drops += 1;
                    if self.stats.dropped_vars.len() < MAX_TRACE_VARS {
                        self.stats.dropped_vars.push(name.clone());
                    }
                    ip += 1;
                }
                OpCode::Unary(op) => {
                    let val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en UNARY".to_string())?;
                    stack.push(ops::eval_unary(op, val)?);
                    ip += 1;
                }
                OpCode::Binary(op) => {
                    let r_val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en BINARY (rhs)".to_string())?;
                    let l_val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en BINARY (lhs)".to_string())?;
                    let out = match (&l_val, &r_val) {
                        (Value::Int(a), Value::Int(b)) => {
                            use crate::frontend::ast::BinaryOp::*;
                            match op {
                                Add => {
                                    Value::Int(a.checked_add(*b).ok_or("Overflow entero en '+'")?)
                                }
                                Sub => {
                                    Value::Int(a.checked_sub(*b).ok_or("Overflow entero en '-'")?)
                                }
                                Mul => {
                                    Value::Int(a.checked_mul(*b).ok_or("Overflow entero en '*'")?)
                                }
                                Div => {
                                    if *b == 0 {
                                        return Err("Division by zero".into());
                                    }
                                    Value::Int(a.checked_div(*b).ok_or("Overflow entero en '/'")?)
                                }
                                Mod => {
                                    if *b == 0 {
                                        return Err("Módulo por cero".into());
                                    }
                                    Value::Int(a.checked_rem(*b).ok_or("Overflow entero en '%'")?)
                                }
                                Eq => Value::Bool(a == b),
                                Neq => Value::Bool(a != b),
                                Lt => Value::Bool(a < b),
                                Lte => Value::Bool(a <= b),
                                Gt => Value::Bool(a > b),
                                Gte => Value::Bool(a >= b),
                                _ => ops::eval_binary(op, l_val, r_val)?,
                            }
                        }
                        _ => {
                            let res = ops::eval_binary(op, l_val, r_val)?;
                            if let Value::String(ref s) = res {
                                self.limits.check_alloc(s.len(), "String")?;
                            }
                            res
                        }
                    };
                    stack.push(out);
                    ip += 1;
                }
                OpCode::MakeStruct { name, fields } => {
                    let n = fields.len();
                    if stack.len() < n {
                        return Err("Underflow de pila en MAKE_STRUCT".into());
                    }
                    let vals = stack.split_off(stack.len() - n);
                    let mut map = crate::runtime::vm::new_fast_map_with_capacity(n);
                    for (field_name, val) in fields.iter().zip(vals) {
                        map.insert(field_name.clone(), val);
                    }
                    stack.push(Value::struct_val(name.clone(), map));
                    ip += 1;
                }
                OpCode::GetField(field) => {
                    let base_val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en GET_FIELD".to_string())?;
                    let val = match (&base_val, field.as_str()) {
                        (Value::Tensor(v), "length") => Ok(Value::Int(*v)),
                        (Value::Handle(h), "length")
                            if matches!(
                                h.as_ref(),
                                crate::stdlib::caps::NativeHandle::Matrix(_)
                            ) =>
                        {
                            if let crate::stdlib::caps::NativeHandle::Matrix(m) = h.as_ref() {
                                Ok(Value::Int((m.rows * m.cols) as i64))
                            } else {
                                unreachable!()
                            }
                        }
                        (Value::String(s), "length") => Ok(Value::Int(s.chars().count() as i64)),
                        (Value::List(items), "length") => Ok(Value::Int(items.len() as i64)),
                        (Value::Map(m), "length") => Ok(Value::Int(m.len() as i64)),
                        (Value::Struct(s), f) => s.fields.get(f).cloned().ok_or_else(|| {
                            format!("Campo '{}' no existe en struct '{}'", f, s.name)
                        }),
                        _ => Err(format!(
                            "Acceso a campo '{}' no soportado en este tipo",
                            field
                        )),
                    }?;
                    stack.push(val);
                    ip += 1;
                }
                OpCode::MakeList(count) => {
                    let n = *count;
                    self.limits.check_alloc(n, "List")?;
                    if stack.len() < n {
                        return Err("Underflow de pila en MAKE_LIST".into());
                    }
                    let items = stack.split_off(stack.len() - n);
                    stack.push(Value::list_with_budget(items, self.budget.as_ref())?);
                    ip += 1;
                }
                OpCode::ListPush(target) => {
                    let val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en LIST_PUSH".to_string())?;
                    match self.env.get_mut(target) {
                        Some(Value::List(items)) => {
                            self.limits.check_alloc(items.len() + 1, "List")?;
                            TrackedList::cow_push(items, val, self.budget.as_ref())?;
                        }
                        Some(_) => {
                            return Err(format!(
                                "La variable '{}' no es una List para '.push()'",
                                target
                            )
                            .into());
                        }
                        None => {
                            return Err(format!("Variable no encontrada en VM: {}", target).into());
                        }
                    }
                    ip += 1;
                }
                OpCode::IndexGet => {
                    let idx_val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en INDEX_GET (idx)".to_string())?;
                    let base_val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en INDEX_GET (base)".to_string())?;
                    match (base_val, idx_val) {
                        (Value::List(items), Value::Int(idx)) => {
                            if idx < 0 || (idx as usize) >= items.len() {
                                return Err(format!(
                                    "Índice fuera de rango: {} (longitud {})",
                                    idx,
                                    items.len()
                                )
                                .into());
                            }
                            stack.push(items[idx as usize].clone());
                        }
                        (Value::Map(map), key_val) => {
                            let key = crate::stdlib::core::map_key_to_string(&key_val)?;
                            let v = map
                                .get(key.as_str())
                                .cloned()
                                .ok_or_else(|| format!("Map key '{}' not found", key))?;
                            stack.push(v);
                        }
                        _ => {
                            return Err(
                                "Indexing is only supported for List[Int] or Map[K, V]".into()
                            );
                        }
                    }
                    ip += 1;
                }
                OpCode::MakeEnum {
                    enum_name,
                    variant,
                    arg_count,
                } => {
                    let n = *arg_count;
                    if stack.len() < n {
                        return Err("Underflow de pila en MAKE_ENUM".into());
                    }
                    let args = stack.split_off(stack.len() - n);
                    stack.push(Value::enum_val(enum_name.clone(), variant.clone(), args));
                    ip += 1;
                }
                OpCode::MakeClosure {
                    fn_name,
                    capture_count,
                } => {
                    let n = *capture_count;
                    if stack.len() < n {
                        return Err("Underflow de pila en MAKE_CLOSURE".into());
                    }
                    let captures = stack.split_off(stack.len() - n);
                    stack.push(Value::closure_val(fn_name.clone(), captures));
                    ip += 1;
                }
                OpCode::Jump(target) => {
                    ip = *target;
                }
                OpCode::JumpIfFalse(target) => {
                    let cond = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en JUMP_IF_FALSE".to_string())?;
                    match cond {
                        Value::Bool(true) => ip += 1,
                        Value::Bool(false) => ip = *target,
                        _ => return Err("La condición no evaluó a Bool".into()),
                    }
                }
                OpCode::Return => {
                    let ret = stack.pop().unwrap_or(Value::Unit);
                    stack.clear();
                    if self.stack_pool.len() < 32 {
                        self.stack_pool.push(stack);
                    }
                    return Ok(ret);
                }
                OpCode::TryMatch { pattern, fail_jump } => {
                    let matched = {
                        let target_val = stack
                            .last()
                            .ok_or_else(|| "Underflow de pila en TRY_MATCH".to_string())?;
                        match_eval::pattern_matches(pattern, target_val)
                    };
                    if matched {
                        let target_val = stack
                            .pop()
                            .ok_or_else(|| "Underflow de pila en TRY_MATCH".to_string())?;
                        let bindings = match_eval::bind_pattern(pattern, target_val);
                        let mut saved = Vec::with_capacity(bindings.len());
                        for (k, v) in bindings {
                            let prev = self.env.insert(k.clone(), v);
                            saved.push((k, prev));
                        }
                        self.match_saved_stack.push(saved);
                        ip += 1;
                    } else {
                        ip = *fail_jump;
                    }
                }
                OpCode::EndMatchArm => {
                    if let Some(saved) = self.match_saved_stack.pop() {
                        for (k, prev) in saved {
                            match prev {
                                Some(old_v) => {
                                    self.env.insert(k, old_v);
                                }
                                None => {
                                    self.env.remove(&k);
                                }
                            }
                        }
                    }
                    ip += 1;
                }
                OpCode::CallDirect { fn_id, arg_count } => {
                    let n = *arg_count;
                    if stack.len() < n {
                        return Err("Underflow de pila en CALL_DIRECT".into());
                    }
                    let module_ref = Arc::clone(&self.module);
                    let user_func = &module_ref.functions_vec[*fn_id];
                    let base = stack.len() - n;
                    if user_func.local_count > 0 {
                        let mut callee_locals = self.locals_pool.pop().unwrap_or_default();
                        callee_locals.clear();
                        callee_locals.resize(user_func.local_count, Value::Unit);
                        for (i, val) in stack.drain(base..).enumerate() {
                            if i < callee_locals.len() {
                                callee_locals[i] = val;
                            }
                        }
                        self.call_stack_ids.push(CallFrameId::Fn(*fn_id));
                        let t0 = if self.profiling_enabled {
                            Some(Instant::now())
                        } else {
                            None
                        };
                        let result = self.run_code(&user_func.code, &mut callee_locals);
                        if let Some(start) = t0 {
                            let entry = self
                                .fn_profiles
                                .entry(user_func.name.clone())
                                .or_insert((0, 0));
                            entry.0 += 1;
                            entry.1 += start.elapsed().as_nanos();
                        }
                        callee_locals.clear();
                        if self.locals_pool.len() < 32 {
                            self.locals_pool.push(callee_locals);
                        }
                        let val = result?;
                        self.call_stack_ids.pop();
                        stack.push(val);
                    } else {
                        let fresh_env = self
                            .env_pool
                            .pop()
                            .unwrap_or_else(|| HashMap::with_capacity(8));
                        let parent_env = std::mem::replace(&mut self.env, fresh_env);
                        let parent_saved = std::mem::take(&mut self.match_saved_stack);

                        for (param, val) in user_func.params.iter().zip(stack.drain(base..)) {
                            self.env.insert(param.clone(), val);
                        }

                        self.call_stack_ids.push(CallFrameId::Fn(*fn_id));
                        let t0 = if self.profiling_enabled {
                            Some(Instant::now())
                        } else {
                            None
                        };
                        let result = self.run_code(&user_func.code, &mut []);
                        if let Some(start) = t0 {
                            let entry = self
                                .fn_profiles
                                .entry(user_func.name.clone())
                                .or_insert((0, 0));
                            entry.0 += 1;
                            entry.1 += start.elapsed().as_nanos();
                        }
                        let mut old_env = std::mem::replace(&mut self.env, parent_env);
                        old_env.clear();
                        if self.env_pool.len() < 32 {
                            self.env_pool.push(old_env);
                        }
                        self.match_saved_stack = parent_saved;

                        let val = result?;
                        self.call_stack_ids.pop();
                        stack.push(val);
                    }
                    ip += 1;
                }
                OpCode::Call { name, arg_count } => {
                    let n = *arg_count;
                    if stack.len() < n {
                        return Err(format!("Underflow de pila al llamar '{}'", name).into());
                    }
                    let eval_args = stack.split_off(stack.len() - n);

                    if let Some(Value::Closure(closure)) = self.env.get(name).cloned() {
                        let lambda_fn = closure.fn_name;
                        let captures = closure.captures;
                        let user_func = self
                            .module
                            .functions
                            .get(&lambda_fn)
                            .cloned()
                            .ok_or_else(|| format!("Closure target '{}' not found", lambda_fn))?;
                        let mut full_args = captures;
                        full_args.extend(eval_args);
                        let parent_env = std::mem::take(&mut self.env);
                        let parent_saved = std::mem::take(&mut self.match_saved_stack);

                        let mut closure_locals = if user_func.local_count > 0 {
                            let mut v = self.locals_pool.pop().unwrap_or_default();
                            v.clear();
                            v.resize(user_func.local_count, Value::Unit);
                            for (i, val) in full_args.into_iter().enumerate() {
                                if i < v.len() {
                                    v[i] = val;
                                }
                            }
                            v
                        } else {
                            for (i, param) in user_func.params.iter().enumerate() {
                                if let Some(val) = full_args.get(i) {
                                    self.env.insert(param.clone(), val.clone());
                                }
                            }
                            Vec::new()
                        };

                        self.call_stack_ids
                            .push(CallFrameId::Named(lambda_fn.clone()));
                        let t0 = if self.profiling_enabled {
                            Some(Instant::now())
                        } else {
                            None
                        };
                        let result = self.run_code(&user_func.code, &mut closure_locals);
                        if let Some(start) = t0 {
                            let entry = self.fn_profiles.entry(lambda_fn).or_insert((0, 0));
                            entry.0 += 1;
                            entry.1 += start.elapsed().as_nanos();
                        }
                        if user_func.local_count > 0 && self.locals_pool.len() < 32 {
                            closure_locals.clear();
                            self.locals_pool.push(closure_locals);
                        }
                        self.env = parent_env;
                        self.match_saved_stack = parent_saved;

                        let val = result?;
                        self.call_stack_ids.pop();
                        stack.push(val);
                    } else {
                        let module_ref = Arc::clone(&self.module);
                        if let Some(user_func) = module_ref.functions.get(name) {
                            if user_func.local_count > 0 {
                                // Ultra-fast path: O(1) indexed local slots with zero HashMap ops
                                let mut callee_locals = self.locals_pool.pop().unwrap_or_default();
                                callee_locals.clear();
                                callee_locals.resize(user_func.local_count, Value::Unit);
                                for (i, val) in eval_args.into_iter().enumerate() {
                                    if i < callee_locals.len() {
                                        callee_locals[i] = val;
                                    }
                                }
                                let frame = module_ref
                                    .fn_index
                                    .get(name)
                                    .copied()
                                    .map(CallFrameId::Fn)
                                    .unwrap_or_else(|| CallFrameId::Named(name.clone()));
                                self.call_stack_ids.push(frame);
                                let t0 = if self.profiling_enabled {
                                    Some(Instant::now())
                                } else {
                                    None
                                };
                                let result = self.run_code(&user_func.code, &mut callee_locals);
                                if let Some(start) = t0 {
                                    let entry =
                                        self.fn_profiles.entry(name.clone()).or_insert((0, 0));
                                    entry.0 += 1;
                                    entry.1 += start.elapsed().as_nanos();
                                }
                                callee_locals.clear();
                                if self.locals_pool.len() < 32 {
                                    self.locals_pool.push(callee_locals);
                                }
                                let val = result?;
                                self.call_stack_ids.pop();
                                stack.push(val);
                            } else {
                                let fresh_env = self
                                    .env_pool
                                    .pop()
                                    .unwrap_or_else(|| HashMap::with_capacity(8));
                                let parent_env = std::mem::replace(&mut self.env, fresh_env);
                                let parent_saved = std::mem::take(&mut self.match_saved_stack);

                                for (param, val) in user_func.params.iter().zip(eval_args) {
                                    self.env.insert(param.clone(), val);
                                }

                                self.call_stack_ids.push(CallFrameId::Named(name.clone()));
                                let t0 = if self.profiling_enabled {
                                    Some(Instant::now())
                                } else {
                                    None
                                };
                                let result = self.run_code(&user_func.code, &mut []);
                                if let Some(start) = t0 {
                                    let entry =
                                        self.fn_profiles.entry(name.clone()).or_insert((0, 0));
                                    entry.0 += 1;
                                    entry.1 += start.elapsed().as_nanos();
                                }
                                let mut old_env = std::mem::replace(&mut self.env, parent_env);
                                old_env.clear();
                                if self.env_pool.len() < 32 {
                                    self.env_pool.push(old_env);
                                }
                                self.match_saved_stack = parent_saved;

                                let val = result?;
                                self.call_stack_ids.pop();
                                stack.push(val);
                            }
                        } else if name == "map_set" && eval_args.len() == 3 {
                            let mut it = eval_args.into_iter();
                            let map_v = it.next().unwrap();
                            let key_v = it.next().unwrap();
                            let val_v = it.next().unwrap();
                            match (map_v, key_v) {
                                (Value::Map(mut arc_m), kv) => {
                                    let k = match kv {
                                        Value::String(s) => {
                                            Arc::try_unwrap(s).unwrap_or_else(|a| (*a).clone())
                                        }
                                        other => crate::stdlib::core::map_key_to_string(&other)?,
                                    };
                                    // Perceus COW in-place reuse: if the very next op overwrites the same local slot/var holding this Arc, release it first so strong_count == 1!
                                    match code.get(ip + 1) {
                                        Some(OpCode::StoreLocal(slot)) => {
                                            if let Value::Map(existing) = &locals[*slot]
                                                && Arc::ptr_eq(existing, &arc_m)
                                            {
                                                locals[*slot] = Value::Unit;
                                            }
                                        }
                                        Some(OpCode::StoreAssign(var_name))
                                        | Some(OpCode::StoreLet(var_name)) => {
                                            let same = matches!(
                                                self.env.get(var_name),
                                                Some(Value::Map(existing)) if Arc::ptr_eq(existing, &arc_m)
                                            );
                                            if same {
                                                self.env.remove(var_name);
                                            }
                                        }
                                        _ => {}
                                    }
                                    if TrackedMap::cow_insert(
                                        &mut arc_m,
                                        k,
                                        val_v,
                                        self.budget.as_ref(),
                                    )? {
                                        self.stats.in_place_reuses += 1;
                                    }
                                    stack.push(Value::Map(arc_m));
                                }
                                _ => {
                                    return Err(
                                        "map_set(map, key, value) requires (Map, K, V)".into()
                                    );
                                }
                            }
                        } else if name == "__index_set" && eval_args.len() == 3 {
                            let mut it = eval_args.into_iter();
                            let coll_v = it.next().unwrap();
                            let key_v = it.next().unwrap();
                            let val_v = it.next().unwrap();
                            match (coll_v, key_v) {
                                (Value::Map(mut arc_m), kv) => {
                                    let k = crate::stdlib::core::map_key_to_string(&kv)?;
                                    match code.get(ip + 1) {
                                        Some(OpCode::StoreLocal(slot)) => {
                                            if let Value::Map(existing) = &locals[*slot]
                                                && Arc::ptr_eq(existing, &arc_m)
                                            {
                                                locals[*slot] = Value::Unit;
                                            }
                                        }
                                        Some(OpCode::StoreAssign(var_name))
                                        | Some(OpCode::StoreLet(var_name)) => {
                                            let same = matches!(
                                                self.env.get(var_name),
                                                Some(Value::Map(existing)) if Arc::ptr_eq(existing, &arc_m)
                                            );
                                            if same {
                                                self.env.remove(var_name);
                                            }
                                        }
                                        _ => {}
                                    }
                                    if TrackedMap::cow_insert(
                                        &mut arc_m,
                                        k,
                                        val_v,
                                        self.budget.as_ref(),
                                    )? {
                                        self.stats.in_place_reuses += 1;
                                    }
                                    stack.push(Value::Map(arc_m));
                                }
                                (Value::List(mut list_l), Value::Int(idx)) => {
                                    if idx < 0 || (idx as usize) >= list_l.len() {
                                        return Err(format!(
                                            "Index out of bounds in xs[{}]: length is {}",
                                            idx,
                                            list_l.len()
                                        )
                                        .into());
                                    }
                                    TrackedList::cow_set_index(
                                        &mut list_l,
                                        idx as usize,
                                        val_v,
                                        self.budget.as_ref(),
                                    )?;
                                    stack.push(Value::List(list_l));
                                }
                                _ => {
                                    return Err(
                                        "Index assignment requires Map[K, V] or List[T]".into()
                                    );
                                }
                            }
                        } else if name == "map_remove" && eval_args.len() == 2 {
                            let mut it = eval_args.into_iter();
                            let map_v = it.next().unwrap();
                            let key_v = it.next().unwrap();
                            match (map_v, key_v) {
                                (Value::Map(mut arc_m), kv) => {
                                    let k = crate::stdlib::core::map_key_to_string(&kv)?;
                                    if let Some(OpCode::StoreLocal(slot)) = code.get(ip + 1)
                                        && let Value::Map(existing) = &locals[*slot]
                                        && Arc::ptr_eq(existing, &arc_m)
                                    {
                                        locals[*slot] = Value::Unit;
                                    }
                                    if TrackedMap::cow_remove(
                                        &mut arc_m,
                                        k.as_str(),
                                        self.budget.as_ref(),
                                    )? {
                                        self.stats.in_place_reuses += 1;
                                    }
                                    stack.push(Value::Map(arc_m));
                                }
                                _ => {
                                    return Err("map_remove(map, key) requires (Map, K)".into());
                                }
                            }
                        } else if (name == "map_get" || name == "map_get_or")
                            && eval_args.len() == 3
                        {
                            let mut it = eval_args.into_iter();
                            let map_v = it.next().unwrap();
                            let key_v = it.next().unwrap();
                            let default_v = it.next().unwrap();
                            match (map_v, key_v) {
                                (Value::Map(arc_m), Value::String(ref s)) => {
                                    let found = arc_m.get(s.as_str()).cloned().unwrap_or(default_v);
                                    stack.push(found);
                                }
                                (Value::Map(arc_m), kv) => {
                                    let k = crate::stdlib::core::map_key_to_string(&kv)?;
                                    let found = arc_m.get(k.as_str()).cloned().unwrap_or(default_v);
                                    stack.push(found);
                                }
                                _ => {
                                    return Err(
                                        "map_get(map, key, default) requires (Map, K, V)".into()
                                    );
                                }
                            }
                        } else {
                            let native_val = builtins::call_builtin(
                                name,
                                eval_args,
                                &mut self.stats,
                                &self.limits,
                                self.budget.as_ref(),
                                &self.cancellation,
                            )?;
                            stack.push(native_val);
                        }
                    }
                    ip += 1;
                }
                OpCode::Assert(message) => {
                    let val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en ASSERT".to_string())?;
                    match val {
                        Value::Bool(true) => {}
                        Value::Bool(false) => {
                            return Err(format!("VIOLACIÓN DE CONTRATO: {}", message).into());
                        }
                        _ => {
                            return Err("La condición del contrato no evaluó a un booleano".into());
                        }
                    }
                    ip += 1;
                }
                OpCode::Spawn { chunk, captures } => {
                    let task_reservation = match &self.budget {
                        Some(b) => Some(
                            b.try_reserve(BudgetResource::ChildTask, budget::CHILD_TASK_BYTES)?,
                        ),
                        None => None,
                    };
                    let mut child_env = HashMap::with_capacity(captures.len());
                    for (var_name, is_moved) in captures {
                        if *is_moved {
                            let val = self.env.remove(var_name).ok_or_else(|| {
                                format!("Variable vacía al mover a hilo (spawn): {}", var_name)
                            })?;
                            self.stats.moves += 1;
                            child_env.insert(var_name.clone(), val);
                        } else {
                            let val = self.env.get(var_name).cloned().ok_or_else(|| {
                                format!(
                                    "Variable no encontrada al capturar para spawn: {}",
                                    var_name
                                )
                            })?;
                            child_env.insert(var_name.clone(), val);
                        }
                    }

                    let module_arc = Arc::clone(&self.module);
                    let chunk_clone = chunk.clone();
                    let child_limits = self.limits;
                    let child_budget = self.budget.clone();
                    let child_cancellation = self.cancellation.child();
                    self.stats.spawns += 1;

                    let is_http_worker = child_env.values().any(concurrency::contains_http_reply);
                    let task_token = child_cancellation.clone();
                    let handle = thread::spawn(move || {
                        let task_outcome = {
                            let _task_reservation = task_reservation;
                            let mut child_vm = BytecodeVm::new_for_thread(
                                module_arc,
                                child_env,
                                child_limits,
                                child_budget,
                                child_cancellation,
                            );
                            let res = child_vm.run_code(&chunk_clone, &mut []).map(|_| ());
                            if res.is_err() {
                                for scope in &child_vm.sync_stack {
                                    concurrency::cancel_all(scope);
                                }
                                child_vm.cancellation.cancel();
                            }
                            let mut join_res: Result<
                                concurrency::JoinSummary,
                                concurrency::ExecutionError,
                            > = Ok(concurrency::JoinSummary::default());
                            while let Some(nested_handles) = child_vm.sync_stack.pop() {
                                if let Err(e) = concurrency::join_all(nested_handles)
                                    && join_res.is_ok()
                                {
                                    join_res = Err(e);
                                }
                            }
                            match res {
                                Err(concurrency::ExecutionError::Runtime(error)) => {
                                    concurrency::TaskOutcome::Failed(error)
                                }
                                Err(concurrency::ExecutionError::Cancelled) => match join_res {
                                    Err(concurrency::ExecutionError::Runtime(error)) => {
                                        concurrency::TaskOutcome::Failed(error)
                                    }
                                    _ => concurrency::TaskOutcome::Cancelled,
                                },
                                Ok(()) => match join_res {
                                    Err(concurrency::ExecutionError::Runtime(error)) => {
                                        concurrency::TaskOutcome::Failed(error)
                                    }
                                    Ok(_) if child_vm.cancellation.is_cancelled() => {
                                        concurrency::TaskOutcome::Cancelled
                                    }
                                    _ => concurrency::TaskOutcome::Completed,
                                },
                            }
                        };
                        if is_http_worker {
                            match task_outcome {
                                concurrency::TaskOutcome::Failed(msg) => {
                                    eprintln!(
                                        "[HTTP-WORKER] Task failure isolated (Perceus Drop executed): {}",
                                        msg
                                    );
                                    concurrency::TaskOutcome::Completed
                                }
                                other => other,
                            }
                        } else {
                            task_outcome
                        }
                    });

                    if let Some(current_scope) = self.sync_stack.last_mut() {
                        current_scope.push(concurrency::TaskHandle {
                            handle,
                            cancellation: task_token,
                        });
                    } else {
                        self.sync_stack.push(vec![concurrency::TaskHandle {
                            handle,
                            cancellation: task_token,
                        }]);
                    }
                    ip += 1;
                }
                OpCode::EnterSync => {
                    self.sync_stack.push(Vec::new());
                    ip += 1;
                }
                OpCode::ExitSync => {
                    let handles = self.sync_stack.pop().unwrap_or_default();
                    concurrency::join_all(handles)?;
                    ip += 1;
                }
                OpCode::Trap(msg) => {
                    return Err(concurrency::ExecutionError::Runtime(msg.clone()));
                }
            }
        }

        if self.cancellation.is_cancelled() {
            stack.clear();
            if self.stack_pool.len() < 32 {
                self.stack_pool.push(stack);
            }
            return Err(concurrency::ExecutionError::Cancelled);
        }
        let ret = stack.pop().unwrap_or(Value::Unit);
        stack.clear();
        if self.stack_pool.len() < 32 {
            self.stack_pool.push(stack);
        }
        Ok(ret)
    }
}

#[cfg(test)]
mod cancellation_checkpoint_tests {
    use super::{BytecodeVm, concurrency};
    use crate::runtime::bytecode::opcodes::{CompiledModule, OpCode};
    use std::collections::HashMap;

    #[test]
    fn discarded_units_respect_interior_cancellation_checkpoints() {
        for initial in [62, 63] {
            for first in [
                OpCode::PushUnit,
                OpCode::DiscardUnit {
                    resume: 3,
                    extra: 2,
                },
            ] {
                let mut vm = BytecodeVm::new(CompiledModule {
                    functions: HashMap::new(),
                    function_order: vec![],
                    functions_vec: vec![],
                    fn_index: HashMap::new(),
                });
                vm.stats.steps = initial;
                vm.cancellation.cancel();
                let result = vm.run_code(&[first, OpCode::Jump(2), OpCode::Pop], &mut []);
                assert!(matches!(
                    result,
                    Err(concurrency::ExecutionError::Cancelled)
                ));
                assert_eq!(vm.stats.steps, 64);
            }
        }
    }

    #[test]
    fn bytecode_vm_stops_at_the_next_opcode_checkpoint() {
        let module = CompiledModule {
            functions: HashMap::new(),
            function_order: Vec::new(),
            functions_vec: Vec::new(),
            fn_index: HashMap::new(),
        };
        let mut vm = BytecodeVm::new(module);
        vm.cancellation.cancel();

        let result = vm.run_code(&[OpCode::PushUnit], &mut []);

        assert!(matches!(
            result,
            Err(concurrency::ExecutionError::Cancelled)
        ));
    }

    #[test]
    fn parent_failure_cancels_and_joins_bytecode_descendants() {
        use super::super::opcodes::CompiledFunction;
        use crate::frontend::ast::Literal;

        let parent = CompiledFunction {
            name: "parent".to_string(),
            params: Vec::new(),
            is_task: false,
            local_count: 0,
            code: vec![
                OpCode::Spawn {
                    chunk: vec![OpCode::Jump(0)],
                    captures: Vec::new(),
                },
                OpCode::PushConst(Literal::Bool(false)),
                OpCode::Assert("parent failure".to_string()),
            ],
        };
        let mut functions = HashMap::new();
        functions.insert(parent.name.clone(), parent.clone());
        let mut fn_index = HashMap::new();
        fn_index.insert("parent".to_string(), 0);
        let module = CompiledModule {
            functions,
            function_order: vec!["parent".to_string()],
            functions_vec: vec![parent],
            fn_index,
        };
        let mut vm = BytecodeVm::new(module);

        let result = vm.execute_function("parent", Vec::new());

        assert!(matches!(
            result,
            Err(message) if message == "VIOLACIÓN DE CONTRATO: parent failure"
        ));
    }
}
