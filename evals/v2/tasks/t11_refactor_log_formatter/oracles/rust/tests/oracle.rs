use t11_refactor_log_formatter::format_log_line;

#[test]
fn t11_log_formatter() {
    assert_eq!(
        format_log_line("INFO", "user \"ada\"\nlogin", "auth_token", "eyJhbGciOi"),
        r#"{"level":"INFO","msg":"user \"ada\"\nlogin","auth_token":"[REDACTED]"}"#
    );
    assert_eq!(
        format_log_line("WARN", "ok", "region", "eu-west"),
        r#"{"level":"WARN","msg":"ok","region":"eu-west"}"#
    );
}
