def classify_origin(origin: str, allowlist: list[str]) -> str:
    if origin == "":
        return "CLI"
    if origin == "*":
        return "DENIED"
    for entry in allowlist:
        if entry != "*" and entry == origin:
            return "ALLOWED"
    return "DENIED"
