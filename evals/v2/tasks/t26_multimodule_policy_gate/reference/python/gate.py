from policy_rules import classify_origin


def evaluate_http_request(
    bind_host: str, has_auth_key: bool, origin: str, allowlist: list[str]
) -> str:
    if bind_host in ("0.0.0.0", "::") and not has_auth_key:
        return "BLOCK:PUBLIC_NO_AUTH"
    cls = classify_origin(origin, allowlist)
    if cls == "CLI":
        return "ALLOW:CLI"
    if cls == "ALLOWED":
        return f"ALLOW:CORS:{origin}"
    return "BLOCK:ORIGIN"
