use super::opcodes::{CompiledModule, OpCode};
use crate::frontend::ast::Literal;
use crate::runtime::vm::{builtins, concurrency, match_eval, ops, MemoryStats, Value, VmLimits};
use std::collections::HashMap;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

type SavedBindings = Vec<(String, Option<Value>)>;

/// Máquina Virtual de pila de alto rendimiento (Bytecode VM v1.0+) de Nokyma.
/// Comparte `Value`, `MemoryStats`, `VmLimits`, stdlib y concurrencia Share-Nothing con la VM IR.
pub struct BytecodeVm {
    module: Arc<CompiledModule>,
    env: HashMap<String, Value>,
    sync_stack: Vec<Vec<JoinHandle<Result<(), String>>>>,
    match_saved_stack: Vec<SavedBindings>,
    call_stack: Vec<String>,
    profiling_enabled: bool,
    fn_profiles: HashMap<String, (u64, u128)>,
    stats: MemoryStats,
    limits: VmLimits,
}

impl BytecodeVm {
    pub fn new(module: CompiledModule) -> Self {
        Self {
            module: Arc::new(module),
            env: HashMap::new(),
            sync_stack: Vec::new(),
            match_saved_stack: Vec::new(),
            call_stack: Vec::new(),
            profiling_enabled: false,
            fn_profiles: HashMap::new(),
            stats: MemoryStats::default(),
            limits: VmLimits::default(),
        }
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
    ) -> Self {
        Self {
            module,
            env,
            sync_stack: vec![Vec::new()],
            match_saved_stack: Vec::new(),
            call_stack: Vec::new(),
            profiling_enabled: false,
            fn_profiles: HashMap::new(),
            stats: MemoryStats::default(),
            limits,
        }
    }

    pub fn memory_stats(&self) -> &MemoryStats {
        &self.stats
    }

    /// Returns the active call stack (outermost -> innermost) captured on runtime failure.
    pub fn stack_trace(&self) -> &[String] {
        &self.call_stack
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
        self.match_saved_stack.clear();
        self.call_stack.clear();
        self.fn_profiles.clear();
        self.stats = MemoryStats::default();

        for (i, param) in func.params.iter().enumerate() {
            if let Some(val) = args.get(i) {
                self.env.insert(param.clone(), val.clone());
            }
        }

        self.call_stack.push(name.to_string());
        let t0 = if self.profiling_enabled {
            Some(Instant::now())
        } else {
            None
        };
        let exec_res = self.run_code(&func.code);
        if let Some(start) = t0 {
            let entry = self.fn_profiles.entry(name.to_string()).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += start.elapsed().as_nanos();
        }
        let mut join_res = Ok(());
        while let Some(handles) = self.sync_stack.pop() {
            if let Err(e) = concurrency::join_all(handles) {
                if join_res.is_ok() {
                    join_res = Err(e);
                }
            }
        }

        let val = exec_res?;
        join_res?;
        self.call_stack.pop();
        Ok(val)
    }

    fn run_code(&mut self, code: &[OpCode]) -> Result<Value, String> {
        let mut stack: Vec<Value> = Vec::with_capacity(32);
        let mut ip: usize = 0;

        while ip < code.len() {
            self.stats.steps += 1;
            self.limits.check_steps(self.stats.steps)?;

            match &code[ip] {
                OpCode::PushConst(lit) => {
                    let val = match lit {
                        Literal::Int(v) => Value::Int(*v),
                        Literal::Float(v) => Value::Float(*v),
                        Literal::Bool(v) => Value::Bool(*v),
                        Literal::String(v) => {
                            self.limits.check_alloc(v.len(), "String")?;
                            Value::String(v.clone())
                        }
                    };
                    stack.push(val);
                    ip += 1;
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
                OpCode::LoadVar(name) => {
                    let val = self
                        .env
                        .get(name)
                        .cloned()
                        .ok_or_else(|| format!("Variable no encontrada en BytecodeVM: {}", name))?;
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
                    self.env.insert(name.clone(), val);
                    ip += 1;
                }
                OpCode::Dup(name) => {
                    self.stats.dups += 1;
                    self.stats.duped_vars.push(name.clone());
                    ip += 1;
                }
                OpCode::Drop(name) => {
                    self.env.remove(name);
                    self.stats.drops += 1;
                    self.stats.dropped_vars.push(name.clone());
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
                    let out = ops::eval_binary(op, l_val, r_val)?;
                    if let Value::String(ref s) = out {
                        self.limits.check_alloc(s.len(), "String")?;
                    }
                    stack.push(out);
                    ip += 1;
                }
                OpCode::MakeStruct { name, fields } => {
                    let n = fields.len();
                    if stack.len() < n {
                        return Err("Underflow de pila en MAKE_STRUCT".into());
                    }
                    let vals = stack.split_off(stack.len() - n);
                    let mut map = HashMap::with_capacity(n);
                    for (field_name, val) in fields.iter().zip(vals.into_iter()) {
                        map.insert(field_name.clone(), val);
                    }
                    stack.push(Value::Struct {
                        name: name.clone(),
                        fields: map,
                    });
                    ip += 1;
                }
                OpCode::GetField(field) => {
                    let base_val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en GET_FIELD".to_string())?;
                    let val = match (base_val, field.as_str()) {
                        (Value::Tensor(v), "length") => Ok(Value::Int(v)),
                        (
                            Value::Handle(crate::stdlib::caps::NativeHandle::Matrix(m)),
                            "length",
                        ) => Ok(Value::Int((m.rows * m.cols) as i64)),
                        (Value::String(s), "length") => Ok(Value::Int(s.chars().count() as i64)),
                        (Value::List(items), "length") => Ok(Value::Int(items.len() as i64)),
                        (Value::Map(m), "length") => Ok(Value::Int(m.len() as i64)),
                        (Value::Struct { name, fields }, f) => fields
                            .get(f)
                            .cloned()
                            .ok_or_else(|| format!("Campo '{}' no existe en struct '{}'", f, name)),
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
                    stack.push(Value::List(items));
                    ip += 1;
                }
                OpCode::ListPush(target) => {
                    let val = stack
                        .pop()
                        .ok_or_else(|| "Underflow de pila en LIST_PUSH".to_string())?;
                    match self.env.get_mut(target) {
                        Some(Value::List(items)) => {
                            self.limits.check_alloc(items.len() + 1, "List")?;
                            items.push(val);
                        }
                        Some(_) => {
                            return Err(format!(
                                "La variable '{}' no es una List para '.push()'",
                                target
                            ))
                        }
                        None => return Err(format!("Variable no encontrada en VM: {}", target)),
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
                                ));
                            }
                            stack.push(items[idx as usize].clone());
                        }
                        (Value::Map(map), Value::String(key)) => {
                            let v = map
                                .get(&key)
                                .cloned()
                                .ok_or_else(|| format!("Map key '{}' not found", key))?;
                            stack.push(v);
                        }
                        _ => return Err("Indexing is only supported for List[Int] or Map[String]".into()),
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
                    stack.push(Value::Enum {
                        enum_name: enum_name.clone(),
                        variant: variant.clone(),
                        args,
                    });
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
                    stack.push(Value::Closure {
                        fn_name: fn_name.clone(),
                        captures,
                    });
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
                    return Ok(ret);
                }
                OpCode::TryMatch { pattern, fail_jump } => {
                    let target_val = stack
                        .last()
                        .ok_or_else(|| "Underflow de pila en TRY_MATCH".to_string())?;
                    if let Some(bindings) = match_eval::match_pattern(pattern, target_val) {
                        stack.pop();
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
                OpCode::Call { name, arg_count } => {
                    let n = *arg_count;
                    if stack.len() < n {
                        return Err(format!("Underflow de pila al llamar '{}'", name));
                    }
                    let eval_args = stack.split_off(stack.len() - n);

                    if let Some(Value::Closure {
                        fn_name: lambda_fn,
                        captures,
                    }) = self.env.get(name).cloned()
                    {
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

                        for (i, param) in user_func.params.iter().enumerate() {
                            if let Some(val) = full_args.get(i) {
                                self.env.insert(param.clone(), val.clone());
                            }
                        }

                        self.call_stack.push(lambda_fn.clone());
                        let t0 = if self.profiling_enabled {
                            Some(Instant::now())
                        } else {
                            None
                        };
                        let result = self.run_code(&user_func.code);
                        if let Some(start) = t0 {
                            let entry = self.fn_profiles.entry(lambda_fn).or_insert((0, 0));
                            entry.0 += 1;
                            entry.1 += start.elapsed().as_nanos();
                        }
                        self.env = parent_env;
                        self.match_saved_stack = parent_saved;

                        let val = result?;
                        self.call_stack.pop();
                        stack.push(val);
                    } else if let Some(user_func) = self.module.functions.get(name).cloned() {
                        let parent_env = std::mem::take(&mut self.env);
                        let parent_saved = std::mem::take(&mut self.match_saved_stack);

                        for (i, param) in user_func.params.iter().enumerate() {
                            if let Some(val) = eval_args.get(i) {
                                self.env.insert(param.clone(), val.clone());
                            }
                        }

                        self.call_stack.push(name.clone());
                        let t0 = if self.profiling_enabled {
                            Some(Instant::now())
                        } else {
                            None
                        };
                        let result = self.run_code(&user_func.code);
                        if let Some(start) = t0 {
                            let entry = self.fn_profiles.entry(name.clone()).or_insert((0, 0));
                            entry.0 += 1;
                            entry.1 += start.elapsed().as_nanos();
                        }
                        self.env = parent_env;
                        self.match_saved_stack = parent_saved;

                        let val = result?;
                        self.call_stack.pop();
                        stack.push(val);
                    } else {
                        let native_val = builtins::call_builtin(
                            name,
                            eval_args,
                            &mut self.stats,
                            &self.limits,
                        )?;
                        stack.push(native_val);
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
                            return Err(format!("VIOLACIÓN DE CONTRATO: {}", message));
                        }
                        _ => {
                            return Err(
                                "La condición del contrato no evaluó a un booleano".into(),
                            );
                        }
                    }
                    ip += 1;
                }
                OpCode::Spawn { chunk, captures } => {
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
                    self.stats.spawns += 1;

                    let is_http_worker = child_env.values().any(concurrency::contains_http_reply);
                    let handle = thread::spawn(move || {
                        let task_outcome = {
                            let mut child_vm =
                                BytecodeVm::new_for_thread(module_arc, child_env, child_limits);
                            let res = child_vm.run_code(&chunk_clone).map(|_| ());
                            let mut join_res = Ok(());
                            while let Some(nested_handles) = child_vm.sync_stack.pop() {
                                if let Err(e) = concurrency::join_all(nested_handles) {
                                    if join_res.is_ok() {
                                        join_res = Err(e);
                                    }
                                }
                            }
                            res.and(join_res)
                            // `child_vm` drops here -> Perceus Drop rolls back PgTx & sends HTTP 500
                        };
                        if is_http_worker {
                            if let Err(msg) = task_outcome {
                                eprintln!(
                                    "[HTTP-WORKER] Contract/task failure isolated (Perceus Drop executed): {}",
                                    msg
                                );
                            }
                            Ok(())
                        } else {
                            task_outcome
                        }
                    });

                    if let Some(current_scope) = self.sync_stack.last_mut() {
                        current_scope.push(handle);
                    } else {
                        self.sync_stack.push(vec![handle]);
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
                    return Err(msg.clone());
                }
            }
        }

        Ok(stack.pop().unwrap_or(Value::Unit))
    }
}
