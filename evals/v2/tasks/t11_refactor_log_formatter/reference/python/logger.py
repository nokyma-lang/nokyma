def _escape_json(s: str) -> str:
    return s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")


def _is_sensitive(key: str) -> bool:
    return "token" in key or "secret" in key or "password" in key


def format_log_line(level: str, message: str, secret_key: str, secret_val: str) -> str:
    safe_val = "[REDACTED]" if _is_sensitive(secret_key) else _escape_json(secret_val)
    return (
        f'{{"level":"{_escape_json(level)}","msg":"{_escape_json(message)}",'
        f'"{_escape_json(secret_key)}":"{safe_val}"}}'
    )
