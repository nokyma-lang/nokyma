//! Fase 11.2 — Ciclo de Vida Cloud-Native Stateless-First (`std/context.nk`, `std/session.nk`)
//! combinando `AppContext`, `RequestContext`, `AuthPrincipal` y sesiones revocables externalizadas.

use std::fs;
use std::process::Command;

#[test]
fn test_app_context_request_context_auth_and_externalized_session_e2e() {
    let tmp = std::env::temp_dir().join("nokyma_p11_02_lifecycle.nk");
    let src = r#"
import "std/auth"
import "std/context"
import "std/session"

struct AppContext {
    jwt_secret: String,
    sessions: KvStore,
    clk: ClockCap
}

fn handle_admin_action(app: AppContext, ctx: RequestContext, bearer: String) -> String {
    let auth_res = auth_verify_hs256(app.jwt_secret, bearer, app.clk)
    return match auth_res {
        AuthResult::AuthErr(code) => auth_error_json_i18n(401, code, ctx.lang),
        AuthResult::AuthOk(p) => {
            if not auth_has_role(p, "ADMIN") {
                return auth_error_json_i18n(403, "FORBIDDEN", ctx.lang)
            }
            let authed_ctx = req_ctx_with_principal(ctx, p.sub, p.roles)
            return req_log(authed_ctx, "info", "admin_action_ok", map_new())
        }
    }
}

fn main() -> Int {
    let t0 = clock_fixed(1770000000000)
    let app = AppContext {
        jwt_secret: "prod_key_2026",
        sessions: kv_open(),
        clk: t0
    }
    session_put(app.sessions, "s1", "usr_root", 30000, app.clk)
    assert(session_get_sub(app.sessions, "s1", app.clk) == "usr_root", "session active")

    let tok_user = jwt_sign_hs256(app.jwt_secret, "usr_guest", "USER", "read", 300, app.clk)
    let ctx_de = req_ctx_new("tr-1", "de-DE,de;q=0.9", "DELETE", "/admin")
    let denied = handle_admin_action(app, ctx_de, "Bearer " + tok_user)
    assert(str_contains(denied, "Unzureichende Berechtigungen"), "DE 403 localized")

    let tok_admin = jwt_sign_hs256(app.jwt_secret, "usr_root", "ADMIN", "write", 300, app.clk)
    let ctx_en = req_ctx_new("tr-2", "en-US", "DELETE", "/admin")
    let ok_log = handle_admin_action(app, ctx_en, "Bearer " + tok_admin)
    assert(str_contains(ok_log, "tr-2") and str_contains(ok_log, "usr_root"), "correlated log")

    print("LIFECYCLE_OK")
    return 0
}
"#;
    fs::write(&tmp, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = fs::remove_file(&tmp);

    assert!(
        out.status.success(),
        "Lifecycle test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("LIFECYCLE_OK"));
}
