//! Phase 58 (`v2.9`, Milestone `#55`) integration tests:
//! - `#244`: Capability-gated WASM host policy approval (`nokyma.wasm_policy.v1`),
//!   structured JSONL audit logging, and unified VM/WASM fuel & memory budgets.
//! - `#245`: Reference Go HTTP+TX benchmark counterpart & ADR-001 architecture decision record.

use nokymac::codegen::{WasmEmitOptions, emit_wasm_binary};
use nokymac::frontend::{lexer, parser};
use nokymac::ir::lower::LoweringContext;
use nokymac::ir::perceus::PerceusPass;
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::VmLimits;
use nokymac::wasm_policy::{WasmHostPolicy, WasmPolicyEvaluator, run_wasm_with_policy};
use std::path::Path;
use std::process::Command;

fn temp_dir(prefix: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{}_{}_{}",
        prefix,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn p58_244_wasm_policy_validation_and_evaluator_fail_closed() {
    // 1. Fail-closed schema validation rejects allow-by-default and bare wildcard '*'
    assert!(
        WasmHostPolicy::from_json_str(
            r#"{"version":"nokyma.wasm_policy.v1","default_action":"allow"}"#
        )
        .is_err(),
        "default_action='allow' must be rejected"
    );
    assert!(
        WasmHostPolicy::from_json_str(
            r#"{"version":"nokyma.wasm_policy.v1","allowed_ops":[{"op":"*","capability":"AllCap"}]}"#
        )
        .is_err(),
        "bare wildcard '*' must be rejected"
    );
    assert!(
        WasmHostPolicy::from_json_str(
            r#"{"version":"nokyma.wasm_policy.v1","max_memory_bytes":1024}"#
        )
        .is_err(),
        "max_memory_bytes < 65536 must be rejected"
    );

    // 2. Valid declarative policy with namespace wildcard, per-op max_calls & max_arg_bytes
    let raw = r#"{
        "version": "nokyma.wasm_policy.v1",
        "default_action": "deny",
        "allow_log": true,
        "max_total_host_calls": 5,
        "max_steps": 50000,
        "max_memory_bytes": 262144,
        "allowed_ops": [
            { "op": "kv.get", "capability": "KvCap", "max_calls": 1, "max_arg_bytes": 16 },
            { "op": "math.*", "capability": "PureHost", "max_calls": 3 }
        ]
    }"#;
    let pol = WasmHostPolicy::from_json_str(raw).expect("valid policy must parse");
    assert_eq!(pol.max_steps, 50_000);
    assert_eq!(pol.max_memory_bytes, 262_144);

    let mut eval = WasmPolicyEvaluator::new(pol);
    assert!(eval.check_log(12, 10).is_ok());
    assert_eq!(eval.check_host_call("kv.get", 8, 20).unwrap(), "KvCap");
    // Second kv.get exceeds max_calls=1
    assert!(eval.check_host_call("kv.get", 8, 30).is_err());
    // Unapproved op denied fail-closed
    assert!(eval.check_host_call("net.fetch", 10, 40).is_err());
    // Wildcard namespace math.* allowed
    assert_eq!(
        eval.check_host_call("math.sqrt", 4, 50).unwrap(),
        "PureHost"
    );

    let jsonl = eval.audit_jsonl();
    assert_eq!(jsonl.lines().count(), 5);
    assert!(jsonl.contains(r#""decision":"allow""#));
    assert!(jsonl.contains(r#""decision":"deny""#));
    assert!(jsonl.contains(r#""capability":"KvCap""#));
}

#[test]
fn p58_244_wasm_host_policy_cli_end_to_end_with_audit_log() {
    let dir = temp_dir("nokyma_p58_policy");
    let nk_path = dir.join("plugin.nk");
    let wasm_path = dir.join("plugin.wasm");
    let allow_pol_path = dir.join("allow_policy.json");
    let deny_pol_path = dir.join("deny_policy.json");
    let audit_allow_path = dir.join("audit_allow.jsonl");
    let audit_deny_path = dir.join("audit_deny.jsonl");

    let src = r#"
fn main() -> Int {
    host_log("agent plugin start")
    let res = host_call("kv.get", "pet:1")
    return res.length
}
"#;
    std::fs::write(&nk_path, src).unwrap();

    let allow_pol = r#"{
        "version": "nokyma.wasm_policy.v1",
        "default_action": "deny",
        "allow_log": true,
        "max_total_host_calls": 4,
        "max_steps": 100000,
        "max_memory_bytes": 524288,
        "allowed_ops": [
            { "op": "kv.get", "capability": "KvCap", "max_calls": 2, "max_arg_bytes": 64 }
        ]
    }"#;
    let deny_pol = r#"{
        "version": "nokyma.wasm_policy.v1",
        "default_action": "deny",
        "allow_log": true,
        "max_total_host_calls": 4,
        "max_steps": 100000,
        "max_memory_bytes": 524288,
        "allowed_ops": []
    }"#;
    std::fs::write(&allow_pol_path, allow_pol).unwrap();
    std::fs::write(&deny_pol_path, deny_pol).unwrap();

    let bin = env!("CARGO_BIN_EXE_nokymac");

    // 1. Validate policy via CLI
    let chk = Command::new(bin)
        .args([
            "wasm-policy",
            "check",
            allow_pol_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("wasm-policy check failed to spawn");
    assert!(
        chk.status.success(),
        "wasm-policy check failed: {}",
        String::from_utf8_lossy(&chk.stderr)
    );

    // 2. Build WASM with --wasm-policy (auto-enables --wasm-host & unified budgets)
    let build = Command::new(bin)
        .args([
            "build",
            "--target",
            "wasm",
            "--wasm-policy",
            allow_pol_path.to_str().unwrap(),
            "-o",
            wasm_path.to_str().unwrap(),
            nk_path.to_str().unwrap(),
        ])
        .output()
        .expect("nokymac build --target wasm failed to spawn");
    assert!(
        build.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let build_out = String::from_utf8_lossy(&build.stdout);
    assert!(build_out.contains("max_steps=100000"));
    assert!(build_out.contains("max_memory_bytes=524288"));

    // 3. Run under allow_policy -> succeeds & emits structured JSONL audit log
    let run_ok = Command::new(bin)
        .args([
            "wasm-policy",
            "run",
            wasm_path.to_str().unwrap(),
            "--policy",
            allow_pol_path.to_str().unwrap(),
            "--audit-log",
            audit_allow_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("wasm-policy run failed to spawn");
    assert!(
        run_ok.status.success(),
        "expected allow_policy run to succeed, stderr={}",
        String::from_utf8_lossy(&run_ok.stderr)
    );
    let rep_ok = String::from_utf8_lossy(&run_ok.stdout);
    assert!(rep_ok.contains(r#""ok":true"#), "got: {}", rep_ok);
    assert!(
        rep_ok.contains(r#""steps_limit":100000"#),
        "got: {}",
        rep_ok
    );
    assert!(
        rep_ok.contains(r#""memory_limit_bytes":524288"#),
        "got: {}",
        rep_ok
    );

    let audit_ok = std::fs::read_to_string(&audit_allow_path).unwrap();
    assert_eq!(
        audit_ok.lines().count(),
        2,
        "expected 2 audit lines: {}",
        audit_ok
    );
    assert!(audit_ok.contains(r#""event":"nk_host_log""#));
    assert!(audit_ok.contains(r#""event":"nk_host_call""#));
    assert!(audit_ok.contains(r#""capability":"KvCap""#));
    assert!(audit_ok.contains(r#""decision":"allow""#));

    // 4. Run same WASM under deny_policy -> fails closed & logs deny decision
    let run_deny = Command::new(bin)
        .args([
            "wasm-policy",
            "run",
            wasm_path.to_str().unwrap(),
            "--policy",
            deny_pol_path.to_str().unwrap(),
            "--audit-log",
            audit_deny_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("wasm-policy run (deny) failed to spawn");
    assert!(
        !run_deny.status.success(),
        "expected deny_policy run to fail closed"
    );
    let rep_deny = String::from_utf8_lossy(&run_deny.stdout);
    assert!(rep_deny.contains("WASM_POLICY_DENIED"), "got: {}", rep_deny);
    let audit_deny = std::fs::read_to_string(&audit_deny_path).unwrap();
    assert!(
        audit_deny.contains(r#""decision":"deny""#),
        "got: {}",
        audit_deny
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p58_244_unified_vm_and_wasm_fuel_and_memory_budgets() {
    let loop_src = r#"
fn main() -> Int {
    let mut s = 0
    for i in 0..5000 {
        s = s + i
    }
    return s
}
"#;
    let tokens = lexer::tokenize(loop_src).unwrap();
    let ast = parser::Parser::new(tokens).parse_program().unwrap();
    let mut ir = LoweringContext::new().lower_program(&ast);
    PerceusPass::transform_module(&mut ir);

    // Unified tight step budget (50 steps) must trap in BOTH BytecodeVm and WASM
    let tight_limits = VmLimits::unified_budget(50, 65_536, None);
    let bc = BytecodeCompiler::compile_module(&ir).unwrap();
    let mut vm = BytecodeVm::new(bc).with_limits(tight_limits);
    assert!(
        vm.execute_function("main", vec![]).is_err(),
        "BytecodeVm must reject loop exceeding unified 50-step budget"
    );

    let wasm_opts = WasmEmitOptions::from_vm_limits(&tight_limits, false);
    assert_eq!(wasm_opts.max_steps, 50);
    assert_eq!(wasm_opts.effective_max_memory_bytes(), 65_536);
    assert_eq!(wasm_opts.max_memory_pages(), 1);
    let wasm_bytes = emit_wasm_binary(&ir, &wasm_opts).unwrap();

    let dir = temp_dir("nokyma_p58_budget");
    let wasm_path = dir.join("tight.wasm");
    std::fs::write(&wasm_path, &wasm_bytes).unwrap();
    let pol = WasmHostPolicy {
        max_steps: 50,
        max_memory_bytes: 65_536,
        ..WasmHostPolicy::default()
    };
    let rep = run_wasm_with_policy(&wasm_path, &pol, "main", None).unwrap();
    assert!(
        !rep.ok,
        "WASM must trap when exceeding unified 50-step budget"
    );
    assert_eq!(rep.steps_limit, 50);
    assert_eq!(rep.memory_limit_bytes, 65_536);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p58_245_fullstack_http_pg_go_benchmark_and_adr_present() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let go_srv = root.join("benchmarks/fullstack_http_pg/server.go");
    let adr_path = root.join("docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md");

    assert!(go_srv.is_file(), "missing Go fullstack_http_pg counterpart");
    let adr = std::fs::read_to_string(&adr_path).expect("missing ADR-001");
    assert!(
        adr.contains("fullstack_http_pg"),
        "ADR must document fullstack_http_pg"
    );
    assert!(
        adr.contains("Option C"),
        "ADR must document selected hybrid architecture"
    );
    assert!(
        adr.contains("Decision"),
        "ADR must include Decision section"
    );
    assert!(
        adr.contains("Consequences"),
        "ADR must include Consequences section"
    );

    // Verify Go server compiles cleanly when `go` is installed
    if let Ok(ver) = Command::new("go").arg("version").output()
        && ver.status.success()
    {
        let dir = temp_dir("nokyma_p58_go_build");
        let bin_out = dir.join("fullstack_go");
        let status = Command::new("go")
            .args([
                "build",
                "-o",
                bin_out.to_str().unwrap(),
                go_srv.to_str().unwrap(),
            ])
            .status()
            .expect("go build failed to spawn");
        assert!(
            status.success(),
            "benchmarks/fullstack_http_pg/server.go must compile"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
