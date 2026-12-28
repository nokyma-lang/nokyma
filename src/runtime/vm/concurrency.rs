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

/// A cancellation wakeup synchronizes with its resource mutex before notifying.
pub(crate) trait CancelWake: Send + Sync {
    fn wake(&self);
}

/// Keeps a wake target alive only for the lifetime of one blocking wait.
pub(crate) struct WakeRegistration {
    _wake: Arc<dyn CancelWake>,
}

#[derive(Debug)]
struct CancellationNode {
    _parent: Option<Arc<CancellationNode>>,
    cancelled: std::sync::atomic::AtomicBool,
    children: Mutex<Vec<std::sync::Weak<CancellationNode>>>,
    waiters: Mutex<Vec<std::sync::Weak<dyn CancelWake>>>,
}

// Releasing a deep child-token chain must not recursively drop every parent.
// Each uniquely-owned ancestor is unwrapped and detached iteratively; shared
// ancestors remain owned by their other live token handles.
impl Drop for CancellationNode {
    fn drop(&mut self) {
        let mut parent = self._parent.take();
        while let Some(parent_node) = parent {
            match Arc::try_unwrap(parent_node) {
                Ok(mut node) => {
                    parent = node._parent.take();
                }
                Err(shared) => {
                    drop(shared);
                    break;
                }
            }
        }
    }
}

impl CancellationToken {
    #[allow(dead_code)]
    pub(crate) fn new_root() -> Self {
        Self {
            node: Arc::new(CancellationNode {
                _parent: None,
                cancelled: std::sync::atomic::AtomicBool::new(false),
                children: Mutex::new(Vec::new()),
                waiters: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Child cancellation is isolated; parent cancellation propagates down.
    #[allow(dead_code)]
    pub(crate) fn child(&self) -> Self {
        let child = Arc::new(CancellationNode {
            _parent: Some(self.node.clone()),
            cancelled: std::sync::atomic::AtomicBool::new(false),
            children: Mutex::new(Vec::new()),
            waiters: Mutex::new(Vec::new()),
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

    /// Register before acquiring the resource mutex. The caller must then
    /// recheck cancellation and its wait predicate under that mutex before wait.
    pub(crate) fn register_wake(&self, wake: Arc<dyn CancelWake>) -> WakeRegistration {
        let mut waiters = self
            .node
            .waiters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        waiters.retain(|entry| entry.strong_count() > 0);
        let already_cancelled = self
            .node
            .cancelled
            .load(std::sync::atomic::Ordering::Acquire);
        if !already_cancelled {
            waiters.push(Arc::downgrade(&wake));
        }
        drop(waiters);
        if already_cancelled {
            wake.wake();
        }
        WakeRegistration { _wake: wake }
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
    fn wake_waiters(&self) {
        let targets = {
            let mut waiters = self
                .waiters
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let targets = waiters
                .iter()
                .filter_map(std::sync::Weak::upgrade)
                .collect::<Vec<_>>();
            // Cancellation is monotonic: late registrations wake immediately,
            // so the registry can release every weak entry after this snapshot.
            waiters.clear();
            targets
        };
        // Do not invoke wake targets while holding the token registry lock.
        for target in targets {
            target.wake();
        }
    }

    fn live_children(&self) -> Vec<Arc<CancellationNode>> {
        let mut children = self
            .children
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        children.retain(|entry| entry.strong_count() > 0);
        children
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .collect()
    }

    fn cancel_tree(&self) {
        // Always walk descendants, even when this node was already cancelled.
        // Another concurrent cancellation may have marked it but not yet visited
        // its children; stopping here would let this traversal finish too early.
        self.cancelled
            .store(true, std::sync::atomic::Ordering::Release);
        self.wake_waiters();

        // Walk iteratively: deeply nested task trees must not consume call stack.
        let mut pending = self.live_children();
        while let Some(node) = pending.pop() {
            node.cancelled
                .store(true, std::sync::atomic::Ordering::Release);
            node.wake_waiters();
            pending.extend(node.live_children());
        }
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::CancellationToken;
    use std::sync::{Arc, Barrier, Mutex};
    use std::thread;

    struct CountingWake(std::sync::atomic::AtomicUsize);

    impl super::CancelWake for CountingWake {
        fn wake(&self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        }
    }

    #[test]
    fn cancellation_wakes_registered_waiters_once() {
        let token = CancellationToken::new_root();
        let wake = Arc::new(CountingWake(std::sync::atomic::AtomicUsize::new(0)));
        let _registration = token.register_wake(wake.clone());
        token.cancel();
        assert_eq!(wake.0.load(std::sync::atomic::Ordering::Acquire), 1);
    }

    #[test]
    fn cancellation_clears_the_wake_registry_after_snapshot() {
        let token = CancellationToken::new_root();
        let wake = Arc::new(CountingWake(std::sync::atomic::AtomicUsize::new(0)));
        let _registration = token.register_wake(wake.clone());

        token.cancel();

        assert!(token.node.waiters.lock().unwrap().is_empty());
        assert_eq!(wake.0.load(std::sync::atomic::Ordering::Acquire), 1);
    }

    #[test]
    fn registering_after_cancellation_wakes_immediately() {
        let token = CancellationToken::new_root();
        token.cancel();
        let wake = Arc::new(CountingWake(std::sync::atomic::AtomicUsize::new(0)));
        let _registration = token.register_wake(wake.clone());
        assert_eq!(wake.0.load(std::sync::atomic::Ordering::Acquire), 1);
    }

    #[test]
    fn parent_cancellation_wakes_descendant_waiters() {
        let root = CancellationToken::new_root();
        let child = root.child();
        let root_wake = Arc::new(CountingWake(std::sync::atomic::AtomicUsize::new(0)));
        let child_wake = Arc::new(CountingWake(std::sync::atomic::AtomicUsize::new(0)));
        let _root_registration = root.register_wake(root_wake.clone());
        let _child_registration = child.register_wake(child_wake.clone());
        root.cancel();
        assert_eq!(root_wake.0.load(std::sync::atomic::Ordering::Acquire), 1);
        assert_eq!(child_wake.0.load(std::sync::atomic::Ordering::Acquire), 1);
    }

    #[test]
    fn concurrent_registration_and_cancellation_never_lose_wakeup() {
        use std::sync::Barrier;
        for _ in 0..128 {
            let token = CancellationToken::new_root();
            let barrier = Arc::new(Barrier::new(2));
            let register_token = token.clone();
            let register_barrier = Arc::clone(&barrier);
            let wake = Arc::new(CountingWake(std::sync::atomic::AtomicUsize::new(0)));
            let register_wake = Arc::clone(&wake);
            let register = thread::spawn(move || {
                register_barrier.wait();
                let _registration = register_token.register_wake(register_wake);
                register_barrier.wait();
            });
            barrier.wait();
            token.cancel();
            barrier.wait();
            register.join().unwrap();
            assert_eq!(wake.0.load(std::sync::atomic::Ordering::Acquire), 1);
        }
    }

    #[test]
    fn dropped_wake_registrations_do_not_retain_wait_targets() {
        let token = CancellationToken::new_root();
        let wake = Arc::new(CountingWake(std::sync::atomic::AtomicUsize::new(0)));
        let weak = Arc::downgrade(&wake);
        let registration = token.register_wake(wake.clone());

        drop(registration);
        drop(wake);

        assert!(weak.upgrade().is_none());

        let next_wake = Arc::new(CountingWake(std::sync::atomic::AtomicUsize::new(0)));
        let _next_registration = token.register_wake(next_wake.clone());
        assert_eq!(
            token.node.waiters.lock().unwrap().len(),
            1,
            "registering a new waiter should prune the stale weak entry"
        );
    }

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
    fn child_token_keeps_parent_context_alive_after_parent_handle_drops() {
        let root = CancellationToken::new_root();
        let weak_root = Arc::downgrade(&root.node);
        let child = root.child();

        drop(root);
        assert!(
            weak_root.upgrade().is_some(),
            "a live child token must retain its parent cancellation context"
        );

        drop(child);
        assert!(
            weak_root.upgrade().is_none(),
            "the parent context should be released after its final child handle drops"
        );
    }
    #[test]
    fn dropped_children_are_released_and_weak_entries_are_pruned() {
        let root = CancellationToken::new_root();
        let child = root.child();
        let weak_child = Arc::downgrade(&child.node);
        assert_eq!(
            root.node.children.lock().unwrap().len(),
            1,
            "parent should register the live child"
        );

        drop(child);

        assert!(
            weak_child.upgrade().is_none(),
            "parent must not keep the child alive"
        );

        let next = root.child();
        assert_eq!(
            root.node.children.lock().unwrap().len(),
            1,
            "registering another child should prune the stale weak entry"
        );
        root.cancel();
        assert!(next.is_cancelled());
    }

    #[test]
    fn parent_cancellation_walks_descendants_of_already_cancelled_child() {
        let root = CancellationToken::new_root();
        let child = root.child();
        let grandchild = child.child();

        // Model the interleaving where the child has been marked cancelled,
        // but its own cancellation traversal has not reached its descendants.
        child
            .node
            .cancelled
            .store(true, std::sync::atomic::Ordering::Release);

        root.cancel();

        assert!(root.is_cancelled());
        assert!(child.is_cancelled());
        assert!(
            grandchild.is_cancelled(),
            "parent cancellation must not skip descendants of an already-cancelled child"
        );
    }

    #[test]
    fn cancellation_handles_deeply_nested_task_trees_without_stack_overflow() {
        const DEPTH: usize = 10_000;

        let root = CancellationToken::new_root();
        let mut current = root.clone();
        let mut chain = Vec::with_capacity(DEPTH);

        for _ in 0..DEPTH {
            current = current.child();
            chain.push(current.clone());
        }

        root.cancel();

        assert!(root.is_cancelled());
        assert_eq!(chain.len(), DEPTH);
        assert!(
            chain.iter().all(CancellationToken::is_cancelled),
            "cancellation must reach every descendant in a deeply nested task tree"
        );
    }

    #[test]
    fn concurrent_child_registration_and_parent_cancellation_do_not_lose_cancellation() {
        const CHILDREN: usize = 256;

        for _ in 0..32 {
            let root = CancellationToken::new_root();
            let barrier = Arc::new(Barrier::new(2));
            let created = Arc::new(Mutex::new(Vec::with_capacity(CHILDREN * 2)));

            let creator_root = root.clone();
            let creator_barrier = Arc::clone(&barrier);
            let creator_created = Arc::clone(&created);
            let creator = thread::spawn(move || {
                creator_barrier.wait();
                for _ in 0..CHILDREN {
                    let child = creator_root.child();
                    let grandchild = child.child();
                    let mut tokens = creator_created.lock().unwrap();
                    tokens.push(child);
                    tokens.push(grandchild);
                }
            });

            let cancel_root = root.clone();
            let cancel_barrier = Arc::clone(&barrier);
            let canceller = thread::spawn(move || {
                cancel_barrier.wait();
                cancel_root.cancel();
            });

            creator.join().unwrap();
            canceller.join().unwrap();

            assert!(root.is_cancelled());
            let tokens = created.lock().unwrap();
            assert_eq!(tokens.len(), CHILDREN * 2);
            assert!(
                tokens.iter().all(CancellationToken::is_cancelled),
                "every child and grandchild created during cancellation must observe it"
            );
        }
    }
}

struct ChanInner {
    queue: Mutex<VecDeque<Value>>,
    not_empty: Condvar,
    not_full: Condvar,
    cap: Option<usize>,
    #[cfg(test)]
    waiters: std::sync::atomic::AtomicUsize,
}

struct ChannelWake {
    inner: Arc<ChanInner>,
}

impl CancelWake for ChannelWake {
    fn wake(&self) {
        // Taking the resource mutex closes the check-to-wait race: a waiter
        // either observes cancellation before sleeping or is notified after
        // Condvar::wait atomically releases this mutex.
        let _queue = self
            .inner
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.inner.not_empty.notify_all();
        self.inner.not_full.notify_all();
    }
}

pub(crate) enum ChannelSendOutcome {
    Sent,
    Cancelled,
}

pub(crate) enum ChannelRecvOutcome {
    Received(Value),
    Cancelled,
    TimedOut,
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
                #[cfg(test)]
                waiters: std::sync::atomic::AtomicUsize::new(0),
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
                #[cfg(test)]
                waiters: std::sync::atomic::AtomicUsize::new(0),
            }),
        }
    }

    pub(crate) fn send_cancelable(
        &self,
        val: Value,
        cancellation: &CancellationToken,
    ) -> Result<ChannelSendOutcome, String> {
        let wake = Arc::new(ChannelWake {
            inner: Arc::clone(&self.inner),
        });
        let _registration = cancellation.register_wake(wake);
        let mut queue = self
            .inner
            .queue
            .lock()
            .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;

        if let Some(cap) = self.inner.cap {
            while queue.len() >= cap {
                if cancellation.is_cancelled() {
                    return Ok(ChannelSendOutcome::Cancelled);
                }
                #[cfg(test)]
                self.inner
                    .waiters
                    .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                let waited = self.inner.not_full.wait(queue);
                #[cfg(test)]
                self.inner
                    .waiters
                    .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                queue =
                    waited.map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
            }
        }

        // This check is the send/cancel linearization point while holding the
        // channel mutex. Once it passes, enqueue wins and returns Sent.
        if cancellation.is_cancelled() {
            return Ok(ChannelSendOutcome::Cancelled);
        }
        queue.push_back(val);
        self.inner.not_empty.notify_one();
        Ok(ChannelSendOutcome::Sent)
    }

    pub(crate) fn recv_cancelable(
        &self,
        cancellation: &CancellationToken,
    ) -> Result<ChannelRecvOutcome, String> {
        let wake = Arc::new(ChannelWake {
            inner: Arc::clone(&self.inner),
        });
        let _registration = cancellation.register_wake(wake);
        let mut queue = self
            .inner
            .queue
            .lock()
            .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;

        loop {
            if cancellation.is_cancelled() {
                return Ok(ChannelRecvOutcome::Cancelled);
            }
            if let Some(value) = queue.pop_front() {
                self.inner.not_full.notify_one();
                return Ok(ChannelRecvOutcome::Received(value));
            }
            #[cfg(test)]
            self.inner
                .waiters
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            let waited = self.inner.not_empty.wait(queue);
            #[cfg(test)]
            self.inner
                .waiters
                .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
            queue = waited.map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
        }
    }

    pub(crate) fn recv_timeout_cancelable(
        &self,
        timeout_ms: u64,
        cancellation: &CancellationToken,
    ) -> Result<ChannelRecvOutcome, String> {
        let wake = Arc::new(ChannelWake {
            inner: Arc::clone(&self.inner),
        });
        let _registration = cancellation.register_wake(wake);
        let mut queue = self
            .inner
            .queue
            .lock()
            .map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
        let deadline = Instant::now()
            .checked_add(Duration::from_millis(timeout_ms))
            .ok_or_else(|| "timeout demasiado grande para recv_timeout_cancelable".to_string())?;

        loop {
            if cancellation.is_cancelled() {
                return Ok(ChannelRecvOutcome::Cancelled);
            }
            if let Some(value) = queue.pop_front() {
                self.inner.not_full.notify_one();
                return Ok(ChannelRecvOutcome::Received(value));
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(ChannelRecvOutcome::TimedOut);
            }
            #[cfg(test)]
            self.inner
                .waiters
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            let waited = self.inner.not_empty.wait_timeout(queue, deadline - now);
            #[cfg(test)]
            self.inner
                .waiters
                .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
            let (guard, wait_result) =
                waited.map_err(|_| "Error interno: mutex de Channel envenenado".to_string())?;
            queue = guard;
            if wait_result.timed_out() && queue.is_empty() && !cancellation.is_cancelled() {
                return Ok(ChannelRecvOutcome::TimedOut);
            }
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

/// Internal execution control; cancellation is not encoded as a runtime string error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExecutionError {
    Runtime(String),
    Cancelled,
}

impl From<String> for ExecutionError {
    fn from(value: String) -> Self {
        Self::Runtime(value)
    }
}

impl From<&str> for ExecutionError {
    fn from(value: &str) -> Self {
        Self::Runtime(value.to_string())
    }
}

/// Internal outcome of a spawned task, distinct from a recoverable language Result.
#[derive(Debug)]
pub(crate) enum TaskOutcome {
    Completed,
    Failed(String),
    Cancelled,
}

pub(crate) struct TaskHandle {
    pub(crate) handle: JoinHandle<TaskOutcome>,
    pub(crate) cancellation: CancellationToken,
}

impl TaskHandle {
    pub(crate) fn cancel(&self) {
        self.cancellation.cancel();
    }
}

pub(crate) fn cancel_all(handles: &[TaskHandle]) {
    for task in handles {
        task.cancel();
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JoinSummary {
    pub(crate) cancelled_tasks: usize,
}

/// Joins every task. Child cancellation is reported but does not fail its parent scope.
/// If several tasks fail, propagates the first failure in handle order (spawn order).
pub(crate) fn join_all(handles: Vec<TaskHandle>) -> Result<JoinSummary, ExecutionError> {
    let mut first_failure: Option<String> = None;
    let mut summary = JoinSummary::default();
    for task in handles {
        match task.handle.join() {
            Ok(TaskOutcome::Completed) => {}
            Ok(TaskOutcome::Cancelled) => summary.cancelled_tasks += 1,
            Ok(TaskOutcome::Failed(error)) => {
                if first_failure.is_none() {
                    first_failure = Some(error);
                }
            }
            Err(_) => {
                if first_failure.is_none() {
                    first_failure = Some("Pánico inesperado en hilo concurrente (spawn)".into());
                }
            }
        }
    }
    if let Some(error) = first_failure {
        Err(ExecutionError::Runtime(error))
    } else {
        Ok(summary)
    }
}

#[cfg(test)]
mod cancelable_channel_tests {
    use super::{CancellationToken, ChannelHandle, ChannelRecvOutcome, ChannelSendOutcome, Value};
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::{Duration, Instant};

    fn wait_for_blocked_waiters(channel: &ChannelHandle, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let blocked = channel
                .inner
                .waiters
                .load(std::sync::atomic::Ordering::Acquire);
            if blocked >= count {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "expected {count} blocked channel waiters, found {blocked}"
            );
            thread::yield_now();
        }
    }

    #[test]
    fn cancelled_send_does_not_enqueue_or_consume_existing_queue_capacity() {
        let channel = ChannelHandle::bounded(1);
        channel.send(Value::Int(1)).unwrap();
        let token = CancellationToken::new_root();
        token.cancel();

        let outcome = channel.send_cancelable(Value::Int(2), &token).unwrap();

        assert!(matches!(outcome, ChannelSendOutcome::Cancelled));
        assert!(matches!(channel.recv().unwrap(), Value::Int(1)));
    }

    #[test]
    fn cancelled_receive_leaves_queued_message_untouched() {
        let channel = ChannelHandle::new();
        channel.send(Value::Int(7)).unwrap();
        let token = CancellationToken::new_root();
        token.cancel();

        let outcome = channel.recv_cancelable(&token).unwrap();

        assert!(matches!(outcome, ChannelRecvOutcome::Cancelled));
        assert!(matches!(channel.recv().unwrap(), Value::Int(7)));
    }

    #[test]
    fn cancellation_wakes_a_blocked_receiver() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let child_token = token.child();
        let worker_token = child_token.clone();
        let started = Arc::new(Barrier::new(2));
        let thread_started = Arc::clone(&started);
        let worker_channel = channel.clone();
        let worker = thread::spawn(move || {
            thread_started.wait();
            worker_channel.recv_cancelable(&worker_token).unwrap()
        });

        started.wait();
        wait_for_blocked_waiters(&channel, 1);
        token.cancel();

        assert!(matches!(
            worker.join().unwrap(),
            ChannelRecvOutcome::Cancelled
        ));
    }

    #[test]
    fn cancellation_wakes_a_sender_blocked_by_backpressure() {
        let channel = ChannelHandle::bounded(1);
        channel.send(Value::Int(1)).unwrap();
        let token = CancellationToken::new_root();
        let child_token = token.child();
        let worker_token = child_token.clone();
        let started = Arc::new(Barrier::new(2));
        let thread_started = Arc::clone(&started);
        let worker_channel = channel.clone();
        let worker = thread::spawn(move || {
            thread_started.wait();
            worker_channel
                .send_cancelable(Value::Int(2), &worker_token)
                .unwrap()
        });

        started.wait();
        wait_for_blocked_waiters(&channel, 1);
        token.cancel();

        assert!(matches!(
            worker.join().unwrap(),
            ChannelSendOutcome::Cancelled
        ));
        assert!(matches!(channel.recv().unwrap(), Value::Int(1)));
    }

    #[test]
    fn cancellation_wakes_all_waiters_registered_on_one_context() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let mut workers = Vec::new();
        for _ in 0..2 {
            let worker_channel = channel.clone();
            let worker_token = token.clone();
            workers.push(thread::spawn(move || {
                worker_channel.recv_cancelable(&worker_token).unwrap()
            }));
        }

        wait_for_blocked_waiters(&channel, 2);
        token.cancel();

        for worker in workers {
            assert!(matches!(
                worker.join().unwrap(),
                ChannelRecvOutcome::Cancelled
            ));
        }
    }

    #[test]
    fn child_cancellation_does_not_wake_sibling_waiter_as_cancelled() {
        let channel = ChannelHandle::new();
        let root = CancellationToken::new_root();
        let child_a = root.child();
        let child_b = root.child();
        let channel_a = channel.clone();
        let token_a = child_a.clone();
        let worker_a = thread::spawn(move || channel_a.recv_cancelable(&token_a).unwrap());
        let channel_b = channel.clone();
        let token_b = child_b.clone();
        let worker_b = thread::spawn(move || channel_b.recv_cancelable(&token_b).unwrap());

        wait_for_blocked_waiters(&channel, 2);
        child_a.cancel();

        assert!(matches!(
            worker_a.join().unwrap(),
            ChannelRecvOutcome::Cancelled
        ));
        channel.send(Value::Int(17)).unwrap();
        assert!(matches!(
            worker_b.join().unwrap(),
            ChannelRecvOutcome::Received(Value::Int(17))
        ));
    }

    #[test]
    fn cancelable_receive_distinguishes_timeout_from_cancellation() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        assert!(matches!(
            channel.recv_timeout_cancelable(1, &token).unwrap(),
            ChannelRecvOutcome::TimedOut
        ));

        token.cancel();
        assert!(matches!(
            channel.recv_timeout_cancelable(100, &token).unwrap(),
            ChannelRecvOutcome::Cancelled
        ));
    }

    #[test]
    fn cancellation_wakes_a_blocked_timed_receiver() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let worker_channel = channel.clone();
        let worker_token = token.clone();
        let worker = thread::spawn(move || {
            worker_channel
                .recv_timeout_cancelable(30_000, &worker_token)
                .unwrap()
        });

        wait_for_blocked_waiters(&channel, 1);
        token.cancel();

        assert!(matches!(
            worker.join().unwrap(),
            ChannelRecvOutcome::Cancelled
        ));
    }

    #[test]
    fn message_arriving_before_timeout_is_received() {
        let channel = ChannelHandle::new();
        let token = CancellationToken::new_root();
        let sender = channel.clone();
        let worker = thread::spawn(move || {
            thread::sleep(Duration::from_millis(5));
            sender.send(Value::Int(9)).unwrap();
        });

        let outcome = channel.recv_timeout_cancelable(500, &token).unwrap();
        worker.join().unwrap();
        assert!(matches!(
            outcome,
            ChannelRecvOutcome::Received(Value::Int(9))
        ));
    }
}

#[cfg(test)]
mod task_outcome_tests {
    use super::{CancellationToken, ExecutionError, TaskHandle, TaskOutcome, join_all};
    use std::thread;

    fn task(outcome: TaskOutcome) -> TaskHandle {
        let cancellation = CancellationToken::new_root();
        let handle = thread::spawn(move || outcome);
        TaskHandle {
            handle,
            cancellation,
        }
    }

    #[test]
    fn join_reports_cancelled_as_distinct_internal_control_flow() {
        let result = join_all(vec![task(TaskOutcome::Cancelled)]).unwrap();
        assert_eq!(result.cancelled_tasks, 1);
    }

    #[test]
    fn real_task_failure_takes_precedence_over_cancellation() {
        let result = join_all(vec![
            task(TaskOutcome::Cancelled),
            task(TaskOutcome::Failed("worker failed".to_string())),
        ]);
        assert!(matches!(
            result,
            Err(ExecutionError::Runtime(message)) if message == "worker failed"
        ));
    }

    #[test]
    fn join_waits_for_every_task_even_after_failure() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let finished = Arc::new(AtomicBool::new(false));
        let finished_task = Arc::clone(&finished);
        let slow = TaskHandle {
            handle: thread::spawn(move || {
                thread::sleep(std::time::Duration::from_millis(10));
                finished_task.store(true, Ordering::Release);
                TaskOutcome::Completed
            }),
            cancellation: CancellationToken::new_root(),
        };

        let result = join_all(vec![
            task(TaskOutcome::Failed("first failure".to_string())),
            slow,
        ]);

        assert!(matches!(result, Err(ExecutionError::Runtime(_))));
        assert!(finished.load(Ordering::Acquire));
    }
}

/// Returns `true` if `val` owns (directly or inside a struct/enum) an `HttpReply` handle,
/// marking the spawned task as an HTTP request worker with task-scoped failure isolation.
pub(crate) fn contains_http_reply(val: &Value) -> bool {
    match val {
        Value::Handle(h)
            if matches!(h.as_ref(), crate::stdlib::caps::NativeHandle::HttpReply(_)) =>
        {
            true
        }
        Value::Enum(data) => data.args.iter().any(contains_http_reply),
        Value::Struct(data) => data.fields.values().any(contains_http_reply),
        Value::List(items) => items.iter().any(contains_http_reply),
        _ => false,
    }
}
