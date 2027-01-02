//! Aggregate live execution resource budgets for Nokyma VMs (#296).
//!
//! Tracks live structural byte reservations across lists, maps, JSON buffers,
//! and child tasks under a shared execution-scoped ceiling (`VmLimits::max_memory_bytes`).
//!
//! Guarantees and boundaries:
//! - **Shared resources counted once:** `TrackedList`, `TrackedMap`, and `TrackedJsonDoc`
//!   live behind `Arc`; cloning handles shares the reservation without double charging.
//! - **Deterministic release on all exit paths:** reservations are RAII guards (`Drop`)
//!   released on normal scope exit, overwrite, runtime error, cancellation, or task exit.
//! - **Redacted diagnostics:** budget errors report only `resource`, `scope`,
//!   `consumption`, `requested`, and `limit` — never user values, keys, or payloads.
//! - **Estimated structural budget != OS RSS:** this module enforces deterministic
//!   structural estimates inside the VM. Physical process memory limits (RSS / cgroups /
//!   `RLIMIT_AS`) remain the responsibility of OS process isolation, and WebAssembly
//!   enforces hard 64 KiB linear memory page ceilings.

use super::{NkFastMap, Value};
use nokyma_json::{Document as JsonDocValue, DocumentView};
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Base structural overhead estimate for a `List` allocation (`Arc` + `Vec` header).
pub const LIST_BASE_BYTES: usize = 64;
/// Per-element structural estimate for a `List` item (`CompactValue` = 16 bytes).
pub const LIST_ITEM_BYTES: usize = 16;
/// Base structural overhead estimate for a `Map` allocation (`Arc` + `HashMap` header).
pub const MAP_BASE_BYTES: usize = 64;
/// Per-entry structural estimate for a `Map` entry (key header + `Value` + bucket metadata).
pub const MAP_ENTRY_BYTES: usize = 48;
/// Base structural overhead estimate for a parsed `JsonDoc` buffer.
pub const JSON_BASE_BYTES: usize = 64;
/// Per-node structural estimate for a `JsonDoc` AST node.
pub const JSON_NODE_BYTES: usize = 24;
/// Per-task structural estimate for a live spawned child task (VM frame + env + token).
pub const CHILD_TASK_BYTES: usize = 4096;

/// Resource category tracked under an aggregate execution budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetResource {
    List,
    Map,
    JsonBuffer,
    ChildTask,
}

impl BudgetResource {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Map => "map",
            Self::JsonBuffer => "json_buffer",
            Self::ChildTask => "child_task",
        }
    }
}

/// Point-in-time snapshot of live and peak aggregate reservations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetSnapshot {
    pub limit_bytes: usize,
    pub live_bytes: usize,
    pub peak_bytes: usize,
    pub live_list_bytes: usize,
    pub live_map_bytes: usize,
    pub live_json_bytes: usize,
    pub live_task_bytes: usize,
}

/// Shared, thread-safe aggregate execution resource budget.
///
/// Cloned (via `Arc`) into spawned child tasks so parent and sibling tasks
/// draw from and release back to the same execution ceiling.
#[derive(Debug)]
pub struct ResourceBudget {
    limit_bytes: usize,
    live_bytes: AtomicUsize,
    peak_bytes: AtomicUsize,
    live_list_bytes: AtomicUsize,
    live_map_bytes: AtomicUsize,
    live_json_bytes: AtomicUsize,
    live_task_bytes: AtomicUsize,
}

impl ResourceBudget {
    pub fn new(limit_bytes: usize) -> Arc<Self> {
        Arc::new(Self {
            limit_bytes,
            live_bytes: AtomicUsize::new(0),
            peak_bytes: AtomicUsize::new(0),
            live_list_bytes: AtomicUsize::new(0),
            live_map_bytes: AtomicUsize::new(0),
            live_json_bytes: AtomicUsize::new(0),
            live_task_bytes: AtomicUsize::new(0),
        })
    }

    #[inline]
    pub fn limit_bytes(&self) -> usize {
        self.limit_bytes
    }

    #[inline]
    fn counter(&self, resource: BudgetResource) -> &AtomicUsize {
        match resource {
            BudgetResource::List => &self.live_list_bytes,
            BudgetResource::Map => &self.live_map_bytes,
            BudgetResource::JsonBuffer => &self.live_json_bytes,
            BudgetResource::ChildTask => &self.live_task_bytes,
        }
    }

    fn format_exceeded(
        &self,
        resource: BudgetResource,
        current_bytes: usize,
        requested_bytes: usize,
    ) -> String {
        format!(
            "CUOTA DE MEMORIA VM EXCEDIDA: resource={} scope=execution consumption={}B requested={}B limit={}B",
            resource.as_str(),
            current_bytes,
            requested_bytes,
            self.limit_bytes
        )
    }

    fn try_add(&self, resource: BudgetResource, delta: usize) -> Result<(), String> {
        if delta == 0 {
            return Ok(());
        }
        let mut cur = self.live_bytes.load(Ordering::Acquire);
        loop {
            let Some(next) = cur.checked_add(delta) else {
                return Err(self.format_exceeded(resource, cur, delta));
            };
            if next > self.limit_bytes {
                return Err(self.format_exceeded(resource, cur, delta));
            }
            match self.live_bytes.compare_exchange_weak(
                cur,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    self.peak_bytes.fetch_max(next, Ordering::Relaxed);
                    self.counter(resource).fetch_add(delta, Ordering::Relaxed);
                    return Ok(());
                }
                Err(actual) => cur = actual,
            }
        }
    }

    fn release(&self, resource: BudgetResource, bytes: usize) {
        if bytes == 0 {
            return;
        }
        self.live_bytes.fetch_sub(bytes, Ordering::AcqRel);
        self.counter(resource).fetch_sub(bytes, Ordering::Relaxed);
    }

    /// Atomically reserves `bytes` for `resource` under the aggregate execution budget.
    pub fn try_reserve(
        self: &Arc<Self>,
        resource: BudgetResource,
        bytes: usize,
    ) -> Result<BudgetReservation, String> {
        self.try_add(resource, bytes)?;
        Ok(BudgetReservation {
            budget: Arc::clone(self),
            resource,
            reserved_bytes: bytes,
        })
    }

    /// Returns a consistent point-in-time snapshot of live and peak reservations.
    pub fn snapshot(&self) -> BudgetSnapshot {
        BudgetSnapshot {
            limit_bytes: self.limit_bytes,
            live_bytes: self.live_bytes.load(Ordering::Acquire),
            peak_bytes: self.peak_bytes.load(Ordering::Relaxed),
            live_list_bytes: self.live_list_bytes.load(Ordering::Relaxed),
            live_map_bytes: self.live_map_bytes.load(Ordering::Relaxed),
            live_json_bytes: self.live_json_bytes.load(Ordering::Relaxed),
            live_task_bytes: self.live_task_bytes.load(Ordering::Relaxed),
        }
    }
}

/// RAII lease holding a live byte reservation against a [`ResourceBudget`].
/// Automatically releases its reservation when dropped on any exit path.
#[derive(Debug)]
pub struct BudgetReservation {
    budget: Arc<ResourceBudget>,
    resource: BudgetResource,
    reserved_bytes: usize,
}

impl BudgetReservation {
    #[inline]
    pub fn reserved_bytes(&self) -> usize {
        self.reserved_bytes
    }

    /// Adjusts the live reservation to `new_bytes`.
    /// On growth failure, leaves the existing reservation untouched.
    pub fn resize(&mut self, new_bytes: usize) -> Result<(), String> {
        match new_bytes.cmp(&self.reserved_bytes) {
            std::cmp::Ordering::Equal => Ok(()),
            std::cmp::Ordering::Greater => {
                let delta = new_bytes - self.reserved_bytes;
                self.budget.try_add(self.resource, delta)?;
                self.reserved_bytes = new_bytes;
                Ok(())
            }
            std::cmp::Ordering::Less => {
                let delta = self.reserved_bytes - new_bytes;
                self.budget.release(self.resource, delta);
                self.reserved_bytes = new_bytes;
                Ok(())
            }
        }
    }
}

impl Drop for BudgetReservation {
    fn drop(&mut self) {
        if self.reserved_bytes > 0 {
            self.budget.release(self.resource, self.reserved_bytes);
            self.reserved_bytes = 0;
        }
    }
}

#[inline]
pub const fn estimate_list_bytes(len: usize) -> usize {
    LIST_BASE_BYTES.saturating_add(len.saturating_mul(LIST_ITEM_BYTES))
}

#[inline]
pub const fn estimate_map_bytes(len: usize, key_bytes: usize) -> usize {
    MAP_BASE_BYTES
        .saturating_add(len.saturating_mul(MAP_ENTRY_BYTES))
        .saturating_add(key_bytes)
}

pub fn count_json_nodes(v: &JsonDocValue) -> usize {
    match v {
        JsonDocValue::Arr(items) => 1 + items.iter().map(count_json_nodes).sum::<usize>(),
        JsonDocValue::Obj(map) => 1 + map.values().map(count_json_nodes).sum::<usize>(),
        _ => 1,
    }
}

pub fn estimate_json_doc_bytes(doc: &JsonDocValue, raw_len: usize, node_count: usize) -> usize {
    let string_bytes = if raw_len > 0 {
        raw_len
    } else {
        estimate_json_string_bytes(doc)
    };
    json_size(string_bytes, node_count)
}

fn json_size(string_bytes: usize, node_count: usize) -> usize {
    JSON_BASE_BYTES
        .saturating_add(string_bytes)
        .saturating_add(node_count.saturating_mul(JSON_NODE_BYTES))
}

fn estimate_json_string_bytes(v: &JsonDocValue) -> usize {
    match v {
        JsonDocValue::Str(s) => s.len(),
        JsonDocValue::Arr(items) => items.iter().map(estimate_json_string_bytes).sum(),
        JsonDocValue::Obj(map) => map
            .iter()
            .map(|(k, val)| k.len().saturating_add(estimate_json_string_bytes(val)))
            .sum(),
        _ => 0,
    }
}

/// Budget-tracked list payload stored behind `Arc` inside `Value::List`.
#[derive(Debug)]
pub struct TrackedList {
    items: Vec<Value>,
    reservation: Option<BudgetReservation>,
}

impl TrackedList {
    #[inline]
    pub fn new(items: Vec<Value>) -> Self {
        Self {
            items,
            reservation: None,
        }
    }

    pub fn with_budget(
        items: Vec<Value>,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<Self, String> {
        let reservation = match budget {
            Some(b) => Some(b.try_reserve(BudgetResource::List, estimate_list_bytes(items.len()))?),
            None => None,
        };
        Ok(Self { items, reservation })
    }

    /// Copy-on-write push preserving single-owner in-place reuse and enforcing budgets.
    pub fn cow_push(
        arc: &mut Arc<Self>,
        val: Value,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<(), String> {
        let next_len = arc.items.len().saturating_add(1);
        let next_bytes = estimate_list_bytes(next_len);
        if let Some(unique) = Arc::get_mut(arc) {
            if let Some(res) = &mut unique.reservation {
                res.resize(next_bytes)?;
            } else if let Some(b) = budget {
                unique.reservation = Some(b.try_reserve(BudgetResource::List, next_bytes)?);
            }
            unique.items.push(val);
            Ok(())
        } else {
            let reservation = match budget {
                Some(b) => Some(b.try_reserve(BudgetResource::List, next_bytes)?),
                None => None,
            };
            let mut next = arc.items.clone();
            next.push(val);
            *arc = Arc::new(Self {
                items: next,
                reservation,
            });
            Ok(())
        }
    }

    /// Copy-on-write index assignment enforcing budgets when cloning a shared list.
    pub fn cow_set_index(
        arc: &mut Arc<Self>,
        idx: usize,
        val: Value,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<(), String> {
        if let Some(unique) = Arc::get_mut(arc) {
            unique.items[idx] = val;
            Ok(())
        } else {
            let next_bytes = estimate_list_bytes(arc.items.len());
            let reservation = match budget {
                Some(b) => Some(b.try_reserve(BudgetResource::List, next_bytes)?),
                None => None,
            };
            let mut next = arc.items.clone();
            next[idx] = val;
            *arc = Arc::new(Self {
                items: next,
                reservation,
            });
            Ok(())
        }
    }
}

impl Deref for TrackedList {
    type Target = Vec<Value>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.items
    }
}

/// Budget-tracked map payload stored behind `Arc` inside `Value::Map`.
#[derive(Debug)]
pub struct TrackedMap {
    entries: NkFastMap,
    key_bytes: usize,
    reservation: Option<BudgetReservation>,
}

impl TrackedMap {
    #[inline]
    pub fn new(entries: NkFastMap) -> Self {
        let key_bytes = entries.keys().map(String::len).sum();
        Self {
            entries,
            key_bytes,
            reservation: None,
        }
    }

    pub fn with_budget(
        entries: NkFastMap,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<Self, String> {
        let key_bytes: usize = entries.keys().map(String::len).sum();
        let reservation = match budget {
            Some(b) => Some(b.try_reserve(
                BudgetResource::Map,
                estimate_map_bytes(entries.len(), key_bytes),
            )?),
            None => None,
        };
        Ok(Self {
            entries,
            key_bytes,
            reservation,
        })
    }

    /// Copy-on-write insert preserving Perceus in-place reuse and enforcing budgets.
    /// Returns `true` when mutated in place.
    pub fn cow_insert(
        arc: &mut Arc<Self>,
        key: String,
        val: Value,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<bool, String> {
        let exists = arc.entries.contains_key(key.as_str());
        let next_len = if exists {
            arc.entries.len()
        } else {
            arc.entries.len().saturating_add(1)
        };
        let next_key_bytes = if exists {
            arc.key_bytes
        } else {
            arc.key_bytes.saturating_add(key.len())
        };
        let next_bytes = estimate_map_bytes(next_len, next_key_bytes);

        if let Some(unique) = Arc::get_mut(arc) {
            if let Some(res) = &mut unique.reservation {
                res.resize(next_bytes)?;
            } else if let Some(b) = budget {
                unique.reservation = Some(b.try_reserve(BudgetResource::Map, next_bytes)?);
            }
            unique.entries.insert(key, val);
            unique.key_bytes = next_key_bytes;
            Ok(true)
        } else {
            let reservation = match budget {
                Some(b) => Some(b.try_reserve(BudgetResource::Map, next_bytes)?),
                None => None,
            };
            let mut next = arc.entries.clone();
            next.insert(key, val);
            *arc = Arc::new(Self {
                entries: next,
                key_bytes: next_key_bytes,
                reservation,
            });
            Ok(false)
        }
    }

    /// Copy-on-write remove preserving Perceus in-place reuse and returning freed budget.
    /// Returns `true` when mutated in place.
    pub fn cow_remove(
        arc: &mut Arc<Self>,
        key: &str,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<bool, String> {
        let existed = arc.entries.contains_key(key);
        let next_len = if existed {
            arc.entries.len().saturating_sub(1)
        } else {
            arc.entries.len()
        };
        let next_key_bytes = if existed {
            arc.key_bytes.saturating_sub(key.len())
        } else {
            arc.key_bytes
        };
        let next_bytes = estimate_map_bytes(next_len, next_key_bytes);

        if let Some(unique) = Arc::get_mut(arc) {
            unique.entries.remove(key);
            unique.key_bytes = next_key_bytes;
            if let Some(res) = &mut unique.reservation {
                let _ = res.resize(next_bytes);
            }
            Ok(true)
        } else {
            let reservation = match budget {
                Some(b) => Some(b.try_reserve(BudgetResource::Map, next_bytes)?),
                None => None,
            };
            let mut next = arc.entries.clone();
            next.remove(key);
            *arc = Arc::new(Self {
                entries: next,
                key_bytes: next_key_bytes,
                reservation,
            });
            Ok(false)
        }
    }
}

impl Deref for TrackedMap {
    type Target = NkFastMap;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

/// Budget-tracked JSON document payload stored behind `Arc` inside `NativeHandle::JsonDoc`.
#[derive(Debug)]
pub struct TrackedJsonDoc {
    pub(crate) view: DocumentView,
    legacy: std::sync::OnceLock<JsonDocValue>,
    _reservation: Option<BudgetReservation>,
}

impl TrackedJsonDoc {
    #[inline]
    pub fn new(doc: JsonDocValue) -> Self {
        Self {
            view: DocumentView::Tree(doc),
            legacy: Default::default(),
            _reservation: None,
        }
    }

    pub(crate) fn with_parsed_view(
        view: DocumentView,
        raw_len: usize,
        nodes: usize,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<Self, String> {
        let reservation = budget
            .map(|b| b.try_reserve(BudgetResource::JsonBuffer, json_size(raw_len, nodes)))
            .transpose()?;
        Ok(Self {
            view,
            legacy: Default::default(),
            _reservation: reservation,
        })
    }

    pub fn with_budget(
        doc: JsonDocValue,
        raw_len: usize,
        node_count: usize,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<Self, String> {
        let reservation = match budget {
            Some(b) => {
                let bytes = estimate_json_doc_bytes(&doc, raw_len, node_count);
                Some(b.try_reserve(BudgetResource::JsonBuffer, bytes)?)
            }
            None => None,
        };
        Ok(Self {
            view: DocumentView::Tree(doc),
            legacy: Default::default(),
            _reservation: reservation,
        })
    }

    pub fn with_budget_doc(
        doc: JsonDocValue,
        budget: Option<&Arc<ResourceBudget>>,
    ) -> Result<Self, String> {
        let reservation = match budget {
            Some(b) => {
                let nodes = count_json_nodes(&doc);
                let bytes = estimate_json_doc_bytes(&doc, 0, nodes);
                Some(b.try_reserve(BudgetResource::JsonBuffer, bytes)?)
            }
            None => None,
        };
        Ok(Self {
            view: DocumentView::Tree(doc),
            legacy: Default::default(),
            _reservation: reservation,
        })
    }
}

impl Deref for TrackedJsonDoc {
    type Target = JsonDocValue;

    #[inline]
    fn deref(&self) -> &Self::Target {
        // Preserve the Rust tree API. VM accessors use the view directly.
        match &self.view {
            DocumentView::Tree(doc) => doc,
            DocumentView::Indexed(index) => self.legacy.get_or_init(|| index.to_document()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reservation_tracks_live_peak_and_releases_on_drop() {
        let budget = ResourceBudget::new(1024);
        let r1 = budget.try_reserve(BudgetResource::List, 300).unwrap();
        let mut r2 = budget.try_reserve(BudgetResource::Map, 400).unwrap();
        assert_eq!(budget.snapshot().live_bytes, 700);
        assert_eq!(budget.snapshot().peak_bytes, 700);

        r2.resize(600).unwrap();
        assert_eq!(budget.snapshot().live_bytes, 900);
        assert_eq!(budget.snapshot().peak_bytes, 900);

        let err = budget
            .try_reserve(BudgetResource::JsonBuffer, 200)
            .unwrap_err();
        assert!(err.contains("CUOTA DE MEMORIA VM EXCEDIDA:"));
        assert!(err.contains("resource=json_buffer"));
        assert!(err.contains("scope=execution"));
        assert!(err.contains("consumption=900B"));
        assert!(err.contains("requested=200B"));
        assert!(err.contains("limit=1024B"));

        r2.resize(100).unwrap();
        assert_eq!(budget.snapshot().live_bytes, 400);
        assert_eq!(budget.snapshot().peak_bytes, 900);

        drop(r1);
        drop(r2);
        let snap = budget.snapshot();
        assert_eq!(snap.live_bytes, 0);
        assert_eq!(snap.live_list_bytes, 0);
        assert_eq!(snap.live_map_bytes, 0);
        assert_eq!(snap.live_json_bytes, 0);
        assert_eq!(snap.live_task_bytes, 0);
        assert_eq!(snap.peak_bytes, 900);
    }

    #[test]
    fn shared_arc_handles_count_once_and_release_once() {
        let budget = ResourceBudget::new(2048);
        let list = Arc::new(
            TrackedList::with_budget(vec![Value::Int(1), Value::Int(2)], Some(&budget)).unwrap(),
        );
        let expected = estimate_list_bytes(2);
        assert_eq!(budget.snapshot().live_list_bytes, expected);

        let clone1 = Arc::clone(&list);
        let clone2 = Arc::clone(&list);
        assert_eq!(budget.snapshot().live_list_bytes, expected);

        drop(clone1);
        assert_eq!(budget.snapshot().live_list_bytes, expected);
        drop(clone2);
        assert_eq!(budget.snapshot().live_list_bytes, expected);
        drop(list);
        assert_eq!(budget.snapshot().live_list_bytes, 0);
        assert_eq!(budget.snapshot().live_bytes, 0);
    }
}
