def parse_kv_config(raw_text: str) -> str:
    seen: set[str] = set()
    for line_no, raw in enumerate(raw_text.split("\n"), start=1):
        trimmed = raw.strip()
        if not trimmed or trimmed.startswith("#"):
            continue
        eq = trimmed.find("=")
        if eq <= 0:
            return f"ERR:LINE:{line_no}:SYNTAX"
        key = trimmed[:eq].strip()
        if not key:
            return f"ERR:LINE:{line_no}:SYNTAX"
        if key in seen:
            return f"ERR:LINE:{line_no}:DUPLICATE:{key}"
        seen.add(key)
    return f"OK:{len(seen)}"
