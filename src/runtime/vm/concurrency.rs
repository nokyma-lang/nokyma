use super::{MemoryStats, Value};
use crate::ir::{IrExpr, IrStmt};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Hierarchical cooperative cancellation state shared by one task context.
///
/// Parent nodes keep only weak references to live children, so completed task
/// contexts are not retained by their ancestors. Cancellation is monotonic.
#[derive(Clone, Debug)]
pub(crate) struct CancellationToken {
    node: Arc<CancellationNode>,
}

#[derive(Debug)]
struct CancellationNode {
    cancelled: std::sync::atomic::AtomicBool,
    children: Mutex<Vec<std::sync::Weak<CancellationNode>>>,
}

impl CancellationToken {
    #[allow(dead_code)]
    pub(crate) fn new_root() -> Self {
        Self {
            node: Arc::new(CancellationNode {
                cancelled: std::sync::atomic::AtomicBool::new(false),
                children: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Child cancellation is isolated; parent cancellation propagates down.
    #[allow(dead_code)]
    pub(crate) fn child(&self) -> Self {
        let child = Arc::new(CancellationNode {
            cancelled: std::sync::atomic::AtomicBool::new(false),
            children: Mutex::new(Vec::new()),
        });
        let mut children = self
            .node
            .children
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self
            .node
            .cancelled
            .load(std::sync::atomic::Ordering::Acquire)
        {
            child
                .cancelled
                .store(true, std::sync::atomic::Ordering::Release);
        }
        children.retain(|entry| entry.strong_count() > 0);
        children.push(Arc::downgrade(&child));
        drop(children);
        Self { node: child }
    }

    #[allow(dead_code)]
    pub(crate) fn cancel(&self) {
        self.node.cancel_tree();
    }

    #[allow(dead_code)]
    pub(crate) fn is_cancelled(&self) -> bool {
        self.node
            .cancelled
            .load(std::sync::atomic::Ordering::Acquire)
    }
}

impl CancellationNode {
    fn cancel_tree(&self) {
        if self
            .cancelled
            .swap(true, std::sync::atomic::Ordering::AcqRel)
        {
            return;
        }
        // Snapshot under the registry lock; recurse only after releasing it.
        let descendants = {
            let mut children = self
                .children
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            children.retain(|entry| entry.strong_count() > 0);
            children
                .iter()
                .filter_map(std::sync::Weak::upgrade)
                .collect::<Vec<_>>()
        };
        for child in descendants {
            child.cancel_tree();
        }
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::CancellationToken;

    #[test]
    fn cancellation_propagates_only_to_descendants() {
        let root = CancellationToken::new_root();
        let left = root.child();
        let right = root.child();
        let grandchild = left.child();
        left.cancel();
        assert!(!root.is_cancelled());
        assert!(left.is_cancelled());
        assert!(grandchild.is_cancelled());
        assert!(!right.is_cancelled());
    }

    #[test]
    fn parent_cancellation_reaches_existing_and_future_children() {
        let root = CancellationToken::new_root();
        let existing = root.child();
        root.cancel();
        let future = root.child();
        assert!(root.is_cancelled());
        assert!(existing.is_cancelled());
        assert!(future.is_cancelled());
    }

    #[test]
    fn cancellation_is_idempotent_and_child_cannot_cancel_parent() {
        let root = CancellationToken::new_root();
        let child = root.child();
        child.cancel();
        child.cancel();
        assert!(!root.is_cancelled());
        assert!(child.is_cancelled());
        assert!(!root.child().is_cancelled());
    }

    #[test]
    fn dropped_children_are_not_kept_alive_by_parent() {
        let root = CancellationToken::new_root();
        {
            let _child = root.child();
        }
        let next = root.child();
        root.cancel();
        assert!(next.is_cancelled());
    }
}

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
