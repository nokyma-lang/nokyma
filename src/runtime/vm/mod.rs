//! Máquina virtual de referencia sobre `Nokyma IR` ([`VirtualMachine`]), valores dinámicos ([`Value`])
//! y cuotas deterministas de seguridad ([`VmLimits`]).
//!
//! Comparte con [`crate::runtime::bytecode::BytecodeVm`] las primitivas de concurrencia ([`ChannelHandle`]),
//! capacidades nativas ([`crate::stdlib::caps::NativeHandle`]) y estadísticas de memoria Perceus ([`MemoryStats`]).

pub mod budget;
pub(crate) mod builtins;
pub(crate) mod concurrency;
pub(crate) mod match_eval;
pub(crate) mod ops;

pub use budget::{
    BudgetReservation, BudgetResource, BudgetSnapshot, ResourceBudget, TrackedJsonDoc, TrackedList,
    TrackedMap,
};
pub use concurrency::ChannelHandle;

use crate::frontend::ast::Literal;
use crate::ir::*;
use crate::stdlib::caps::NativeHandle;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::{Arc, OnceLock, RwLock};
use std::thread;

/// Hasher FNV-1a de 64 bits sin sobrecarga SipHash para mapas de ejecución (`NkFastMap`).
/// El orden canónico determinista se preserva en serialización (`json_encode`, `map_keys`, `format_value`).
#[derive(Default, Clone, Copy)]
pub struct FnvHasher(u64);

impl Hasher for FnvHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 {
            0xcbf29ce484222325u64
        } else {
            self.0
        };
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3u64);
        }
        self.0 = h;
    }
}

/// Mapa compacto de alto rendimiento respaldado por FNV-1a (`O(1)` lookup/insert).
pub type NkFastMap = HashMap<String, Value, BuildHasherDefault<FnvHasher>>;

/// Construye un [`NkFastMap`] vacío.
#[inline]
pub fn new_fast_map() -> NkFastMap {
    HashMap::with_hasher(BuildHasherDefault::<FnvHasher>::default())
}

/// Construye un [`NkFastMap`] con capacidad inicial reservada.
#[inline]
pub fn new_fast_map_with_capacity(cap: usize) -> NkFastMap {
    HashMap::with_capacity_and_hasher(cap, BuildHasherDefault::<FnvHasher>::default())
}

const INTERN_MAX_LEN: usize = 64;
const INTERN_MAX_ENTRIES: usize = 65_536;

type InternTable = HashMap<String, Arc<String>, BuildHasherDefault<FnvHasher>>;

static STRING_INTERNER: OnceLock<RwLock<InternTable>> = OnceLock::new();

/// Interna cadenas cortas (`<= 64` bytes) en una tabla acotada para compartir `Arc<String>`
/// entre constantes de bytecode, claves JSON y nombres de campos sin fugas de memoria.
#[inline]
pub fn intern_str(s: &str) -> Arc<String> {
    if s.len() > INTERN_MAX_LEN {
        return Arc::new(s.to_owned());
    }
    let table = STRING_INTERNER.get_or_init(|| {
        RwLock::new(HashMap::with_hasher(
            BuildHasherDefault::<FnvHasher>::default(),
        ))
    });
    if let Ok(guard) = table.read()
        && let Some(existing) = guard.get(s)
    {
        return Arc::clone(existing);
    }
    if let Ok(mut guard) = table.write() {
        if let Some(existing) = guard.get(s) {
            return Arc::clone(existing);
        }
        let arc = Arc::new(s.to_owned());
        if guard.len() < INTERN_MAX_ENTRIES {
            guard.insert(s.to_owned(), Arc::clone(&arc));
        }
        return arc;
    }
    Arc::new(s.to_owned())
}

/// Payload en heap para variantes `Value::Enum`.
#[derive(Debug, Clone)]
pub struct EnumData {
    pub enum_name: String,
    pub variant: String,
    pub args: Vec<Value>,
}

/// Payload en heap para variantes `Value::Struct`.
#[derive(Debug, Clone)]
pub struct StructData {
    pub name: String,
    pub fields: NkFastMap,
}

/// Payload en heap para variantes `Value::Closure`.
#[derive(Debug, Clone)]
pub struct ClosureData {
    pub fn_name: String,
    pub captures: Vec<Value>,
}

/// Representación dinámica compacta de valores en tiempo de ejecución (`<= 16` bytes en 64-bit).
#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    String(Arc<String>),
    Tensor(i64),
    List(Arc<TrackedList>),
    Map(Arc<TrackedMap>),
    Channel(ChannelHandle),
    Handle(Arc<NativeHandle>),
    Enum(Box<EnumData>),
    Struct(Box<StructData>),
    Closure(Box<ClosureData>),
    Unit,
}

impl Value {
    /// Crea un `Value::String` usando la tabla de interning para cadenas cortas.
    #[inline]
    pub fn str(s: impl AsRef<str>) -> Self {
        let r = s.as_ref();
        if r.len() <= INTERN_MAX_LEN {
            Value::String(intern_str(r))
        } else {
            Value::String(Arc::new(r.to_owned()))
        }
    }

    /// Crea un `Value::String` desde un `String` ya alocado sin bloquear el interner global.
    #[inline]
    pub fn from_string(s: String) -> Self {
        Value::String(Arc::new(s))
    }

    #[inline]
    pub fn list(items: Vec<Value>) -> Self {
        Value::List(Arc::new(TrackedList::new(items)))
    }

    #[inline]
    pub fn list_with_budget(
        items: Vec<Value>,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<Self, String> {
        Ok(Value::List(Arc::new(TrackedList::with_budget(
            items, budget,
        )?)))
    }

    #[inline]
    pub fn map(map: NkFastMap) -> Self {
        Value::Map(Arc::new(TrackedMap::new(map)))
    }

    #[inline]
    pub fn map_with_budget(
        map: NkFastMap,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<Self, String> {
        Ok(Value::Map(Arc::new(TrackedMap::with_budget(map, budget)?)))
    }

    #[inline]
    pub fn handle(h: NativeHandle) -> Self {
        Value::Handle(Arc::new(h))
    }

    #[inline]
    pub fn enum_val(
        enum_name: impl Into<String>,
        variant: impl Into<String>,
        args: Vec<Value>,
    ) -> Self {
        Value::Enum(Box::new(EnumData {
            enum_name: enum_name.into(),
            variant: variant.into(),
            args,
        }))
    }

    #[inline]
    pub fn struct_val(name: impl Into<String>, fields: NkFastMap) -> Self {
        Value::Struct(Box::new(StructData {
            name: name.into(),
            fields,
        }))
    }

    #[inline]
    pub fn closure_val(fn_name: impl Into<String>, captures: Vec<Value>) -> Self {
        Value::Closure(Box::new(ClosureData {
            fn_name: fn_name.into(),
            captures,
        }))
    }

    #[inline]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    #[inline]
    pub fn as_handle(&self) -> Option<&NativeHandle> {
        match self {
            Value::Handle(h) => Some(h.as_ref()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VmLimits {
    pub max_steps: Option<u64>,
    pub max_collection_items: Option<usize>,
    /// Unified memory ceiling in bytes shared across Bytecode VM and WASM backends (Phase 58 `#244`).
    pub max_memory_bytes: Option<usize>,
}

impl VmLimits {
    /// Default unified step budget (1,000,000 steps) shared across Bytecode VM and WASM.
    pub const DEFAULT_MAX_STEPS: u64 = 1_000_000;
    /// Default unified memory budget (16 MiB = 256 WASM pages) shared across Bytecode VM and WASM.
    pub const DEFAULT_MAX_MEMORY_BYTES: usize = 16 * 1024 * 1024;

    /// Constructs a unified budget applicable to both Bytecode VM and WASM execution.
    pub fn unified_budget(
        max_steps: u64,
        max_memory_bytes: usize,
        max_collection_items: Option<usize>,
    ) -> Self {
        Self {
            max_steps: Some(max_steps),
            max_collection_items,
            max_memory_bytes: Some(max_memory_bytes),
        }
    }

    pub fn effective_max_steps(&self) -> u64 {
        self.max_steps.unwrap_or(Self::DEFAULT_MAX_STEPS)
    }

    pub fn effective_max_memory_bytes(&self) -> usize {
        self.max_memory_bytes
            .unwrap_or(Self::DEFAULT_MAX_MEMORY_BYTES)
            .max(65_536)
    }

    /// Converts `effective_max_memory_bytes()` to 64 KiB WebAssembly linear memory pages.
    pub fn to_wasm_memory_pages(&self) -> u32 {
        let bytes = self.effective_max_memory_bytes();
        let pages = bytes.div_ceil(65_536);
        (pages as u32).clamp(1, 65_536)
    }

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
        if let Some(max_bytes) = self.max_memory_bytes {
            // Conservative 16-byte-per-item estimate for CompactValue collections.
            let est_bytes = items.saturating_mul(16);
            if est_bytes > max_bytes {
                return Err(format!(
                    "CUOTA DE MEMORIA VM EXCEDIDA: {} solicitó ~{} bytes (máximo permitido: {} bytes)",
                    kind, est_bytes, max_bytes
                ));
            }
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
    budget: Option<Arc<ResourceBudget>>,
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
            budget: None,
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
        budget: Option<Arc<ResourceBudget>>,
        cancellation: concurrency::CancellationToken,
    ) -> Self {
        Self {
            env,
            functions,
            sync_stack: vec![Vec::new()],
            cancellation,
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
        self.budget = self.limits.max_memory_bytes.map(ResourceBudget::new);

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
        // Release all top-level environment bindings immediately so live reservations
        // reflect only the returned value (or zero on error/primitive return).
        self.env.clear();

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
                    let task_reservation = match &self.budget {
                        Some(b) => Some(
                            b.try_reserve(BudgetResource::ChildTask, budget::CHILD_TASK_BYTES)?,
                        ),
                        None => None,
                    };
                    let child_env =
                        concurrency::capture_spawn_env(expr, &mut self.env, &mut self.stats)?;
                    let functions = Arc::clone(&self.functions);
                    let expr_clone = expr.clone();
                    let child_limits = self.limits;
                    let child_budget = self.budget.clone();
                    let child_cancellation = self.cancellation.child();
                    self.stats.spawns += 1;

                    let is_http_worker = child_env.values().any(concurrency::contains_http_reply);
                    let task_token = child_cancellation.clone();
                    let handle = thread::spawn(move || {
                        let task_outcome = {
                            let _task_reservation = task_reservation;
                            let mut child_vm = VirtualMachine::new_for_thread(
                                functions,
                                child_env,
                                child_limits,
                                child_budget,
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
            IrExpr::Literal(Literal::String(v)) => Ok(BlockFlow::Next(Value::str(v))),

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
                let mut eval_fields = new_fast_map_with_capacity(fields.len());
                for (field_name, field_expr) in fields {
                    let val = eval_val!(self, field_expr);
                    eval_fields.insert(field_name.clone(), val);
                }
                Ok(BlockFlow::Next(Value::struct_val(
                    name.clone(),
                    eval_fields,
                )))
            }
            IrExpr::ListLiteral(elements) => {
                self.limits.check_alloc(elements.len(), "List")?;
                let mut items = Vec::with_capacity(elements.len());
                for elem in elements {
                    items.push(eval_val!(self, elem));
                }
                Ok(BlockFlow::Next(Value::list_with_budget(
                    items,
                    self.budget.as_ref(),
                )?))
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
                        .get(key.as_str())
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
                Ok(BlockFlow::Next(Value::enum_val(
                    enum_name.clone(),
                    variant.clone(),
                    eval_args,
                )))
            }
            IrExpr::Block(stmts) => self.execute_block(stmts),
            IrExpr::Match { target, arms } => {
                let target_val = eval_val!(self, target);
                for arm in arms {
                    if match_eval::pattern_matches(&arm.pattern, &target_val) {
                        let bindings = match_eval::bind_pattern(&arm.pattern, target_val);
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
                if let Some(Value::Closure(closure)) = self.env.get(&func_name).cloned() {
                    let lambda_fn = closure.fn_name;
                    let captures = closure.captures;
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

                let native_val = builtins::call_builtin(
                    &func_name,
                    eval_args,
                    &mut self.stats,
                    &self.limits,
                    self.budget.as_ref(),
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
                Ok(BlockFlow::Next(Value::closure_val(
                    fn_name.clone(),
                    cap_vals,
                )))
            }
            IrExpr::FieldAccess { base, field } => {
                let base_val = eval_val!(self, base);
                let val =
                    match (&base_val, field.as_str()) {
                        (Value::Tensor(v), "length") => Ok(Value::Int(*v)),
                        (Value::Handle(h), "length")
                            if matches!(h.as_ref(), NativeHandle::Matrix(_)) =>
                        {
                            if let NativeHandle::Matrix(m) = h.as_ref() {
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

    #[test]
    fn compact_value_size_is_at_most_16_bytes() {
        let sz = std::mem::size_of::<super::Value>();
        assert!(
            sz <= 16,
            "Value must stay <= 16 bytes for cache locality and low RSS, got {} bytes",
            sz
        );
    }

    #[test]
    fn string_interning_shares_arc_for_short_strings() {
        let a = super::intern_str("pet_shop_key");
        let b = super::intern_str("pet_shop_key");
        assert!(std::sync::Arc::ptr_eq(&a, &b));
    }
}
