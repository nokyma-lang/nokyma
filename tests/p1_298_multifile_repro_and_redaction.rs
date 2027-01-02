//! Regression suite for #298: multi-file reproduction bundles, source-free
//! shareable diagnostic reports, secret canary redaction, failure classification,
//! and safe pure replay from another directory.

mod common;

use common::make_temp_dir;
use nokymac::repro::{
    CausalFailure, FailureClass, TaskTraceEvent, build_shareable_report, classify_failure,
    collect_project_graph, replay_bundle,
};
use std::fs;
use std::path::Path;
use std::process::Command;

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let ty = entry.file_type().unwrap();
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn three_file_runtime_failure_replays_in_another_directory_with_same_code_and_location() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let orig_dir = make_temp_dir("p1_298_three_file_orig");
    let moved_root = make_temp_dir("p1_298_three_file_moved");

    let lib_dir = orig_dir.join("lib");
    fs::create_dir_all(&lib_dir).unwrap();
    fs::write(
        lib_dir.join("math.nk"),
        r#"
pub fn safe_div(a: Int, b: Int) -> Int {
    return a / b
}
"#,
    )
    .unwrap();
    fs::write(
        lib_dir.join("service.nk"),
        r#"
import "math.nk"

pub fn compute(x: Int) -> Int {
    return safe_div(x, 0)
}
"#,
    )
    .unwrap();
    let entry = orig_dir.join("main.nk");
    fs::write(
        &entry,
        r#"
import "lib/service.nk"

fn main() -> Int {
    return compute(42)
}
"#,
    )
    .unwrap();

    let bundle_orig = orig_dir.join("bundle");
    let out = Command::new(bin)
        .args([
            "run",
            "--json",
            "--repro-dir",
            bundle_orig.to_str().unwrap(),
            entry.to_str().unwrap(),
        ])
        .output()
        .expect("run nokymac");
    assert!(
        !out.status.success(),
        "expected runtime division-by-zero failure"
    );

    // Verify all 3 files + manifest + shareable report were captured.
    assert!(bundle_orig.join("manifest.json").exists());
    assert!(bundle_orig.join("shareable_report.json").exists());
    assert!(bundle_orig.join("files/main.nk").exists());
    assert!(bundle_orig.join("files/lib/service.nk").exists());
    assert!(bundle_orig.join("files/lib/math.nk").exists());

    // Move bundle to a completely separate directory and delete original project!
    let moved_bundle = moved_root.join("repro_copy");
    copy_dir_recursive(&bundle_orig, &moved_bundle);
    fs::remove_dir_all(&orig_dir).unwrap();
    assert!(!orig_dir.exists());

    // Replay from the moved directory via CLI.
    let replay_out = Command::new(bin)
        .args(["repro", "replay", "--json", moved_bundle.to_str().unwrap()])
        .output()
        .expect("run nokymac repro replay");
    let stdout = String::from_utf8_lossy(&replay_out.stdout);
    assert!(
        replay_out.status.success(),
        "replay should match recorded failure: stdout={stdout} stderr={}",
        String::from_utf8_lossy(&replay_out.stderr)
    );
    assert!(stdout.contains("\"matched\":true"), "stdout={stdout}");
    assert!(
        stdout.contains("\"recorded_code\":\"NK2401\""),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("\"replayed_code\":\"NK2401\""),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("\"classification\":\"external_data_error\""),
        "stdout={stdout}"
    );
}

#[test]
fn three_file_typecheck_failure_replays_in_another_directory() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let orig_dir = make_temp_dir("p1_298_three_file_tc_orig");
    let moved_root = make_temp_dir("p1_298_three_file_tc_moved");

    let sub = orig_dir.join("pkg");
    fs::create_dir_all(&sub).unwrap();
    fs::write(
        sub.join("leaf.nk"),
        "pub fn leaf_val() -> String { return \"ok\" }\n",
    )
    .unwrap();
    fs::write(
        sub.join("mid.nk"),
        "import \"leaf.nk\"\npub fn mid_val() -> String { return leaf_val() }\n",
    )
    .unwrap();
    let entry = orig_dir.join("app.nk");
    fs::write(
        &entry,
        "import \"pkg/mid.nk\"\nfn main() -> Int {\n    return mid_val()\n}\n",
    )
    .unwrap();

    let bundle_orig = orig_dir.join("bundle");
    let out = Command::new(bin)
        .args([
            "check",
            "--json",
            "--repro-dir",
            bundle_orig.to_str().unwrap(),
            entry.to_str().unwrap(),
        ])
        .output()
        .expect("check nokymac");
    assert!(!out.status.success(), "expected NK1001 type mismatch");

    let moved_bundle = moved_root.join("bundle_tc");
    copy_dir_recursive(&bundle_orig, &moved_bundle);
    fs::remove_dir_all(&orig_dir).unwrap();

    let res = replay_bundle(&moved_bundle).expect("replay must succeed");
    assert!(res.matched, "res={res:?}");
    assert_eq!(res.recorded_code, "NK1001");
    assert_eq!(res.replayed_code, "NK1001");
    assert_eq!(res.recorded_location, res.replayed_location);
    assert_eq!(res.classification, "static_diagnostic");
}

#[test]
fn missing_or_tampered_dependency_fails_explicitly_instead_of_simulating_success() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let dir = make_temp_dir("p1_298_missing_dep");
    fs::write(
        dir.join("dep.nk"),
        "pub fn bad(x: Int) -> Int { return x / 0 }\n",
    )
    .unwrap();
    let entry = dir.join("main.nk");
    fs::write(
        &entry,
        "import \"dep.nk\"\nfn main() -> Int { return bad(1) }\n",
    )
    .unwrap();

    let bundle = dir.join("bundle");
    let out = Command::new(bin)
        .args([
            "run",
            "--json",
            "--repro-dir",
            bundle.to_str().unwrap(),
            entry.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());

    // 1. Delete bundled dependency -> must fail explicitly naming dep.nk.
    fs::remove_file(bundle.join("files/dep.nk")).unwrap();
    let err = replay_bundle(&bundle).expect_err("missing dependency must fail");
    assert!(
        err.contains("Missing dependency file in bundle: dep.nk"),
        "err={err}"
    );

    // 2. Restore with tampered content -> must fail with checksum mismatch.
    fs::write(
        bundle.join("files/dep.nk"),
        "pub fn bad(x: Int) -> Int { return x }\n",
    )
    .unwrap();
    let err2 = replay_bundle(&bundle).expect_err("tampered dependency must fail");
    assert!(err2.contains("Checksum mismatch"), "err2={err2}");

    // 3. Replaying a shareable redacted report -> must fail explicitly as insufficient.
    let err3 = replay_bundle(&bundle.join("shareable_report.json"))
        .expect_err("shareable report must not be replayed");
    assert!(
        err3.contains("Insufficient evidence to replay"),
        "err3={err3}"
    );
}

#[test]
fn shareable_report_redacts_secret_canaries_in_env_source_paths_errors_and_traces() {
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let base = make_temp_dir("p1_298_CANARY_PATH_SECRET_6633");
    let entry = base.join("main.nk");
    fs::write(
        &entry,
        r#"
fn main() -> Int {
    let secret_lit = "CANARY_SRC_SECRET_7722"
    assert(false, "CANARY_ERR_SECRET_5544 Bearer sk-live-CANARY_BEARER_4455 postgres://admin:CANARY_PG_3366@db.local/app")
    return secret_lit.length
}
"#,
    )
    .unwrap();

    let shareable_path = base.join("shareable.json");
    let out = Command::new(bin)
        .env("NOKYMA_REPRO_SECRET", "CANARY_ENV_SECRET_8811")
        .args([
            "run",
            "--json",
            "--repro-shareable",
            shareable_path.to_str().unwrap(),
            entry.to_str().unwrap(),
        ])
        .output()
        .expect("run nokymac");
    assert!(!out.status.success());

    let report = fs::read_to_string(&shareable_path).expect("read shareable report");
    assert!(
        report.contains("\"mode\":\"shareable_redacted\""),
        "report={report}"
    );
    assert!(report.contains("\"reproducible\":false"), "report={report}");
    assert!(
        report.contains("\"insufficient_for_replay\":true"),
        "report={report}"
    );
    assert!(
        report.contains("\"sources_included\":false"),
        "report={report}"
    );
    assert!(report.contains("\"env_captured\":false"), "report={report}");
    assert!(report.contains("\"included\":false"), "report={report}");

    for canary in [
        "CANARY_ENV_SECRET_8811",
        "CANARY_SRC_SECRET_7722",
        "CANARY_PATH_SECRET_6633",
        "CANARY_ERR_SECRET_5544",
        "CANARY_BEARER_4455",
        "CANARY_PG_3366",
    ] {
        assert!(
            !report.contains(canary),
            "secret canary '{canary}' leaked into shareable report: {report}"
        );
    }

    // Also verify trace-event secret redaction directly through the #287 trace consumer API.
    let graph = collect_project_graph(&entry, None);
    let failure = CausalFailure {
        phase: "runtime".to_string(),
        code: "NK2900".to_string(),
        classification: classify_failure("runtime", "NK2900", "Underflow de pila en ADD"),
        file: Some(entry.to_string_lossy().into_owned()),
        line: Some(4),
        column: Some(5),
        message: "Underflow de pila en ADD".to_string(),
        task_chain: vec![
            TaskTraceEvent {
                task_id: "root".to_string(),
                parent_task_id: None,
                kind: "spawn".to_string(),
                function: "main".to_string(),
                file: Some("/home/CANARY_TRACE_PATH_1188/main.nk".to_string()),
                line: Some(2),
                detail: Some("token=CANARY_TRACE_2277".to_string()),
            },
            TaskTraceEvent {
                task_id: "child-1".to_string(),
                parent_task_id: Some("root".to_string()),
                kind: "error".to_string(),
                function: "worker".to_string(),
                file: Some("/home/CANARY_TRACE_PATH_1188/worker.nk".to_string()),
                line: Some(9),
                detail: Some("Authorization: Bearer CANARY_TRACE_BEARER_0099".to_string()),
            },
        ],
    };
    let trace_report = build_shareable_report(&graph, "run", "bytecode_vm", &failure);
    assert!(
        trace_report.contains("\"classification\":\"vm_invariant\""),
        "trace_report={trace_report}"
    );
    for trace_canary in [
        "CANARY_TRACE_PATH_1188",
        "CANARY_TRACE_2277",
        "CANARY_TRACE_BEARER_0099",
    ] {
        assert!(
            !trace_report.contains(trace_canary),
            "trace canary '{trace_canary}' leaked into shareable report: {trace_report}"
        );
    }
    assert_eq!(failure.classification, FailureClass::VmInvariant);
}

#[test]
fn imported_parse_error_preserves_entry_and_replays_at_dependency() {
    let dir = make_temp_dir("import_parse");
    let root = "import \"helper.nk\"\nfn main() -> Int { return helper() }\n";
    let helper = "fn helper() -> Int { return\n";
    fs::write(dir.join("root.nk"), root).unwrap();
    fs::write(dir.join("helper.nk"), helper).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .current_dir(&dir)
        .args([
            "check",
            "--repro-dir",
            "bundle",
            "--repro-shareable",
            "share.json",
            "root.nk",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let moved = make_temp_dir("moved_parse").join("bundle");
    copy_dir_recursive(&dir.join("bundle"), &moved);
    for (name, src) in [
        ("repro.nk", root),
        ("files/root.nk", root),
        ("files/helper.nk", helper),
    ] {
        assert_eq!(fs::read_to_string(moved.join(name)).unwrap(), src);
    }
    let report = fs::read_to_string(dir.join("share.json")).unwrap();
    assert!(
        report.contains(r#""file":"helper.nk""#) && !report.contains("fn helper"),
        "{report}"
    );
    let result = replay_bundle(&moved).unwrap();
    assert!(result.matched, "{}", result.to_json());
    assert_eq!(result.replayed_code, "NK0103");
    assert_eq!(result.replayed_location, "helper.nk:1:22");
}
