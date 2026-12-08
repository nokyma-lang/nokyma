from logger import format_log_line


def test_log_formatter() -> None:
    assert (
        format_log_line("INFO", 'user "ada"\nlogin', "auth_token", "eyJhbGciOi")
        == '{"level":"INFO","msg":"user \\"ada\\"\\nlogin","auth_token":"[REDACTED]"}'
    )
    assert format_log_line("WARN", "ok", "region", "eu-west") == '{"level":"WARN","msg":"ok","region":"eu-west"}'
