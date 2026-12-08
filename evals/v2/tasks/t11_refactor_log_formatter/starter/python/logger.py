def format_log_line(level: str, message: str, secret_key: str, secret_val: str) -> str:
    return f'{{"level":"{level}","msg":"{message}","{secret_key}":"{secret_val}"}}'
