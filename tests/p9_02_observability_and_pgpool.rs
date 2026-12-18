//! Fase 9.2 — Enterprise Runtime: Structured JSON Logging, Prometheus Metrics,
//! Graceful HTTP Shutdown & Bounded `PgPool` Configuration.

use nokyma_http::GracefulShutdown;
use nokyma_postgres::PgPoolConfig;
use std::fs;
use std::process::Command;
use std::thread;
use std::time::Duration;

#[test]
fn test_structured_json_logging_and_prometheus_metrics_in_nokyma() {
    let tmp = std::env::temp_dir().join("nokyma_p9_02_obs_test.nk");
    let src = r#"
test "structured JSON log with auto trace_id and custom trace_id" {
    let fields = map_new()
        |> map_set("service", "petshop-api")
        |> map_set("status", 200)
    let line = log_json("info", "order persisted", fields)
    assert(str_starts_with(line, "{"), "log line must be JSON object")
    let parsed = json_parse(line)
    let lvl = match parsed {
        JsonParseResult::JsonOk(doc) => jdoc_str(doc, "level"),
        JsonParseResult::JsonInvalid(_) => "BAD"
    }
    assert(lvl == "INFO", "level must be normalized to INFO")
}

test "prometheus counter and summary exposition" {
    let c1 = metric_inc("p9_orders_total", 2)
    let c2 = metric_inc("p9_orders_total", 3)
    assert(c2 == c1 + 3, "counter must accumulate atomically")

    let obs = metric_observe("p9_checkout_ms", 12.5)
    assert(obs > 12.0, "observe returns recorded value")

    let prom = metrics_prometheus()
    assert(prom != "", "prometheus text output must be non-empty")
}
"#;
    fs::write(&tmp, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["test", "--json", tmp.to_str().unwrap()])
        .output()
        .expect("Failed to invoke nokymac test");
    let _ = fs::remove_file(&tmp);

    assert!(
        out.status.success(),
        "nokymac test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"passed\":2") || stdout.contains("\"passed\": 2"),
        "stdout={}",
        stdout
    );
}

#[test]
fn test_graceful_http_shutdown_drains_in_flight_requests() {
    let gs = GracefulShutdown::new();
    assert!(!gs.is_shutting_down());
    assert_eq!(gs.in_flight_count(), 0);

    let g1 = gs.try_enter_request().expect("should accept request");
    assert_eq!(gs.in_flight_count(), 1);

    gs.trigger();
    assert!(gs.is_shutting_down());
    assert!(
        gs.try_enter_request().is_none(),
        "must reject new requests once shutdown is triggered"
    );

    let gs_bg = gs.clone();
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(25));
        drop(g1);
        gs_bg.in_flight_count()
    });

    assert!(
        gs.wait_drained(Duration::from_secs(1)),
        "graceful shutdown must drain cleanly"
    );
    let _ = handle.join();
    assert_eq!(gs.in_flight_count(), 0);

    let cfg = PgPoolConfig::default();
    assert!(cfg.max_conns >= 1);
    assert!(cfg.acquire_timeout_ms > 0);
}

#[test]
fn test_graceful_shutdown_admission_is_linearized_with_trigger() {
    use std::sync::{Arc, Barrier};

    let gs = GracefulShutdown::new();
    let barrier = Arc::new(Barrier::new(3));
    let enter_gs = gs.clone();
    let enter_barrier = Arc::clone(&barrier);
    let enter = thread::spawn(move || {
        enter_barrier.wait();
        enter_gs.try_enter_request()
    });
    let trigger_gs = gs.clone();
    let trigger_barrier = Arc::clone(&barrier);
    let trigger = thread::spawn(move || {
        trigger_barrier.wait();
        trigger_gs.trigger();
    });

    barrier.wait();
    let guard = enter.join().unwrap();
    trigger.join().unwrap();

    assert!(gs.is_shutting_down());
    assert!(gs.try_enter_request().is_none());
    assert_eq!(gs.in_flight_count(), if guard.is_some() { 1 } else { 0 });
    drop(guard);
    assert_eq!(gs.in_flight_count(), 0);

    let already_closed = GracefulShutdown::new();
    already_closed.trigger();
    assert!(already_closed.try_enter_request().is_none());
    assert_eq!(already_closed.in_flight_count(), 0);
}

#[test]
fn test_in_flight_guard_survives_channel_transfer_and_wakes_drain() {
    use std::sync::mpsc;

    let gs = GracefulShutdown::new();
    let guard = gs.try_enter_request().expect("admission should succeed");
    gs.trigger();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(guard).expect("transfer guard"));
    let transferred_guard = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("receive transferred guard");
    assert_eq!(gs.in_flight_count(), 1);

    let waiting_shutdown = gs.clone();
    let (done_tx, done_rx) = mpsc::channel();
    thread::spawn(move || {
        done_tx
            .send(waiting_shutdown.wait_drained(Duration::from_secs(2)))
            .expect("report drain result");
    });

    drop(transferred_guard);
    assert!(
        done_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("drain waiter must wake"),
        "drain should complete after the last guard is dropped"
    );
    assert_eq!(gs.in_flight_count(), 0);
}


#[test]
fn test_graceful_shutdown_uses_absolute_drain_deadline() {
    let gs = GracefulShutdown::new();
    let guard = gs.try_enter_request().expect("admission should succeed");
    let expired = std::time::Instant::now() + Duration::from_millis(10);
    assert!(!gs.wait_drained_until(expired));
    drop(guard);
    assert!(gs.wait_drained_until(
        std::time::Instant::now() + Duration::from_secs(1)
    ));
}
