//! Fase 28 (#114) — Diagnósticos accionables de runtime y drivers (`NK2501`–`NK2509`),
//! categoría semántica, ayuda en 8 idiomas, CLI `--json`/humano, MCP y redacción de secretos.

use nokymac::i18n::{self, Lang};
use std::process::Command;

#[test]
fn nk25xx_codes_exist_in_all_8_catalogs_with_help() {
    let langs = [
        Lang::En,
        Lang::Es,
        Lang::Fr,
        Lang::De,
        Lang::Pt,
        Lang::It,
        Lang::Ja,
        Lang::Zh,
    ];
    for code in [
        "NK2501", "NK2502", "NK2503", "NK2504", "NK2505", "NK2506", "NK2507", "NK2508", "NK2509",
    ] {
        for lang in langs {
            assert!(
                i18n::title(code, lang).is_some(),
                "missing title for {code} in {:?}",
                lang
            );
            let h = i18n::help(code, &["ctx".into()], lang);
            assert!(
                h.as_deref().is_some_and(|s| !s.trim().is_empty()),
                "missing help for {code} in {:?}",
                lang
            );
        }
    }
}

#[test]
fn uncoded_driver_and_task_errors_classify_with_category_and_redact_secrets() {
    let cases = [
        (
            "pg_exec: read timeout waiting for response",
            "NK2501",
            "driver_infra",
        ),
        (
            "mongo_connect: error conectando a mongodb://admin:SuperPw123@db:27017/app: connection refused",
            "NK2502",
            "driver_infra",
        ),
        (
            "PostgreSQL 28P01 password=hunter2 authentication failed",
            "NK2503",
            "driver_infra",
        ),
        (
            "fs_write_text: read-only filesystem",
            "NK2504",
            "capability_denied",
        ),
        (
            "fs_read_text: no such file or directory",
            "NK2505",
            "driver_infra",
        ),
        (
            "http_get: URL HTTP inválida (debe iniciar con http://)",
            "NK2506",
            "driver_infra",
        ),
        (
            "pg_commit: COMMIT did not confirm Idle (ambiguous)",
            "NK2507",
            "driver_infra",
        ),
        (
            "fs_write_text: storage full limit exceeded",
            "NK2508",
            "driver_infra",
        ),
        (
            "task cancelled by parent CancellationToken",
            "NK2509",
            "task_abort",
        ),
    ];

    for (raw, expected_code, expected_cat) in cases {
        let loc_en = i18n::localize_runtime_error(raw, Lang::En);
        let loc_es = i18n::localize_runtime_error(raw, Lang::Es);
        assert_eq!(loc_en.code, expected_code, "raw: {raw}");
        assert_eq!(loc_en.category, expected_cat, "raw: {raw}");
        assert_eq!(loc_es.code, expected_code, "raw: {raw}");
        assert!(loc_en.help.is_some() && loc_es.help.is_some());
        assert!(
            !loc_en.message.contains("SuperPw123"),
            "leaked: {}",
            loc_en.message
        );
        assert!(
            !loc_en.message.contains("hunter2"),
            "leaked: {}",
            loc_en.message
        );
        assert!(
            !loc_es.message.contains("SuperPw123"),
            "leaked: {}",
            loc_es.message
        );
        assert!(
            !loc_es.message.contains("hunter2"),
            "leaked: {}",
            loc_es.message
        );
    }

    let bearer = i18n::localize_runtime_error(
        "http_get: Authorization: Bearer eyJhbGci.SECRET_TOKEN.SIG failed connection refused",
        Lang::En,
    );
    assert!(
        !bearer.message.contains("SECRET_TOKEN"),
        "{}",
        bearer.message
    );
    assert!(
        !bearer.message_en.contains("SECRET_TOKEN"),
        "{}",
        bearer.message_en
    );
}

#[test]
fn cli_human_and_json_runtime_errors_include_code_category_help_and_redact() {
    let tmp = std::env::temp_dir().join(format!("nokyma_p28_04_{}.nk", std::process::id()));
    let src = r#"
fn main(fs: FsCap) -> Int {
    let _ = fs_read_text(fs, "secret_token=ULTRA_SECRET_XYZ")
    return 0
}
"#;
    std::fs::write(&tmp, src).unwrap();

    let json_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "run",
            "--allow-fs",
            "/tmp",
            "--json",
            "--lang",
            "en",
            tmp.to_str().unwrap(),
        ])
        .output()
        .expect("run --json");
    assert!(!json_out.status.success());
    let stdout = String::from_utf8_lossy(&json_out.stdout);
    assert!(
        stdout.contains("\"category\""),
        "missing category: {stdout}"
    );
    assert!(stdout.contains("\"help\""), "missing help: {stdout}");
    assert!(
        !stdout.contains("ULTRA_SECRET_XYZ"),
        "secret leaked: {stdout}"
    );

    let human_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "run",
            "--allow-fs",
            "/tmp",
            "--lang",
            "es",
            tmp.to_str().unwrap(),
        ])
        .output()
        .expect("run human");
    assert!(!human_out.status.success());
    let stderr = String::from_utf8_lossy(&human_out.stderr);
    assert!(
        stderr.contains("[NK"),
        "missing NK code in human stderr: {stderr}"
    );
    assert!(
        stderr.contains("help:"),
        "missing help line in human stderr: {stderr}"
    );
    assert!(
        !stderr.contains("ULTRA_SECRET_XYZ"),
        "secret leaked: {stderr}"
    );

    let _ = std::fs::remove_file(&tmp);
}
