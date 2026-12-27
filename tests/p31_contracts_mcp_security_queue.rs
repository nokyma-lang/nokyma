//! Phase 31 (`#175`–`#178`) end-to-end integration tests:
//! - `#175`: Ed25519-signed `nokyma.contract.json` (AST hash + JSON Schema + OpenAPI 3.1) & `contract diff`
//! - `#176`: Zero-boilerplate MCP server codegen, live module MCP JSON-RPC dispatch & A2A Agent Card
//! - `#177`: Macaroon attenuated capability delegation, persistent KvStore anti-replay & policy key rotation/revocation
//! - `#178`: Durable `QueueCap` (disk persistence + idempotency + persistent DLQ + W3C `traceparent`)

use nokymac::frontend::{lexer, parser};
use nokymac::mcp::{
    discover_exported_tools, dispatch_module_mcp_jsonrpc, generate_agent_card_from_program,
    generate_mcp_wrapper_nk,
};
use nokymac::pkg::{
    ContractDocument, KeyStatus, ProjectPolicy, diff_contracts, emit_contract_from_file,
    generate_ed25519_keypair, verify_contract_signature,
};
use nokymac::runtime::vm::VmLimits;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nokyma_p31_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn p31_175_signed_contract_emit_verify_and_breaking_diff() {
    let dir = temp_dir("175");
    let v1_path = dir.join("svc_v1.nk");
    let v2_ok_path = dir.join("svc_v2_compat.nk");
    let v3_break_path = dir.join("svc_v3_break.nk");

    fs::write(
        &v1_path,
        r#"
struct Order {
    id: String,
    price_cents: Int
}

/// Computes taxed total in cents.
fn price_total(order: Order, tax_bps: Int) -> Int {
    return order.price_cents + (order.price_cents * tax_bps) / 10000
}
"#,
    )
    .unwrap();

    fs::write(
        &v2_ok_path,
        r#"
struct Order {
    id: String,
    price_cents: Int,
    note: Option[String]
}

/// Computes taxed total in cents (implementation refactored, contract preserved).
fn price_total(order: Order, tax_bps: Int) -> Int {
    let extra = (order.price_cents * tax_bps) / 10000
    return order.price_cents + extra
}

/// Additive helper function.
fn currency_code() -> String {
    return "EUR"
}
"#,
    )
    .unwrap();

    fs::write(
        &v3_break_path,
        r#"
struct Order {
    id: String,
    price_cents: Int,
    mandatory_sku: String
}

fn price_total(net: borrow NetCap, order: Order, tax_bps: Int) -> String {
    return order.id
}
"#,
    )
    .unwrap();

    let (seed_hex, pub_hex) = generate_ed25519_keypair(Some(
        "1111111111111111111111111111111111111111111111111111111111111111",
    ))
    .unwrap();

    let c1 = emit_contract_from_file(&v1_path, Some(&seed_hex)).unwrap();
    assert!(c1.pure_computation);
    assert!(c1.functions.contains_key("price_total"));
    assert!(c1.types.contains_key("Order"));
    assert!(c1.openapi_3_1_json.contains("\"openapi\"") && c1.openapi_3_1_json.contains("3.1.0"));
    verify_contract_signature(&c1, Some(&pub_hex)).expect("valid Ed25519 contract");

    // Round-trip JSON + tamper detection
    let raw = c1.to_json_string();
    let parsed = ContractDocument::from_json_str(&raw).unwrap();
    verify_contract_signature(&parsed, Some(&pub_hex)).expect("round-trip verify");

    let mut tampered = parsed.clone();
    tampered.ast_sha256 = "0".repeat(64);
    assert!(
        verify_contract_signature(&tampered, Some(&pub_hex)).is_err(),
        "tampered AST hash must fail verification"
    );

    // Non-breaking diff
    let c2 = emit_contract_from_file(&v2_ok_path, Some(&seed_hex)).unwrap();
    let ok_diff = diff_contracts(&c1, &c2);
    assert!(
        ok_diff.is_compatible(),
        "additive changes must be compatible: {:?}",
        ok_diff.breaking
    );
    assert!(ok_diff.ast_changed);
    assert!(
        ok_diff
            .non_breaking
            .iter()
            .any(|c| c.kind == "function_added")
    );

    // Breaking diff
    let c3 = emit_contract_from_file(&v3_break_path, Some(&seed_hex)).unwrap();
    let bad_diff = diff_contracts(&c1, &c3);
    assert!(!bad_diff.is_compatible(), "breaking changes must fail diff");
    assert!(
        bad_diff
            .breaking
            .iter()
            .any(|c| c.kind == "struct_required_field_added")
    );
    assert!(
        bad_diff
            .breaking
            .iter()
            .any(|c| c.kind == "return_type_changed")
    );
    assert!(
        bad_diff
            .breaking
            .iter()
            .any(|c| c.kind == "module_capability_added")
    );

    // CLI contract diff exit code 1 on breaking
    let c1_file = dir.join("c1.contract.json");
    let c3_file = dir.join("c3.contract.json");
    fs::write(&c1_file, c1.to_json_string()).unwrap();
    fs::write(&c3_file, c3.to_json_string()).unwrap();
    let bin = env!("CARGO_BIN_EXE_nokymac");
    let status = Command::new(bin)
        .args([
            "contract",
            "diff",
            "--json",
            c1_file.to_str().unwrap(),
            c3_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !status.status.success(),
        "CLI contract diff must exit non-zero on breaking changes"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p31_176_zero_boilerplate_mcp_codegen_and_agent_card() {
    let src = r#"
/// @mcp
/// Adds two integer prices in cents.
fn add_cents(a: Int, b: Int) -> Int {
    return a + b
}

/// Internal helper not exposed because @mcp annotations exist.
fn _helper(x: Int) -> Int {
    return x
}
"#;
    let tokens = lexer::tokenize(src).unwrap();
    let prog = parser::Parser::new(tokens).parse_program().unwrap();

    let tools = discover_exported_tools(&prog);
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "add_cents");
    assert!(tools[0].description.contains("Adds two integer prices"));

    // A2A Agent Card
    let card = generate_agent_card_from_program(
        &prog,
        "pricing-agent",
        "1.3.0",
        "https://agent.nokyma.dev",
    );
    assert!(card.contains("\"protocolVersion\":\"0.2.1\""));
    assert!(card.contains("\"mcpEndpoint\":\"https://agent.nokyma.dev/mcp\""));
    assert!(card.contains("\"name\":\"add_cents\""));

    // Zero-boilerplate MCP wrapper .nk codegen
    let wrapper = generate_mcp_wrapper_nk(
        "pricing.nk",
        &prog,
        "pricing-agent",
        "1.3.0",
        "https://agent.nokyma.dev",
    );
    assert!(wrapper.contains("import \"std/mcp\""));
    assert!(wrapper.contains("generated_agent_card_json"));
    assert!(wrapper.contains("add_cents(arg_a, arg_b)"));

    // Live JSON-RPC 2.0 MCP dispatch against the module
    let list_resp = dispatch_module_mcp_jsonrpc(
        &prog,
        "pricing-agent",
        "1.3.0",
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#,
        VmLimits::default(),
    )
    .unwrap();
    assert!(list_resp.contains("\"name\":\"add_cents\""));

    let call_resp = dispatch_module_mcp_jsonrpc(
        &prog,
        "pricing-agent",
        "1.3.0",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"add_cents","arguments":{"a":1950,"b":50}}}"#,
        VmLimits::default(),
    )
    .unwrap();
    assert!(call_resp.contains("\"isError\":false"));
    assert!(call_resp.contains("2000"));
}

#[test]
fn p31_177_policy_key_rotation_and_revocation() {
    let raw = r#"{
        "default_allow_caps": ["ClockCap"],
        "revoked_kids": ["key-old"],
        "trusted_keys": {
            "key-active": {
                "pubkey": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "status": "active",
                "not_before_ms": 1000,
                "not_after_ms": 9000
            },
            "key-rotating": {
                "pubkey": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                "status": "rotating",
                "not_before_ms": 1000,
                "not_after_ms": 5000
            },
            "key-old": {
                "pubkey": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
                "status": "active"
            }
        }
    }"#;
    let policy = ProjectPolicy::parse_json_with_root(raw, PathBuf::from(".")).unwrap();
    assert_eq!(
        policy.verify_key_id("key-active", 2000).unwrap().status,
        KeyStatus::Active
    );
    assert_eq!(
        policy.verify_key_id("key-rotating", 2000).unwrap().status,
        KeyStatus::Rotating
    );
    assert!(
        policy.verify_key_id("key-active", 500).is_err(),
        "before not_before_ms rejected"
    );
    assert!(
        policy.verify_key_id("key-active", 9500).is_err(),
        "after not_after_ms rejected"
    );
    assert!(
        policy.verify_key_id("key-old", 2000).is_err(),
        "revoked kid rejected"
    );
    assert!(
        policy
            .ensure_pubkey_not_revoked(
                "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
            )
            .is_err(),
        "revoked pubkey rejected"
    );
}

#[test]
fn p31_178_durable_queue_idempotency_dlq_and_traceparent() {
    let dir = temp_dir("178");
    let q_file = dir.join("orders_queue.json");
    let tp = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

    // Process 1: enqueue with idempotency key + W3C traceparent
    {
        let q1 = nokyma_queue::QueueCapHandle::open_durable(q_file.clone(), 2).unwrap();
        assert!(
            q1.push_with_meta(
                "{\"order\":1}".into(),
                Some("idem-1".into()),
                Some(tp.into())
            )
            .unwrap()
        );
        assert!(
            !q1.push_with_meta(
                "{\"order\":1}".into(),
                Some("idem-1".into()),
                Some(tp.into())
            )
            .unwrap(),
            "duplicate idempotency key ignored"
        );
        assert_eq!(q1.ready_len(), 1);
    }

    // Process 2 (simulated restart from disk): lease, verify traceparent, fail twice -> persistent DLQ
    {
        let q2 = nokyma_queue::QueueCapHandle::open_durable(q_file.clone(), 2).unwrap();
        assert_eq!(q2.ready_len(), 1);
        assert!(
            !q2.push_with_meta("dup".into(), Some("idem-1".into()), None)
                .unwrap(),
            "idempotency survives restart"
        );

        let msg1 = q2.lease().expect("attempt 1");
        {
            let guard = msg1.0.lock().unwrap();
            assert_eq!(
                guard.item.as_ref().unwrap().traceparent.as_deref(),
                Some(tp)
            );
            assert_eq!(guard.item.as_ref().unwrap().attempts, 1);
        }
        // Drop without ack -> requeues
        drop(msg1);
        assert_eq!(q2.ready_len(), 1);
        assert_eq!(q2.dlq_len(), 0);

        let msg2 = q2.lease().expect("attempt 2");
        assert_eq!(msg2.0.lock().unwrap().item.as_ref().unwrap().attempts, 2);
        drop(msg2); // hits max_attempts=2 -> moves to persistent DLQ
        assert_eq!(q2.ready_len(), 0);
        assert_eq!(q2.dlq_len(), 1);
    }

    // Process 3: verify DLQ survived restart
    {
        let q3 = nokyma_queue::QueueCapHandle::open_durable(q_file.clone(), 2).unwrap();
        assert_eq!(q3.dlq_len(), 1);
    }

    let _ = fs::remove_dir_all(&dir);
}
