# Target Language Quick Reference: Rust (Edition 2021) — Arm B (Token-Budget-Matched)

## 1. Core Types & Bindings
- Rust 2021 edition, standard library only (`std`), compiled cleanly with `cargo test` (no external crates required).
- Bindings: `let x: i64 = 10;` (immutable), `let mut y: i64 = 0;` (mutable).
- Primitives: `i64`, `usize`, `f64`, `bool`, `String`, `&str`, `Vec<T>`, `BTreeMap<String, V>` / `HashMap<String, V>`, `Option<T>`, `Result<T, E>`.
- Derive `#[derive(Debug, Clone, PartialEq, Eq)]` on public structs and enums so external integration tests can assert equality.

## 2. Collections & String Helpers
- Vectors: `let mut xs: Vec<i64> = Vec::new();`, `xs.push(v);`, `xs.len()`, `xs.sort()`, and iterator chains (`iter().map(...).filter(...).collect()`).
- Maps: `BTreeMap<String, V>` for deterministic key ordering (`insert`, `get`, `contains_key`, `remove`, `entry(k).or_insert(v)`).
- Strings: `s.trim()`, `s.split(sep)`, `s.contains(sub)`, `s.starts_with(p)`, `s.ends_with(sfx)`, `s.replace(a, b)`, `s.to_ascii_lowercase()`, `s.find(sub)`, `s.parse::<i64>()`, `n.to_string()`.

## 3. Error Handling & Typed Contracts
- Return explicit `Result<T, String>` or custom `pub enum` error types instead of panicking on invalid input; propagate with `?`.
- Use checked/integer arithmetic (`i64`) for all monetary amounts in minor units (cents) — never `f32`/`f64`.
- Handle integer division and half-up rounding explicitly without floating-point conversion.

## 4. Multi-File Imports & Namespaces
- Library crate root is `src/lib.rs`. Expose sibling modules via `pub mod money;` and re-export required public items (`pub use ...` or `pub fn ...`).
- Every required struct, enum, field, and function tested by the external oracle in `tests/oracle.rs` must be marked `pub`.
- Keep all imports confined to `std::*` and crate-internal modules (`crate::...`).

## 5. Concurrency Primitives
- Use `std::sync::mpsc::sync_channel::<T>(cap)` for bounded channels and `std::thread::spawn` (or `std::thread::scope`) with `Arc<Mutex<Receiver<T>>>` for multi-worker pools.
- Signal clean shutdown by dropping senders (`drop(tx)`) or sending an explicit stop enum variant, and `.join().unwrap()` every spawned thread.
- Collect results deterministically without deadlocks or poisoned locks.

## 6. Strict Verifier & Common Pitfalls
- Verified with `cargo test` against a hidden external integration test at `tests/oracle.rs`.
- Top pitfalls: forgetting `pub` on structs, fields, or functions; missing `#[derive(Debug, PartialEq, Eq)]`; holding a `SyncSender` clone alive causing `recv()` deadlock; integer overflow or unsigned underflow on `usize`.
