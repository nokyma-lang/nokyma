//! Fase 11.1 — Autenticación y Autorización Empresarial (JWT HS256 + Ed25519 EdDSA,
//! PBKDF2-HMAC-SHA256, RBAC/ABAC explícito sin ThreadLocal e i18n 401/403 en 8 idiomas).

use nokyma_sec::{bytes_to_hex, ed25519_public_from_seed};
use std::fs;
use std::process::Command;

#[test]
fn test_eddsa_jwt_and_rbac_with_import_std_auth() {
    let seed = [0x42u8; 32];
    let pk = ed25519_public_from_seed(&seed);
    let seed_hex = bytes_to_hex(&seed);
    let pk_hex = bytes_to_hex(&pk);

    let tmp = std::env::temp_dir().join("nokyma_p11_01_auth_eddsa.nk");
    let src = format!(
        r#"
import "std/auth"

fn main() -> Int {{
    let clk = clock_fixed(1770000000000)
    let tok = jwt_sign_eddsa("{seed_hex}", "svc_billing", "BILLING,ADMIN", "invoices:issue", 300, clk)

    let res = auth_verify_eddsa("{pk_hex}", "Bearer " + tok, clk)
    match res {{
        AuthResult::AuthOk(p) => {{
            assert(auth_has_role(p, "BILLING"), "has BILLING")
            assert(auth_has_scope(p, "invoices:issue"), "has scope")
            return 0
        }},
        AuthResult::AuthErr(e) => {{
            assert(false, "unexpected auth err: " + e)
            return 1
        }}
    }}
    return 0
}}
"#,
        seed_hex = seed_hex,
        pk_hex = pk_hex
    );
    fs::write(&tmp, src).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = fs::remove_file(&tmp);

    assert!(
        out.status.success(),
        "EdDSA JWT test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
