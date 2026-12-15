//! Máquina virtual de referencia sobre `Nokyma IR` ([`VirtualMachine`]), valores dinámicos ([`Value`])
//! y cuotas deterministas de seguridad ([`VmLimits`]).
//!
//! Comparte con [`crate::runtime::bytecode::BytecodeVm`] las primitivas de concurrencia ([`ChannelHandle`]),
//! capacidades nativas ([`crate::stdlib::caps::NativeHandle`]) y estadísticas de memoria Perceus ([`MemoryStats`]).

pub(crate) mod builtins;
pub(crate) mod concurrency;
pub(crate) mod match_eval;
pub(crate) mod ops;

pub use concurrency::ChannelHandle;

use crate::frontend::ast::Literal;
use crate::ir::*;
use crate::stdlib::caps::NativeHandle;
use std::collections::HashMap;
use std::sync::Arc;
use std::thread;

/// Representación dinámica unificada de valores en tiempo de ejecución.
#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    String(String),
    Tensor(i64),
    List(Vec<Value>),
    Map(Arc<std::collections::BTreeMap<String, Value>>),
    Channel(ChannelHandle),
    Handle(NativeHandle),
    Enum {
        enum_name: String,
        variant: String,
        args: Vec<Value>,
    },
    Struct {
        name: String,
        fields: HashMap<String, Value>,
    },
    Closure {
        fn_name: String,
        captures: Vec<Value>,
    },
    Unit,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VmLimits {
    pub max_steps: Option<u64>,
    pub max_collection_items: Option<usize>,
}

impl VmLimits {
    pub fn check_steps(&self, steps: u64) -> Result<(), String> {
        if let Some(max) = self.max_steps
            && steps > max
        {
            return Err(format!(
                "PRESUPUESTO VM EXCEDIDO: se superó el límite de {} pasos de ejecución",
                max
            ));
        }
        Ok(())
    }

    pub fn check_alloc(&self, items: usize, kind: &str) -> Result<(), String> {
        if let Some(max) = self.max_collection_items
            && items > max
        {
            return Err(format!(
                "CUOTA DE MEMORIA VM EXCEDIDA: {} solicitó {} elementos (máximo permitido: {})",
                kind, items, max
            ));
        }
        Ok(())
    }
}

pub(super) enum BlockFlow {
    Next(Value),
    Return(Value),
    Break,
    Continue,
}

macro_rules! eval_val {
    ($self:expr, $expr:expr) => {
        match $self.eval_expr($expr)? {
            BlockFlow::Next(v) => v,
            BlockFlow::Return(v) => return Ok(BlockFlow::Return(v)),
            BlockFlow::Break => return Ok(BlockFlow::Break),
            BlockFlow::Continue => return Ok(BlockFlow::Continue),
        }
    };
}

#[derive(Debug, Clone, Default)]
pub struct MemoryStats {
    pub steps: u64,
    pub dups: usize,
    pub drops: usize,
    pub moves: usize,
    pub spawns: usize,
    pub in_place_reuses: usize,
    pub dropped_vars: Vec<String>,
    pub duped_vars: Vec<String>,
}

pub struct VirtualMachine {
    env: HashMap<String, Value>,
    functions: Arc<HashMap<String, IrFunction>>,
    sync_stack: Vec<Vec<concurrency::TaskHandle>>,
    cancellation: concurrency::CancellationToken,
    stats: MemoryStats,
    limits: VmLimits,
}

impl VirtualMachine {
    pub fn new(module: &IrModule) -> Self {
        let mut functions = HashMap::new();
        for f in &module.functions {
            functions.insert(f.name.clone(), f.clone());
        }
        Self {
            env: HashMap::new(),
            functions: Arc::new(functions),
            sync_stack: Vec::new(),
            cancellation: concurrency::CancellationToken::new_root(),
            stats: MemoryStats::default(),
            limits: VmLimits::default(),
        }
    }

    pub fn with_limits(mut self, limits: VmLimits) -> Self {
        self.limits = limits;
        self
    }

    fn new_for_thread(
        functions: Arc<HashMap<String, IrFunction>>,
        env: HashMap<String, Value>,
        limits: VmLimits,
        cancellation: concurrency::CancellationToken,
    ) -> Self {
        Self {
            env,
            functions,
            sync_stack: vec![Vec::new()],
            cancellation,
            stats: MemoryStats::default(),
            limits,
        }
    }

    pub fn memory_stats(&self) -> &MemoryStats {
        &self.stats
    }

    pub fn execute_function(
        &mut self,
        func: &IrFunction,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        self.env.clear();
        self.sync_stack.clear();
        self.sync_stack.push(Vec::new());
        self.cancellation = concurrency::CancellationToken::new_root();
        self.stats = MemoryStats::default();

        for (i, param) in func.params.iter().enumerate() {
            if let Some(val) = args.get(i) {
                self.env.insert(param.name.clone(), val.clone());
            }
        }

        let exec_res = self.execute_block(&func.body);
        if exec_res.is_err() {
            for scope in &self.sync_stack {
                concurrency::cancel_all(scope);
            }
            self.cancellation.cancel();
        }
        let mut join_res: Result<concurrency::JoinSummary, concurrency::ExecutionError> =
            Ok(concurrency::JoinSummary::default());
        while let Some(root_handles) = self.sync_stack.pop() {
            if let Err(e) = concurrency::join_all(root_handles)
                && join_res.is_ok()
            {
                join_res = Err(e);
            }
        }

        let flow = match exec_res {
            Ok(flow) => flow,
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

        match flow {
            BlockFlow::Next(v) | BlockFlow::Return(v) => Ok(v),
            BlockFlow::Break => Err("'break' fuera de un bucle en tiempo de ejecución".into()),
            BlockFlow::Continue => {
                Err("'continue' fuera de un bucle en tiempo de ejecución".into())
            }
        }
    }

    fn execute_block(
        &mut self,
        stmts: &[IrStmt],
    ) -> Result<BlockFlow, concurrency::ExecutionError> {
        let mut last_val = Value::Unit;
        for stmt in stmts {
            if self.cancellation.is_cancelled() {
                return Err(concurrency::ExecutionError::Cancelled);
            }
            self.stats.steps += 1;
            self.limits.check_steps(self.stats.steps)?;
            match stmt {
                IrStmt::Let { name, value } => {
                    let val = eval_val!(self, value);
                    self.env.insert(name.clone(), val);
                    last_val = Value::Unit;
                }
                IrStmt::Assign { target, value } => {
                    let val = eval_val!(self, value);
                    self.env.insert(target.clone(), val);
                    last_val = Value::Unit;
                }
                IrStmt::ListPush { target, value } => {
                    let val = eval_val!(self, value);
                    match self.env.get_mut(target) {
                        Some(Value::List(items)) => {
                            self.limits.check_alloc(items.len() + 1, "List")?;
                            items.push(val);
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
                    last_val = Value::Unit;
                }
                IrStmt::While { condition, body } => {
                    loop {
                        if self.cancellation.is_cancelled() {
                            return Err(concurrency::ExecutionError::Cancelled);
                        }
                        self.stats.steps += 1;
                        self.limits.check_steps(self.stats.steps)?;
                        let cond_val = eval_val!(self, condition);
                        match cond_val {
                            Value::Bool(true) => match self.execute_block(body)? {
                                BlockFlow::Return(v) => return Ok(BlockFlow::Return(v)),
                                BlockFlow::Break => break,
                                BlockFlow::Continue | BlockFlow::Next(_) => {}
                            },
                            Value::Bool(false) => break,
                            _ => return Err("La condición de 'while' no evaluó a Bool".into()),
                        }
                    }
                    last_val = Value::Unit;
                }
                IrStmt::Break => return Ok(BlockFlow::Break),
                IrStmt::Continue => return Ok(BlockFlow::Continue),
                IrStmt::Expr(expr) => {
                    last_val = eval_val!(self, expr);
                }
                IrStmt::Drop(name) => {
                    println!("  [VM-MEM] Liberando memoria (Drop): {}", name);
                    self.env.remove(name);
                    self.stats.drops += 1;
                    self.stats.dropped_vars.push(name.clone());
                    last_val = Value::Unit;
                }
                IrStmt::Dup(name) => {
                    println!("  [VM-MEM] Incrementando ref (Dup): {}", name);
                    self.stats.dups += 1;
                    self.stats.duped_vars.push(name.clone());
                    last_val = Value::Unit;
                }
                IrStmt::Return(opt_expr) => {
                    let ret_val = match opt_expr {
                        Some(expr) => eval_val!(self, expr),
                        None => Value::Unit,
                    };
                    return Ok(BlockFlow::Return(ret_val));
                }
                IrStmt::Spawn(expr) => {
                    println!("  [VM-THREAD] Lanzando hilo concurrente Share-Nothing...");
                    let child_env =
                        concurrency::capture_spawn_env(expr, &mut self.env, &mut self.stats)?;
                    let functions = Arc::clone(&self.functions);
                    let expr_clone = expr.clone();
                    let child_limits = self.limits;
                    let child_cancellation = self.cancellation.child();
                    self.stats.spawns += 1;

                    let is_http_worker = child_env.values().any(concurrency::contains_http_reply);
                    let task_token = child_cancellation.clone();
                    let handle = thread::spawn(move || {
                        let task_outcome = {
                            let mut child_vm = VirtualMachine::new_for_thread(
                                functions,
                                child_env,
                                child_limits,
                                child_cancellation,
                            );
                            let res = child_vm.eval_expr(&expr_clone).map(|_| ());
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
                                        "[HTTP-WORKER] Contract/task failure isolated (Perceus Drop executed): {}",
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
                    last_val = Value::Unit;
                }
                IrStmt::Sync(inner) => {
                    self.sync_stack.push(Vec::new());
                    let block_res = self.execute_block(inner);
                    let handles = self.sync_stack.pop().unwrap_or_default();
                    if block_res.is_err() {
                        // This task's body is failing: cancel every descendant scope,
                        // not only the handles created by this innermost sync block.
                        self.cancellation.cancel();
                        concurrency::cancel_all(&handles);
                    }
                    let join_res = concurrency::join_all(handles);

                    let flow = match block_res {
                        Ok(flow) => flow,
                        Err(concurrency::ExecutionError::Runtime(error)) => {
                            return Err(error.into());
                        }
                        Err(concurrency::ExecutionError::Cancelled) => {
                            return Err(join_res
                                .err()
                                .unwrap_or(concurrency::ExecutionError::Cancelled));
                        }
                    };
                    if let Err(concurrency::ExecutionError::Runtime(error)) = join_res {
                        return Err(error.into());
                    }
                    if self.cancellation.is_cancelled() {
                        return Err(concurrency::ExecutionError::Cancelled);
                    }
                    match flow {
                        BlockFlow::Next(v) => last_val = v,
                        other => return Ok(other),
                    }
                }
                IrStmt::Assert { condition, message } => {
                    println!("  [VM-CONTRACT] Evaluando contrato...");
                    let val = eval_val!(self, condition);
                    if let Value::Bool(b) = val {
                        if !b {
                            return Err(format!("VIOLACIÓN DE CONTRATO: {}", message).into());
                        }
                        println!("  [VM-CONTRACT] ✅ Contrato superado.");
                    } else {
                        return Err("La condición del contrato no evaluó a un booleano".into());
                    }
                    last_val = Value::Unit;
                }
            }
        }
        if self.cancellation.is_cancelled() {
            return Err(concurrency::ExecutionError::Cancelled);
        }
        Ok(BlockFlow::Next(last_val))
    }

    fn eval_expr(&mut self, expr: &IrExpr) -> Result<BlockFlow, concurrency::ExecutionError> {
        if self.cancellation.is_cancelled() {
            return Err(concurrency::ExecutionError::Cancelled);
        }
        match expr {
            IrExpr::Literal(Literal::Int(v)) => Ok(BlockFlow::Next(Value::Int(*v))),
            IrExpr::Literal(Literal::Float(v)) => Ok(BlockFlow::Next(Value::Float(*v))),
            IrExpr::Literal(Literal::Bool(v)) => Ok(BlockFlow::Next(Value::Bool(*v))),
            IrExpr::Literal(Literal::String(v)) => Ok(BlockFlow::Next(Value::String(v.clone()))),

            IrExpr::Var(name) => {
                let val = self
                    .env
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("Variable no encontrada en VM: {}", name))?;
                Ok(BlockFlow::Next(val))
            }
            IrExpr::Move(name) => {
                println!(
                    "  [VM-MEM] Movimiento destructivo (Move in-place): {}",
                    name
                );
                self.stats.moves += 1;
                let val = self
                    .env
                    .remove(name)
                    .ok_or_else(|| format!("Variable vacía en Move: {}", name))?;
                Ok(BlockFlow::Next(val))
            }
            IrExpr::StructInit { name, fields } => {
                let mut eval_fields = HashMap::new();
                for (field_name, field_expr) in fields {
                    let val = eval_val!(self, field_expr);
                    eval_fields.insert(field_name.clone(), val);
                }
                Ok(BlockFlow::Next(Value::Struct {
                    name: name.clone(),
                    fields: eval_fields,
                }))
            }
            IrExpr::ListLiteral(elements) => {
                self.limits.check_alloc(elements.len(), "List")?;
                let mut items = Vec::with_capacity(elements.len());
                for elem in elements {
                    items.push(eval_val!(self, elem));
                }
                Ok(BlockFlow::Next(Value::List(items)))
            }
            IrExpr::Index { base, index } => {
                let base_val = eval_val!(self, base);
                let idx_val = eval_val!(self, index);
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
                        Ok(BlockFlow::Next(items[idx as usize].clone()))
                    }
                    (Value::Map(map), Value::String(key)) => Ok(map
                        .get(&key)
                        .cloned()
                        .map(BlockFlow::Next)
                        .ok_or_else(|| format!("Map key '{}' not found", key))?),
                    _ => Err("Indexing is only supported for List[Int] or Map[String]".into()),
                }
            }
            IrExpr::EnumInit {
                enum_name,
                variant,
                args,
            } => {
                let mut eval_args = Vec::with_capacity(args.len());
                for arg in args {
                    eval_args.push(eval_val!(self, arg));
                }
                Ok(BlockFlow::Next(Value::Enum {
                    enum_name: enum_name.clone(),
                    variant: variant.clone(),
                    args: eval_args,
                }))
            }
            IrExpr::Block(stmts) => self.execute_block(stmts),
            IrExpr::Match { target, arms } => {
                let target_val = eval_val!(self, target);
                for arm in arms {
                    if let Some(bindings) = match_eval::match_pattern(&arm.pattern, &target_val) {
                        drop(target_val);
                        let mut saved: Vec<(String, Option<Value>)> =
                            Vec::with_capacity(bindings.len());
                        for (k, v) in bindings {
                            let prev = self.env.insert(k.clone(), v);
                            saved.push((k, prev));
                        }
                        let res = self.execute_block(&arm.body);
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
                        return res;
                    }
                }
                Err("Ninguna rama del 'match' coincidió en tiempo de ejecución".into())
            }
            IrExpr::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let cond_val = eval_val!(self, condition);
                match cond_val {
                    Value::Bool(true) => self.execute_block(then_branch),
                    Value::Bool(false) => {
                        if let Some(else_b) = else_branch {
                            self.execute_block(else_b)
                        } else {
                            Ok(BlockFlow::Next(Value::Unit))
                        }
                    }
                    _ => Err("La condición de 'if' no evaluó a Bool".into()),
                }
            }
            IrExpr::Call { callee, args } => {
                let func_name = match &**callee {
                    IrExpr::Var(n) | IrExpr::Move(n) => n.clone(),
                    _ => return Err("Solo soportamos llamadas directas en esta VM".into()),
                };

                let mut eval_args = Vec::new();
                for arg in args {
                    eval_args.push(eval_val!(self, arg));
                }

                // Stack Frames aislados para closures capturados en variables locales
                if let Some(Value::Closure {
                    fn_name: lambda_fn,
                    captures,
                }) = self.env.get(&func_name).cloned()
                {
                    let user_func = self
                        .functions
                        .get(&lambda_fn)
                        .cloned()
                        .ok_or_else(|| format!("Closure target '{}' not found", lambda_fn))?;
                    let mut full_args = captures;
                    full_args.extend(eval_args);
                    let parent_env = std::mem::take(&mut self.env);
                    for (i, param) in user_func.params.iter().enumerate() {
                        if let Some(val) = full_args.get(i) {
                            self.env.insert(param.name.clone(), val.clone());
                        }
                    }

                    let result = self.execute_block(&user_func.body);
                    self.env = parent_env;
                    return match result? {
                        BlockFlow::Next(v) | BlockFlow::Return(v) => Ok(BlockFlow::Next(v)),
                        BlockFlow::Break => Err("'break' fuera de un bucle".into()),
                        BlockFlow::Continue => Err("'continue' fuera de un bucle".into()),
                    };
                }

                // Stack Frames aislados para funciones de usuario
                if let Some(user_func) = self.functions.get(&func_name).cloned() {
                    let parent_env = std::mem::take(&mut self.env);
                    for (i, param) in user_func.params.iter().enumerate() {
                        if let Some(val) = eval_args.get(i) {
                            self.env.insert(param.name.clone(), val.clone());
                        }
                    }

                    let result = self.execute_block(&user_func.body);
                    self.env = parent_env;
                    return match result? {
                        BlockFlow::Next(v) | BlockFlow::Return(v) => Ok(BlockFlow::Next(v)),
                        BlockFlow::Break => Err("'break' fuera de un bucle".into()),
                        BlockFlow::Continue => Err("'continue' fuera de un bucle".into()),
                    };
                }

                let native_val =
                    builtins::call_builtin(
                        &func_name,
                        eval_args,
                        &mut self.stats,
                        &self.limits,
                        &self.cancellation,
                    )?;
                Ok(BlockFlow::Next(native_val))
            }
            IrExpr::Closure { fn_name, captures } => {
                let mut cap_vals = Vec::with_capacity(captures.len());
                for cap in captures {
                    let v = self.env.get(cap).cloned().ok_or_else(|| {
                        format!("Variable capturada no encontrada en closure: '{}'", cap)
                    })?;
                    cap_vals.push(v);
                }
                Ok(BlockFlow::Next(Value::Closure {
                    fn_name: fn_name.clone(),
                    captures: cap_vals,
                }))
            }
            IrExpr::FieldAccess { base, field } => {
                let base_val = eval_val!(self, base);
                let val = match (base_val, field.as_str()) {
                    (Value::Tensor(v), "length") => Ok(Value::Int(v)),
                    (Value::Handle(NativeHandle::Matrix(m)), "length") => {
                        Ok(Value::Int((m.rows * m.cols) as i64))
                    }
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
                Ok(BlockFlow::Next(val))
            }
            IrExpr::Unary { op, operand } => {
                let val = eval_val!(self, operand);
                Ok(BlockFlow::Next(ops::eval_unary(op, val)?))
            }
            IrExpr::Binary { op, left, right } => {
                let l_val = eval_val!(self, left);
                let r_val = eval_val!(self, right);
                let out = ops::eval_binary(op, l_val, r_val)?;
                if let Value::String(ref s) = out {
                    self.limits.check_alloc(s.len(), "String")?;
                }
                Ok(BlockFlow::Next(out))
            }
        }
    }
}

#[cfg(test)]
mod cancellation_checkpoint_tests {
    use super::{VirtualMachine, concurrency};
    use crate::ir::{IrModule, IrStmt};

    #[test]
    fn ir_vm_stops_at_the_next_statement_checkpoint() {
        let module = IrModule {
            functions: Vec::new(),
            types: Vec::new(),
        };
        let mut vm = VirtualMachine::new(&module);
        vm.cancellation.cancel();

        let result = vm.execute_block(&[IrStmt::Drop("unused".to_string())]);

        assert!(matches!(
            result,
            Err(concurrency::ExecutionError::Cancelled)
        ));
    }

    #[test]
    fn parent_failure_cancels_and_joins_ir_vm_descendants() {
        use crate::ir::{IrExpr, IrFunction, IrType};

        let child = IrFunction {
            name: "child".to_string(),
            params: Vec::new(),
            return_type: IrType::Unit,
            is_task: true,
            body: vec![IrStmt::While {
                condition: IrExpr::Literal(crate::frontend::ast::Literal::Bool(true)),
                body: Vec::new(),
            }],
        };
        let parent = IrFunction {
            name: "parent".to_string(),
            params: Vec::new(),
            return_type: IrType::Unit,
            is_task: false,
            body: vec![
                IrStmt::Spawn(IrExpr::Call {
                    callee: Box::new(IrExpr::Var("child".to_string())),
                    args: Vec::new(),
                }),
                IrStmt::Assert {
                    condition: IrExpr::Literal(crate::frontend::ast::Literal::Bool(false)),
                    message: "parent failure".to_string(),
                },
            ],
        };
        let module = IrModule {
            functions: vec![child, parent],
            types: Vec::new(),
        };
        let mut vm = VirtualMachine::new(&module);

        let result = vm.execute_function(&module.functions[1], Vec::new());

        assert!(matches!(
            result,
            Err(message) if message == "VIOLACIÓN DE CONTRATO: parent failure"
        ));
    }
}
