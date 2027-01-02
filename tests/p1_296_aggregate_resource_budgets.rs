//! Regression suite for #296: aggregate live execution resource budgets.
//!
//! Verifies simultaneous small allocations, release on scope exit and overwrite,
//! map shrink/remove, shared handles counted once, sibling tasks under a common
//! budget, cancellation cleanup, zero leaks/double charging, and redacted errors.

mod common;

use common::compile_to_ir;
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{BudgetSnapshot, Value, VirtualMachine, VmLimits};

fn compile_both(
    src: &str,
) -> (
    nokymac::ir::IrModule,
    nokymac::runtime::bytecode::CompiledModule,
) {
    let ir = compile_to_ir(src).expect("compile_to_ir");
    let bc = BytecodeCompiler::compile_module(&ir).expect("bytecode compile");
    (ir, bc)
}

fn run_bytecode(src: &str, limits: VmLimits) -> (Result<Value, String>, Option<BudgetSnapshot>) {
    let (_, bc) = compile_both(src);
    let mut vm = BytecodeVm::new(bc).with_limits(limits);
    let res = vm.execute_function("main", vec![]);
    let snap = vm.budget_snapshot();
    (res, snap)
}

fn run_ir(src: &str, limits: VmLimits) -> (Result<Value, String>, Option<BudgetSnapshot>) {
    let (ir, _) = compile_both(src);
    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .expect("main")
        .clone();
    let mut vm = VirtualMachine::new(&ir).with_limits(limits);
    let res = vm.execute_function(&main_fn, vec![]);
    let snap = vm.budget_snapshot();
    (res, snap)
}

fn assert_zero_live(snap: Option<BudgetSnapshot>, label: &str) {
    let s = snap.expect("budget snapshot should be present when max_memory_bytes is set");
    assert_eq!(s.live_bytes, 0, "{label}: leaked live_bytes={s:?}");
    assert_eq!(
        s.live_list_bytes, 0,
        "{label}: leaked live_list_bytes={s:?}"
    );
    assert_eq!(s.live_map_bytes, 0, "{label}: leaked live_map_bytes={s:?}");
    assert_eq!(
        s.live_json_bytes, 0,
        "{label}: leaked live_json_bytes={s:?}"
    );
    assert_eq!(
        s.live_task_bytes, 0,
        "{label}: leaked live_task_bytes={s:?}"
    );
}

#[test]
fn many_small_coexisting_lists_exceed_aggregate_budget_and_release_cleanly() {
    // Each inner list has only 8 items (192B), well below 4096B single-alloc limit,
    // but holding 30 of them simultaneously exceeds the 4096B execution ceiling.
    let src = r#"
fn main() -> Int {
    let mut outer: List[List[Int]] = []
    let mut i = 0
    while i < 30 {
        let small = [1, 2, 3, 4, 5, 6, 7, 8]
        outer.push(small)
        i = i + 1
    }
    return outer.length
}
"#;
    let limits = VmLimits {
        max_steps: Some(200_000),
        max_collection_items: Some(1_000),
        max_memory_bytes: Some(4096),
    };

    let (bc_res, bc_snap) = run_bytecode(src, limits);
    let err = bc_res.expect_err("bytecode VM must reject aggregate small lists");
    assert!(err.contains("CUOTA DE MEMORIA VM EXCEDIDA:"), "err={err}");
    assert!(err.contains("resource=list"), "err={err}");
    assert!(err.contains("scope=execution"), "err={err}");
    assert!(err.contains("limit=4096B"), "err={err}");
    assert_zero_live(bc_snap, "bytecode many_small_lists");

    let (ir_res, ir_snap) = run_ir(src, limits);
    let ir_err = ir_res.expect_err("IR VM must reject aggregate small lists");
    assert!(ir_err.contains("resource=list"), "err={ir_err}");
    assert_zero_live(ir_snap, "ir many_small_lists");
}

#[test]
fn creation_and_release_loop_reuses_budget_without_leaks() {
    // Cumulative allocations exceed 40 KiB, but only one list + one map + one JsonDoc
    // are live per iteration (< 4 KiB peak). Must succeed and end at 0 live bytes.
    let src = r#"
fn main() -> Int {
    let mut i = 0
    let mut total = 0
    while i < 80 {
        let xs = [1, 2, 3, 4, 5, 6, 7, 8]
        let m = map_set(map_new(), "k", i)
        let v = match json_parse("{\"a\":1,\"b\":2,\"c\":3}") {
            JsonParseResult::JsonOk(doc) => jdoc_int(doc, "a"),
            JsonParseResult::JsonInvalid(_) => 0,
        }
        total = total + xs.length + map_get(m, "k", 0) + v
        i = i + 1
    }
    return total
}
"#;
    let limits = VmLimits {
        max_steps: Some(500_000),
        max_collection_items: Some(1_000),
        max_memory_bytes: Some(4096),
    };

    let (bc_res, bc_snap) = run_bytecode(src, limits);
    assert!(bc_res.is_ok(), "bytecode loop should succeed: {bc_res:?}");
    let snap = bc_snap.unwrap();
    assert!(
        snap.peak_bytes > 0 && snap.peak_bytes <= 4096,
        "snap={snap:?}"
    );
    assert_zero_live(Some(snap), "bytecode create_and_release");

    let (ir_res, ir_snap) = run_ir(src, limits);
    assert!(ir_res.is_ok(), "IR loop should succeed: {ir_res:?}");
    assert_zero_live(ir_snap, "ir create_and_release");
}

#[test]
fn map_remove_returns_budget_for_subsequent_inserts() {
    // Inserting 20 keys without removing exceeds 1024B; inserting and removing
    // each key keeps live map bytes bounded and succeeds.
    let src = r#"
fn main() -> Int {
    let mut m = map_new()
    let mut i = 0
    while i < 30 {
        let k = "key_" + to_string(i)
        m = map_set(m, k, i)
        m = map_remove(m, k)
        i = i + 1
    }
    return map_len(m)
}
"#;
    let limits = VmLimits {
        max_steps: Some(200_000),
        max_collection_items: None,
        max_memory_bytes: Some(1024),
    };
    let (res, snap) = run_bytecode(src, limits);
    assert!(matches!(res, Ok(Value::Int(0))), "res={res:?}");
    assert_zero_live(snap, "map_remove_returns_budget");
}

#[test]
fn shared_json_doc_and_map_are_counted_once_no_double_charging() {
    // A JSON document (~215B live reservation) shared across 8 aliases and
    // read repeatedly fits inside a 1500B ceiling (would exceed if charged 8x).
    let src = r#"
fn read_twice(doc: JsonDoc) -> Int {
    let alias = doc
    return jdoc_int(doc, "n") + jdoc_int(alias, "n")
}

fn main() -> Int {
    let payload = "{\"n\":21,\"a\":1,\"b\":2,\"c\":3,\"d\":4,\"e\":5}"
    let res = match json_parse(payload) {
        JsonParseResult::JsonOk(doc) => {
            let d1 = doc
            let d2 = d1
            let d3 = d2
            let d4 = d3
            let d5 = d4
            let d6 = d5
            let d7 = d6
            read_twice(d7)
        },
        JsonParseResult::JsonInvalid(_) => 0,
    }
    return res
}
"#;
    let limits = VmLimits {
        max_steps: Some(200_000),
        max_collection_items: None,
        max_memory_bytes: Some(1500),
    };

    let (bc_res, bc_snap) = run_bytecode(src, limits);
    assert!(matches!(bc_res, Ok(Value::Int(42))), "bc_res={bc_res:?}");
    let snap = bc_snap.unwrap();
    // Single JsonDoc reservation: 64 + 40 + 7*24 = 272B (far below 8 * 272B = 2176B).
    assert!(
        snap.peak_bytes > 200 && snap.peak_bytes < 600,
        "snap={snap:?}"
    );
    assert_zero_live(Some(snap), "bytecode shared_json");

    let (ir_res, ir_snap) = run_ir(src, limits);
    assert!(matches!(ir_res, Ok(Value::Int(42))), "ir_res={ir_res:?}");
    assert_zero_live(ir_snap, "ir shared_json");
}

#[test]
fn sibling_tasks_share_common_execution_budget_and_release_on_exit() {
    // Each child task reserves 4096B (CHILD_TASK_BYTES). With a 10_000B budget,
    // 2 concurrent sibling tasks fit (8192B + small lists), while 3 concurrent
    // sibling tasks must fail on child_task reservation and release everything.
    let ok_src = r#"
fn worker(ch: Channel[Int]) -> Int {
    let xs = [1, 2, 3, 4]
    send(ch, xs.length)
    return 0
}

fn main() -> Int {
    let ch: Channel[Int] = channel()
    sync {
        spawn worker(ch)
        spawn worker(ch)
    }
    let a = recv(ch)
    let b = recv(ch)
    return a + b
}
"#;
    let limits = VmLimits {
        max_steps: Some(200_000),
        max_collection_items: None,
        max_memory_bytes: Some(10_000),
    };
    let (ok_res, ok_snap) = run_bytecode(ok_src, limits);
    assert!(matches!(ok_res, Ok(Value::Int(8))), "ok_res={ok_res:?}");
    assert_zero_live(ok_snap, "sibling_tasks_ok");

    let over_src = r#"
fn hold(ch: Channel[Int]) -> Int {
    let _ = recv_cancelable(ch, current_cancel_token())
    return 0
}

fn main() -> Int {
    let ch: Channel[Int] = channel()
    sync {
        spawn hold(ch)
        spawn hold(ch)
        spawn hold(ch)
    }
    return 0
}
"#;
    let (err_res, err_snap) = run_bytecode(over_src, limits);
    let err = err_res.expect_err("3 concurrent sibling tasks must exceed 10_000B budget");
    assert!(err.contains("CUOTA DE MEMORIA VM EXCEDIDA:"), "err={err}");
    assert!(err.contains("resource=child_task"), "err={err}");
    assert!(err.contains("scope=execution"), "err={err}");
    assert_zero_live(err_snap, "sibling_tasks_over");
}

#[test]
fn cancelled_sibling_task_releases_all_reservations() {
    // Child task allocates a list and blocks on a cancelable channel; parent sync
    // body then trips the shared execution budget. Structured concurrency cancels
    // the blocked child and joins it; every reservation must return to 0.
    let src = r#"
fn waiter(ch: Channel[Int]) -> Int {
    let held = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    let _ = recv_cancelable(ch, current_cancel_token())
    return held.length
}

fn main() -> Int {
    let ch: Channel[Int] = channel()
    sync {
        spawn waiter(ch)
        let mut outer: List[List[Int]] = []
        let mut i = 0
        while i < 100 {
            outer.push([1, 2, 3, 4, 5, 6, 7, 8])
            i = i + 1
        }
    }
    return 0
}
"#;
    let limits = VmLimits {
        max_steps: Some(200_000),
        max_collection_items: None,
        max_memory_bytes: Some(8_000),
    };
    let (res, snap) = run_bytecode(src, limits);
    let err = res.expect_err("sync body must trip aggregate budget and cancel child");
    assert!(err.contains("CUOTA DE MEMORIA VM EXCEDIDA:"), "err={err}");
    assert_zero_live(snap, "cancelled_sibling_task");
}

#[test]
fn budget_errors_redact_secret_canaries_in_keys_values_and_json() {
    let src = r#"
fn main() -> Int {
    let mut m = map_new()
    let mut i = 0
    while i < 40 {
        let secret_key = "SECRET_KEY_CANARY_9911_" + to_string(i)
        m = map_set(m, secret_key, "SECRET_VAL_CANARY_7744")
        i = i + 1
    }
    return map_len(m)
}
"#;
    let limits = VmLimits {
        max_steps: Some(200_000),
        max_collection_items: None,
        max_memory_bytes: Some(1024),
    };
    let (res, snap) = run_bytecode(src, limits);
    let err = res.expect_err("map must exceed 1024B");
    assert!(err.contains("resource=map"), "err={err}");
    assert!(err.contains("scope=execution"), "err={err}");
    assert!(err.contains("consumption="), "err={err}");
    assert!(err.contains("requested="), "err={err}");
    assert!(err.contains("limit=1024B"), "err={err}");
    assert!(
        !err.contains("SECRET_KEY_CANARY_9911"),
        "leaked key in error: {err}"
    );
    assert!(
        !err.contains("SECRET_VAL_CANARY_7744"),
        "leaked value in error: {err}"
    );
    assert_zero_live(snap, "redacted_map_error");

    let json_src = r#"
fn main() -> Int {
    let mut docs: List[JsonDoc] = []
    let mut i = 0
    while i < 20 {
        match json_parse("{\"token\":\"SECRET_JSON_CANARY_3322\",\"n\":1}") {
            JsonParseResult::JsonOk(doc) => { docs.push(doc) },
            JsonParseResult::JsonInvalid(_) => {},
        }
        i = i + 1
    }
    return docs.length
}
"#;
    let json_limits = VmLimits {
        max_steps: Some(200_000),
        max_collection_items: None,
        max_memory_bytes: Some(900),
    };
    let (jres, jsnap) = run_bytecode(json_src, json_limits);
    let jerr = jres.expect_err("json docs must exceed 900B");
    assert!(jerr.contains("resource=json_buffer"), "jerr={jerr}");
    assert!(jerr.contains("scope=execution"), "jerr={jerr}");
    assert!(
        !jerr.contains("SECRET_JSON_CANARY_3322"),
        "leaked json in error: {jerr}"
    );
    assert_zero_live(jsnap, "redacted_json_error");
}

#[test]
fn disabled_budget_returns_no_snapshot_and_runs_unconstrained() {
    let src = r#"
fn main() -> Int {
    let xs = [1, 2, 3, 4]
    return xs.length
}
"#;
    let (res, snap) = run_bytecode(src, VmLimits::default());
    assert!(matches!(res, Ok(Value::Int(4))), "res={res:?}");
    assert!(snap.is_none(), "disabled budget must not allocate tracker");
}

#[test]
fn shared_map_and_list_cow_enforces_budget_without_double_charging() {
    // Sharing a map across aliases counts it once; mutating a shared alias triggers
    // COW and must charge the new copy, failing cleanly when over budget.
    let shared_ok = r#"
fn main() -> Int {
    let mut m = map_new()
    let mut i = 0
    while i < 10 {
        m = map_set(m, "k" + to_string(i), i)
        i = i + 1
    }
    let a1 = m
    let a2 = a1
    let a3 = a2
    return map_len(m) + map_len(a3)
}
"#;
    // 10 entries ~ 64 + 10*48 + 20 = 564B. Sharing 4x fits easily in 900B.
    let limits = VmLimits {
        max_steps: Some(200_000),
        max_collection_items: None,
        max_memory_bytes: Some(900),
    };
    let (ok_res, ok_snap) = run_bytecode(shared_ok, limits);
    assert!(matches!(ok_res, Ok(Value::Int(20))), "ok_res={ok_res:?}");
    assert_zero_live(ok_snap, "shared_map_ok");

    // Mutating a shared alias requires a COW copy (~614B) while original (~564B) is live -> ~1178B > 900B!
    let shared_cow_fail = r#"
fn main() -> Int {
    let mut m = map_new()
    let mut i = 0
    while i < 10 {
        m = map_set(m, "k" + to_string(i), i)
        i = i + 1
    }
    let alias = m
    let m2 = map_set(m, "extra", 99)
    return map_len(alias) + map_len(m2)
}
"#;
    let (err_res, err_snap) = run_bytecode(shared_cow_fail, limits);
    let err = err_res.expect_err("COW copy of shared map must exceed 900B ceiling");
    assert!(err.contains("resource=map"), "err={err}");
    assert!(err.contains("scope=execution"), "err={err}");
    assert_zero_live(err_snap, "shared_map_cow_fail");
}

#[test]
fn cli_max_memory_enforces_aggregate_budget_end_to_end() {
    let tmp = common::make_temp_dir("p1_296_cli_max_memory");
    let src_path = tmp.join("agg.nk");
    std::fs::write(
        &src_path,
        r#"
fn main() -> Int {
    let mut outer: List[List[Int]] = []
    let mut i = 0
    while i < 30 {
        outer.push([1, 2, 3, 4, 5, 6, 7, 8])
        i = i + 1
    }
    return outer.length
}
"#,
    )
    .unwrap();

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", "--max-memory", "4096"])
        .arg(&src_path)
        .output()
        .expect("run nokymac");
    assert!(
        !out.status.success(),
        "CLI must fail when aggregate budget exceeded"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("NK2202"),
        "expected NK2202 in stderr: {stderr}"
    );
    assert!(
        stderr.contains("resource=list"),
        "expected resource=list in stderr: {stderr}"
    );
    assert!(
        stderr.contains("scope=execution"),
        "expected scope=execution in stderr: {stderr}"
    );
}

#[test]
#[ignore = "Manual paired overhead measurement: cargo test --release --locked --test p1_296_aggregate_resource_budgets measure_budget_enabled_vs_disabled_overhead -- --ignored --nocapture"]
fn measure_budget_enabled_vs_disabled_overhead() {
    use std::time::Instant;

    let cases = [
        ("compute_collatz", "benchmarks/compute_collatz/bench.nk"),
        ("map_100k", "benchmarks/map_100k/bench.nk"),
        ("json_parse", "benchmarks/json_parse/bench.nk"),
    ];
    let budget_limits = VmLimits {
        max_steps: None,
        max_collection_items: None,
        max_memory_bytes: Some(256 * 1024 * 1024),
    };
    let reps = 9usize;

    for (name, rel_path) in cases {
        let src = std::fs::read_to_string(rel_path).expect("read bench");
        let (_, bc) = compile_both(&src);
        let shared = std::sync::Arc::new(bc);
        let mut disabled_ms = Vec::with_capacity(reps);
        let mut enabled_ms = Vec::with_capacity(reps);

        for i in 0..(reps + 1) {
            let order = if i % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            };
            for enabled in order {
                let mut vm = BytecodeVm::from_shared(std::sync::Arc::clone(&shared));
                if enabled {
                    vm = vm.with_limits(budget_limits);
                }
                let t0 = Instant::now();
                let res = vm.execute_function("main", vec![]).expect("bench ok");
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                assert!(matches!(res, Value::Int(_)));
                if enabled {
                    assert_zero_live(vm.budget_snapshot(), name);
                }
                if i > 0 {
                    if enabled {
                        enabled_ms.push(ms);
                    } else {
                        disabled_ms.push(ms);
                    }
                }
            }
        }
        disabled_ms.sort_by(|a, b| a.total_cmp(b));
        enabled_ms.sort_by(|a, b| a.total_cmp(b));
        let med_off = disabled_ms[reps / 2];
        let med_on = enabled_ms[reps / 2];
        let delta_pct = ((med_on - med_off) / med_off) * 100.0;
        println!(
            "[#296 overhead] {name}: disabled={med_off:.2}ms enabled={med_on:.2}ms delta={delta_pct:+.2}%"
        );
    }
}
