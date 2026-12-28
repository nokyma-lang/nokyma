//! Phase 36b Hardening Tests:
//! - S1 (#207): Macaroons fail-closed unknown caveats + length-prefixed HMAC delimiter injection
//! - S6 (#208): Opaque SignCap (redacted Debug/to_string) + TTL-pruned replay + enriched envelope
//! - S4 (#209): Multi-process durable QueueCap concurrency (6 OS processes x 5 pushes = 30 messages)

use std::fs;
use std::process::Command;

fn nokymac_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nokymac")
}

#[test]
fn s4_durable_queue_six_concurrent_processes_zero_lost_messages() {
    let dir = std::env::temp_dir().join(format!(
        "nokyma_p36b_mp_queue_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let dir_str = dir.to_str().unwrap().replace('\\', "/");
    let check_nk = dir.join("check.nk");

    let check_src = format!(
        r#"
fn main() -> Int {{
    let fs = fs_sandbox("{dir}")
    let q = queue_open_durable(fs, "shared_queue.json", 3)
    let n = queue_len(q)
    print("READY_LEN=" + to_string(n))
    assert(n == 30, "expected exactly 30 messages from 6x5 concurrent processes, got " + to_string(n))
    let mut leased = 0
    while leased < 30 {{
        let lease = queue_lease(q)
        match lease {{
            QueueLease::QueueItem(msg) => {{
                let _body = queue_msg_body(msg)
                let _acked = queue_ack(msg)
            }},
            QueueLease::QueueEmpty => {{
                assert(false, "unexpected empty queue before 30 messages")
            }}
        }}
        leased = leased + 1
    }}
    assert(queue_len(q) == 0, "queue must be empty after acking all 30")
    return 0
}}
"#,
        dir = dir_str
    );
    fs::write(&check_nk, check_src).unwrap();

    // Spawn 6 concurrent OS processes simultaneously
    let mut children = Vec::new();
    for w in 0..6 {
        let worker_nk = dir.join(format!("worker_{}.nk", w));
        let worker_src = format!(
            r#"
fn main() -> Int {{
    let fs = fs_sandbox("{dir}")
    let q = queue_open_durable(fs, "shared_queue.json", 3)
    let mut i = 0
    while i < 5 {{
        let key = "idem-w{w}-" + to_string(i)
        let body = "payload-w{w}-" + to_string(i)
        let pushed = queue_push_idempotent(q, body, key, "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01")
        assert(pushed, "unique key must be accepted")
        i = i + 1
    }}
    let dup = queue_push_idempotent(q, "dup", "idem-w{w}-0", "")
    assert(not dup, "duplicate key must be rejected")
    return 0
}}
"#,
            dir = dir_str,
            w = w
        );
        fs::write(&worker_nk, worker_src).unwrap();
        let child = Command::new(nokymac_bin())
            .arg("run")
            .arg(&worker_nk)
            .spawn()
            .expect("spawn worker");
        children.push(child);
    }

    for (idx, mut child) in children.into_iter().enumerate() {
        let status = child.wait().expect("wait worker");
        assert!(status.success(), "worker {} failed: {:?}", idx, status);
    }

    // Verify all 30 messages survived and can be leased & acked cleanly
    let out = Command::new(nokymac_bin())
        .arg("run")
        .arg(&check_nk)
        .output()
        .expect("run checker");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "checker failed.\nstdout: {}\nstderr: {}",
        stdout,
        stderr
    );
    assert!(
        stdout.contains("READY_LEN=30"),
        "expected READY_LEN=30, got:\n{}",
        stdout
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn s1_s6_sign_cap_redaction_and_macaroon_adversarial() {
    let dir = std::env::temp_dir().join(format!(
        "nokyma_p36b_s1_s6_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let script = dir.join("s1_s6_test.nk");
    let src = r#"
import "std/a2a.nk"

fn main() -> Int {
    let secret_seed = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20"
    let signer = sign_cap_from_seed(secret_seed)
    let printed = to_string(signer)
    assert(not str_contains(printed, "01020304"), "SignCap must never leak private seed in to_string")
    assert(str_contains(printed, "redacted"), "SignCap must print redacted marker")

    let root = "root-secret-key-for-adversarial-macaroons"
    let tok = a2a_mint_macaroon(root, "m-adv", "https://svc.local")

    // Adversarial: pipe and colon delimiter injection in caveat values
    let t1 = a2a_attenuate(tok, "path_prefix", "/a|1:b=c")
    let mut forged_cavs: List[CapabilityCaveat] = []
    forged_cavs.push(CapabilityCaveat { kind: "path_prefix|/a", value: "1:b=c" })
    let forged = MacaroonToken { id: t1.id, location: t1.location, caveats: forged_cavs, signature: t1.signature }
    let r = a2a_verify_macaroon(root, forged, "svc.local", "GET", "/admin", "NetCap", 1000)
    let blocked = match r {
        Result::Ok(_) => false,
        Result::Err(e) => e == "invalid_macaroon_signature"
    }
    assert(blocked, "pipe/colon delimiter injection must fail signature verification")

    // Adversarial: invalid exp_ms string must fail closed
    let bad_exp = a2a_attenuate(tok, "exp_ms", "not-a-timestamp")
    let r_exp = a2a_verify_macaroon(root, bad_exp, "svc.local", "GET", "/pets", "NetCap", 1000)
    let exp_blocked = match r_exp {
        Result::Ok(_) => false,
        Result::Err(e) => str_starts_with(e, "invalid_caveat_exp_ms")
    }
    assert(exp_blocked, "non-numeric exp_ms caveat must fail closed")
    return 0
}
"#;
    fs::write(&script, src).unwrap();

    let out = Command::new(nokymac_bin())
        .arg("run")
        .arg(&script)
        .output()
        .expect("run s1_s6_test");
    assert!(
        out.status.success(),
        "s1_s6_test failed.\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let _ = fs::remove_dir_all(&dir);
}
