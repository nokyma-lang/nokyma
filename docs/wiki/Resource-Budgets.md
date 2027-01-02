# Aggregate Execution Resource Budgets / Presupuestos Agregados de Recursos

[Core #296](https://github.com/nokyma-lang/nokyma/issues/296) · Available on beta source checkouts (after `v0.10.0-beta.4`). Disponible en compilaciones desde fuente posteriores a `v0.10.0-beta.4`.

---

## Guarantees by Backend / Garantías por Motor

`VmLimits::check_alloc` alone validates a single allocation estimate. With `#296`, setting `max_memory_bytes` (CLI `--max-memory <bytes>`) also activates a shared, thread-safe live reservation pool (`ResourceBudget`) across the entire execution.

| Engine / Layer | Collection scope | Task scope | Execution scope | Process / Linear memory scope |
| :--- | :--- | :--- | :--- | :--- |
| **Bytecode VM & IR VM** | `max_collection_items` and single-alloc check (`check_alloc`) | `max_steps` per task + `CHILD_TASK_BYTES` (`4096 B`) live reservation per spawned child task | Shared live `ResourceBudget` (`max_memory_bytes`) across lists, maps, JSON buffers, and child tasks | **Not OS RSS.** Enforces deterministic structural estimates only; pair with OS cgroups / `RLIMIT_AS` for physical RAM ceilings. |
| **WebAssembly (`wasm-policy`)** | Compile-time & runtime checks inside linear memory | Single-threaded deterministic fuel (`max_steps`) | Fuel + linear memory ceiling | Hard 64 KiB WASM linear memory page limit (`max_memory_bytes` rounded up to pages). |
| **Native C AOT** | Single-process C runtime | OS threads / structured concurrency | No VM `ResourceBudget` interpreter overhead | Enforced by OS process isolation (`cgroups`, `RLIMIT_AS`, container limits). |

---

## Instrumented Live Resources & Accounting Rules

When `VmLimits::max_memory_bytes` is `Some(limit)`:

1. **Lists (`resource=list`):** `64 + len * 16` bytes (`LIST_BASE_BYTES + len * LIST_ITEM_BYTES`).
2. **Maps (`resource=map`):** `64 + len * 48 + sum(key.len())` bytes (`MAP_BASE_BYTES + len * MAP_ENTRY_BYTES + key_bytes`).
3. **JSON documents (`resource=json_buffer`):** `64 + raw_len + node_count * 24` bytes (`JSON_BASE_BYTES + raw_len + nodes * JSON_NODE_BYTES`) for `json_parse`, `jdoc_get`, and `jdoc_at`.
4. **Child tasks (`resource=child_task`):** `4096` bytes (`CHILD_TASK_BYTES`) reserved before `thread::spawn` and held until the child VM exits and drops its state.

### Key Invariants

- **Shared resources counted once:** `TrackedList`, `TrackedMap`, and `TrackedJsonDoc` are stored behind `Arc`. Aliasing variables, passing handles to functions, or sharing across sibling tasks does **not** double-charge. Copy-on-write mutation (`map_set`, `map_remove`, `List.push`, `xs[i] = v`) charges a new reservation only when cloning a shared handle (`Arc::strong_count > 1`) and resizes in place when uniquely owned.
- **Release on all exit paths:** Reservations are RAII guards (`Drop`) released automatically on scope exit, variable overwrite, `map_remove`, runtime errors, structured cancellation, and child task exit.
- **Redacted diagnostics (`NK2202`):** Errors report only `resource`, `scope`, `consumption`, `requested`, and `limit` — never map keys, string contents, JSON payloads, or variable values:
  ```text
  CUOTA DE MEMORIA VM EXCEDIDA: resource=list scope=execution consumption=3968B requested=192B limit=4096B
  ```
- **Zero tracker allocation when disabled:** When `max_memory_bytes` is `None`, no `ResourceBudget` is allocated (`budget_snapshot() == None`).

### Explicitly Outside the VM Budget Model

- **Physical OS RSS / allocator fragmentation / stack frames:** Estimated structural bytes are deterministic and portable, not a substitute for OS process memory limits (`cgroups`, `RLIMIT_AS`, container limits).
- **Uninstrumented values:** Standalone `String` temporaries (still checked per allocation via `check_alloc`), `Struct` / `Enum` / `Closure` heap boxes, `Matrix` buffers (checked per allocation), and internal buffers inside external network/database drivers are outside the live aggregate reservation pool.

---

## Executable Example / Ejemplo Ejecutable

Run with `--max-memory` to enforce the aggregate execution ceiling across coexisting small allocations while reusing freed budget across loop iterations:

```nokyma
fn main() -> Int {
    let mut i = 0
    let mut total = 0
    while i < 10 {
        let xs = [1, 2, 3, 4]
        let m = map_set(map_new(), "k", i)
        total = total + xs.length + map_get(m, "k", 0)
        i = i + 1
    }
    return total
}
```

```bash
nokymac run --max-memory 4096 example.nk
```

---

## Measured Overhead (Enabled vs. Disabled)

Measured on Linux `x86_64` (`release` profile, 9 alternating pairs after 1 warmup, `max_memory_bytes = 256 MiB`, asserting `live_bytes == 0` after every run):

| Workload | Budget disabled (median) | Budget enabled (median) | Overhead |
| :--- | ---: | ---: | ---: |
| `compute_collatz` | 1459.34 ms | 1467.66 ms | `+0.57%` |
| `map_100k` | 162.34 ms | 163.30 ms | `+0.59%` |
| `json_parse` | 49.58 ms | 50.03 ms | `+0.91%` |

Reproduce locally:

```bash
cargo test --release --locked --test p1_296_aggregate_resource_budgets measure_budget_enabled_vs_disabled_overhead -- --ignored --nocapture
```
