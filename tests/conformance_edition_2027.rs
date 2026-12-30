//! Standalone **Nokyma Edition 2027 (`v3.0.0`) Conformance Test Suite** (Phase 59 `#246`).
//!
//! Each test maps directly to a normative section of
//! [`docs/spec/nokyma-edition-2027-spec.md`](../docs/spec/nokyma-edition-2027-spec.md)
//! so independent implementations and releases can verify full Edition 2027 compliance.

use nokymac::codegen::{WasmEmitOptions, emit_wasm_binary};
use nokymac::frontend::{lexer, loader, parser};
use nokymac::ir::lower::LoweringContext;
use nokymac::ir::perceus::PerceusPass;
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{Value, VmLimits};
use nokymac::semantic::typecheck::TypeChecker;
use nokymac::wasm_policy::{WasmHostPolicy, WasmPolicyEvaluator};
use std::path::Path;

fn check_and_run_int(src: &str) -> i64 {
    let prog = loader::load_program_from_source(src, "conformance.nk")
        .expect("conformance program must load & parse");
    TypeChecker::new()
        .check_program(&prog)
        .expect("conformance program must typecheck");
    let mut ir = LoweringContext::new().lower_program(&prog);
    PerceusPass::transform_module(&mut ir);
    let bc = BytecodeCompiler::compile_module(&ir).expect("bytecode compile must succeed");
    let mut vm =
        BytecodeVm::new(bc).with_limits(VmLimits::unified_budget(200_000, 4 * 1024 * 1024, None));
    match vm
        .execute_function("main", vec![])
        .expect("vm exec must succeed")
    {
        Value::Int(n) => n,
        other => panic!("expected Int return, got {:?}", other),
    }
}

#[test]
fn conformance_s2_expression_interpolation_tuples_and_index_assign() {
    let src = r#"
fn main() -> Int {
    let i = 4
    let mut xs = [10, 20, 30]
    xs[1] = 25
    let msg = "line {i + 1}: {xs[1]} {{ok}}"
    assert(msg == "line 5: 25 {{ok}}")

    let (a, _, c) = (7, "ignored", 35)
    let mut m: Map[String, Int] = map_new()
    m["sum"] = a + c
    assert(m["sum"] == 42)
    return m["sum"]
}
"#;
    assert_eq!(check_and_run_int(src), 42);
}

#[test]
fn conformance_s3_refinements_newtypes_adts_and_branch_unification() {
    let src = r#"
type Port = Int where value >= 1 and value <= 65535
newtype TenantId = String
type Outcome[T] = Success(T) | Failure(String)

fn pick_port(p: Port, ok: Bool) -> Int {
    let tag = if ok { str_trim("  prod  ") } else { "dev" }
    assert(tag.length == 4 or tag.length == 3)
    return p
}

fn main() -> Int {
    let t = TenantId("acme")
    assert(t.value == "acme")
    let res = Outcome::Success(pick_port(443, true))
    return match res {
        Outcome::Success(v) => v,
        Outcome::Failure(_) => 0
    }
}
"#;
    assert_eq!(check_and_run_int(src), 443);

    // Non-exhaustive match must be rejected statically
    let bad_match = r#"
fn main() -> Int {
    let r: Result[Int, String] = Ok(1)
    return match r { Ok(x) => x }
}
"#;
    let prog = loader::load_program_from_source(bad_match, "bad_match.nk").unwrap();
    assert!(
        TypeChecker::new().check_program(&prog).is_err(),
        "§3.3: non-exhaustive match must fail at compile time"
    );
}

#[test]
fn conformance_s4_and_s5_capabilities_and_import_confinement() {
    // §5: Zero ambient authority — fs_read_text without FsCap fails statically
    let unpriv = r#"
fn main() -> Int {
    let s = fs_read_text("/etc/passwd")
    return s.length
}
"#;
    let prog = loader::load_program_from_source(unpriv, "unpriv.nk").unwrap();
    assert!(
        TypeChecker::new().check_program(&prog).is_err(),
        "§5: unprivileged fs_read_text must be rejected statically"
    );

    // §5: Import path confinement rejects .. and absolute paths
    assert!(
        loader::load_program_from_source(
            "import \"../secret.nk\"\nfn main() -> Int { return 0 }",
            "trav.nk"
        )
        .is_err(),
        "§5: path traversal import must be rejected"
    );
    assert!(
        loader::load_program_from_source(
            "import \"/etc/passwd\"\nfn main() -> Int { return 0 }",
            "abs.nk"
        )
        .is_err(),
        "§5: absolute import path must be rejected"
    );
}

#[test]
fn conformance_s6_unified_vm_wasm_budgets_and_policy_fail_closed() {
    let src = r#"
fn main() -> Int {
    let mut acc = 0
    for i in 1..=10 {
        acc = acc + i
    }
    return acc
}
"#;
    assert_eq!(check_and_run_int(src), 55);

    let tokens = lexer::tokenize(src).unwrap();
    let ast = parser::Parser::new(tokens).parse_program().unwrap();
    let ir = LoweringContext::new().lower_program(&ast);
    let limits = VmLimits::unified_budget(50_000, 131_072, None);
    let wasm_opts = WasmEmitOptions::from_vm_limits(&limits, false);
    assert_eq!(wasm_opts.max_steps, 50_000);
    assert_eq!(wasm_opts.max_memory_pages(), 2);
    let bytes = emit_wasm_binary(&ir, &wasm_opts).expect("conformance WASM emit must succeed");
    assert_eq!(&bytes[0..4], b"\0asm");

    // Fail-closed policy denies unapproved ops
    let mut eval = WasmPolicyEvaluator::new(WasmHostPolicy::default());
    assert!(eval.check_host_call("fs.read", 16, 10).is_err());
    assert!(eval.audit_jsonl().contains(r#""decision":"deny""#));
}

#[test]
fn conformance_s7_and_s8_a2a_macaroons_and_normative_artifacts_present() {
    // §7: A2A macaroon mint, attenuation & fail-closed escalation check
    let a2a_src = r#"
import "std/a2a.nk"
fn main() -> Int {
    let k = "conformance-root-key-32-bytes-ok"
    let tok = a2a_attenuate_caveat(a2a_mint_macaroon(k, "c1", "https://agent.local"), Caveat::Method("POST"))
    let allow_ok = match a2a_verify_macaroon(k, tok, "agent.local", "POST", "/a2a/tasks/send", "NetCap", 1700000000000) {
        Result::Ok(v) => v,
        Result::Err(_) => false
    }
    let deny_ok = match a2a_verify_macaroon(k, tok, "agent.local", "DELETE", "/a2a/tasks/send", "NetCap", 1700000000000) {
        Result::Ok(_) => false,
        Result::Err(_) => true
    }
    assert(allow_ok and deny_ok)
    return 1
}
"#;
    assert_eq!(check_and_run_int(a2a_src), 1);

    // §8: Normative Edition 2027 spec, audit scope, governance, RFC template, ADR-001, GBNF & Gym
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "docs/spec/nokyma-edition-2027-spec.md",
        "docs/spec/external-security-audit-scope.md",
        "docs/spec/rfcs/0000-template.md",
        "docs/architecture/ADR-001-aot-vs-vm-jit-fast-io.md",
        "docs/ai_ready/nokyma.gbnf",
        "evals/gym/tasks.jsonl",
        "GOVERNANCE.md",
    ] {
        assert!(
            root.join(rel).is_file(),
            "missing normative Edition 2027 artifact: {}",
            rel
        );
    }
}
