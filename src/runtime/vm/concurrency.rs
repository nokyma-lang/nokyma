use super::{MemoryStats, Value};
use crate::ir::{IrExpr, IrStmt};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

struct ChanInner {
    queue: Mutex<VecDeque<Value>>,
    not_empty: Condvar,
    not_full: Condvar,
    cap: Option<usize>,
}

/// Canal Share-Nothing tipado y thread-safe (unbounded o bounded con backpressure y timeout).
#[derive(Clone)]
pub struct ChannelHandle {
    inner: Arc<ChanInner>,
}

impl ChannelHandle {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(ChanInner {
                queue: Mutex::new(VecDeque::new()),
                not_empty: Condvar::new(),
                not_full: Condvar::new(),
                cap: None,
            }),
        }
    }

    pub fn bounded(cap: usize) -> Self {
        Self {
            inner: Arc::new(ChanInner {
                queue: Mutex::new(VecDeque::with_capacity(cap.max(1))),
                not_empty: Condvar::new(),
                not_full: Condvar::new(),
                cap: Some(cap.max(1)),
            }),
        }
    }

    pub fn send(&self, val: Value) -> Result<(), String> {
        let mut q = self
            .inner
            .queue
            .lock()
            .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
        if let Some(cap) = self.inner.cap {
            while q.len() >= cap {
                q = self
                    .inner
                    .not_full
                    .wait(q)
                    .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
            }
        }
        q.push_back(val);
        self.inner.not_empty.notify_one();
        Ok(())
    }

    pub fn recv(&self) -> Result<Value, String> {
        let mut q = self
            .inner
            .queue
            .lock()
            .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
        while q.is_empty() {
            q = self
                .inner
                .not_empty
                .wait(q)
                .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
        }
        let v = q.pop_front().unwrap();
        self.inner.not_full.notify_one();
        Ok(v)
    }

    pub fn recv_timeout_or(&self, timeout_ms: u64, default: Value) -> Result<Value, String> {
        let mut q = self
            .inner
            .queue
            .lock()
            .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
        if let Some(v) = q.pop_front() {
            self.inner.not_full.notify_one();
            return Ok(v);
        }
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        while q.is_empty() {
            let now = Instant::now();
            if now >= deadline {
                return Ok(default);
            }
            let remaining = deadline - now;
            let (guard, wait_res) = self
                .inner
                .not_empty
                .wait_timeout(q, remaining)
                .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
            q = guard;
            if wait_res.timed_out() && q.is_empty() {
                return Ok(default);
            }
        }
        let v = q.pop_front().unwrap();
        self.inner.not_full.notify_one();
        Ok(v)
    }
}

impl Default for ChannelHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for ChannelHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Channel(<open>)")
    }
}

/// Extrae únicamente las variables capturadas por una expresión `spawn` desde el entorno padre,
/// moviendo las variables marcadas como `Move` y clonando los handles `Var` para total aislamiento.
pub(super) fn capture_spawn_env(
    expr: &IrExpr,
    parent_env: &mut HashMap<String, Value>,
    stats: &mut MemoryStats,
) -> Result<HashMap<String, Value>, String> {
    let mut needed: HashMap<String, bool> = HashMap::new();
    collect_expr_vars(expr, &mut needed);

    let mut child_env = HashMap::with_capacity(needed.len());
    for (name, is_moved) in needed {
        if is_moved {
            let val = parent_env
                .remove(&name)
                .ok_or_else(|| format!("Variable vacía al mover a hilo (spawn): {}", name))?;
            stats.moves += 1;
            child_env.insert(name, val);
        } else {
            let val = parent_env.get(&name).cloned().ok_or_else(|| {
                format!("Variable no encontrada al capturar para spawn: {}", name)
            })?;
            child_env.insert(name, val);
        }
    }

    Ok(child_env)
}

pub(crate) fn collect_expr_vars(expr: &IrExpr, out: &mut HashMap<String, bool>) {
    match expr {
        IrExpr::Var(name) => {
            out.entry(name.clone()).or_insert(false);
        }
        IrExpr::Move(name) => {
            out.insert(name.clone(), true);
        }
        IrExpr::Call { callee, args } => {
            if !matches!(&**callee, IrExpr::Var(_) | IrExpr::Move(_)) {
                collect_expr_vars(callee, out);
            }
            for a in args {
                collect_expr_vars(a, out);
            }
        }
        IrExpr::FieldAccess { base, .. } => collect_expr_vars(base, out),
        IrExpr::Binary { left, right, .. } => {
            collect_expr_vars(left, out);
            collect_expr_vars(right, out);
        }
        IrExpr::Unary { operand, .. } => collect_expr_vars(operand, out),
        IrExpr::StructInit { fields, .. } => {
            for (_, v) in fields {
                collect_expr_vars(v, out);
            }
        }
        IrExpr::ListLiteral(elems) => {
            for e in elems {
                collect_expr_vars(e, out);
            }
        }
        IrExpr::Index { base, index } => {
            collect_expr_vars(base, out);
            collect_expr_vars(index, out);
        }
        IrExpr::EnumInit { args, .. } => {
            for a in args {
                collect_expr_vars(a, out);
            }
        }
        IrExpr::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expr_vars(condition, out);
            collect_block_vars(then_branch, out);
            if let Some(eb) = else_branch {
                collect_block_vars(eb, out);
            }
        }
        IrExpr::Block(stmts) => collect_block_vars(stmts, out),
        IrExpr::Match { target, arms } => {
            collect_expr_vars(target, out);
            for arm in arms {
                collect_block_vars(&arm.body, out);
            }
        }
        IrExpr::Closure { captures, .. } => {
            for cap in captures {
                out.entry(cap.clone()).or_insert(false);
            }
        }
        IrExpr::Literal(_) => {}
    }
}

fn collect_block_vars(stmts: &[IrStmt], out: &mut HashMap<String, bool>) {
    for stmt in stmts {
        match stmt {
            IrStmt::Let { value, .. }
            | IrStmt::Assign { value, .. }
            | IrStmt::ListPush { value, .. }
            | IrStmt::Expr(value)
            | IrStmt::Spawn(value) => collect_expr_vars(value, out),
            IrStmt::Return(Some(e)) => collect_expr_vars(e, out),
            IrStmt::Assert { condition, .. } => collect_expr_vars(condition, out),
            IrStmt::While { condition, body } => {
                collect_expr_vars(condition, out);
                collect_block_vars(body, out);
            }
            IrStmt::Sync(inner) => collect_block_vars(inner, out),
            IrStmt::Return(None)
            | IrStmt::Break
            | IrStmt::Continue
            | IrStmt::Dup(_)
            | IrStmt::Drop(_) => {}
        }
    }
}

/// Espera a todos los hilos de un bloque `sync` (concurrencia estructurada) sin dejar huérfanos.
pub(crate) fn join_all(handles: Vec<JoinHandle<Result<(), String>>>) -> Result<(), String> {
    let mut first_err: Option<String> = None;
    for handle in handles {
        match handle.join() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
            Err(_) => {
                if first_err.is_none() {
                    first_err = Some("Pánico inesperado en hilo concurrente (spawn)".into());
                }
            }
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Returns `true` if `val` owns (directly or inside a struct/enum) an `HttpReply` handle,
/// marking the spawned task as an HTTP request worker with task-scoped contract failure isolation.
pub(crate) fn contains_http_reply(val: &Value) -> bool {
    match val {
        Value::Handle(crate::stdlib::caps::NativeHandle::HttpReply(_)) => true,
        Value::Enum { args, .. } => args.iter().any(contains_http_reply),
        Value::Struct { fields, .. } => fields.values().any(contains_http_reply),
        Value::List(items) => items.iter().any(contains_http_reply),
        _ => false,
    }
}
