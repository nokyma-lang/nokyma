from defaults import default_config


def merge_and_validate(overrides: dict[str, str], required_keys: list[str]) -> str:
    cfg = default_config()
    cfg.update(overrides)
    for rk in required_keys:
        if not cfg.get(rk, "").strip():
            return f"ERR:MISSING:{rk}"
    port_str = cfg.get("port", "").strip()
    if not port_str.isdigit():
        return "ERR:INVALID_PORT"
    port = int(port_str)
    if port < 1 or port > 65535:
        return "ERR:INVALID_PORT"
    return f"OK:{cfg.get('host', '')}:{port_str}:{cfg.get('stage', '')}"
