mod common;

use common::{assert_parity_str, assert_runtime_err, make_temp_dir};
use std::fs;
use std::process::Command;

#[test]
fn test_configcap_jerarquia_default_stage_y_bloqueo_conflicto_tipos() {
    let cfg_dir = make_temp_dir("cfg_stages");
    fs::write(
        cfg_dir.join("default.json"),
        r#"{
            "app": {"name": "nokyma-svc", "workers": 4, "ratio": 0.75, "tls": false},
            "db": {"endpoint": "127.0.0.1:5432"}
        }"#,
    )
    .unwrap();
    fs::write(
        cfg_dir.join("staging.json"),
        r#"{
            "app": {"workers": 16, "tls": true},
            "db": {"endpoint": "pg-staging.internal:5432"}
        }"#,
    )
    .unwrap();
    // Stage corrupto donde `workers` (Number en default.json) fue escrito como String por error humano
    fs::write(
        cfg_dir.join("broken_prod.json"),
        r#"{
            "app": {"workers": "dieciseis"}
        }"#,
    )
    .unwrap();

    let dir_lit = cfg_dir.to_string_lossy().replace('\\', "/");

    let src_staging = format!(
        r#"
fn main() -> String {{
    let fs = fs_readonly(fs_sandbox("{}"))
    let env = env_sandbox(["NOKYMA_STAGE"])
    let cfg = config_load(fs, env, "staging")
    let name = config_str(cfg, "app.name")
    let w = config_int(cfg, "app.workers")
    let r = config_float(cfg, "app.ratio")
    let tls = config_bool(cfg, "app.tls")
    let ep = config_str(cfg, "db.endpoint")
    let has_missing = config_has(cfg, "db.password")
    return config_stage(cfg) + "|" + name + "|" + to_string(w) + "|" + to_string(r) + "|" + to_string(tls) + "|" + ep + "|secret=" + to_string(has_missing)
}}
"#,
        dir_lit
    );
    assert_parity_str(
        &src_staging,
        "staging|nokyma-svc|16|0.75|true|pg-staging.internal:5432|secret=false",
    );

    // Verificar detección automática de conflicto de tipos entre default.json y broken_prod.json
    let src_conflict = format!(
        r#"
fn main() -> String {{
    let fs = fs_readonly(fs_sandbox("{}"))
    let env = env_sandbox(["NOKYMA_STAGE"])
    let cfg = config_load(fs, env, "broken_prod")
    return config_stage(cfg)
}}
"#,
        dir_lit
    );
    assert_runtime_err(&src_conflict, "conflicto de tipo en 'app.workers'");

    // Bloquear intento de path traversal en nombre de stage
    let src_traversal = format!(
        r#"
fn main() -> String {{
    let fs = fs_readonly(fs_sandbox("{}"))
    let env = env_sandbox(["NOKYMA_STAGE"])
    let cfg = config_load(fs, env, "../secret")
    return config_stage(cfg)
}}
"#,
        dir_lit
    );
    assert_runtime_err(&src_traversal, "Violación ConfigCap");

    let _ = fs::remove_dir_all(&cfg_dir);
}

#[test]
fn test_cli_check_config_valida_stages_petshop_y_rechaza_errores() {
    let exe = env!("CARGO_BIN_EXE_nokymac");

    for stage in ["dev", "staging", "prod"] {
        let out = Command::new(exe)
            .args([
                "check-config",
                "--json",
                "tests/fixtures/pet_shop/config",
                stage,
            ])
            .output()
            .expect("ejecución check-config");
        assert!(
            out.status.success(),
            "check-config falló para stage {}: {}",
            stage,
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("\"ok\":true"));
    }

    let missing = Command::new(exe)
        .args([
            "check-config",
            "--json",
            "tests/fixtures/pet_shop/config",
            "inexistente",
        ])
        .output()
        .expect("ejecución check-config inexistente");
    assert!(!missing.status.success());
    let stderr_or_out = format!(
        "{}{}",
        String::from_utf8_lossy(&missing.stdout),
        String::from_utf8_lossy(&missing.stderr)
    );
    assert!(stderr_or_out.contains("\"ok\":false"));
}
