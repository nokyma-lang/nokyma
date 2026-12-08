def _parse_q_millis(raw: str) -> int:
    try:
        val = float(raw.strip())
    except ValueError:
        return 0
    if val <= 0.0:
        return 0
    return min(1000, round(val * 1000))


def _find_supported(tag: str, supported: list[str]) -> str:
    if tag in supported:
        return tag
    if "-" in tag:
        primary = tag.split("-", 1)[0]
        if primary in supported:
            return primary
    return ""


def negotiate_locale(header: str, supported: list[str], default_locale: str) -> str:
    if not header.strip():
        return default_locale
    best_loc = default_locale
    best_q = 0
    for raw_item in header.split(","):
        part = raw_item.strip()
        if ";" in part:
            tag_part, rest = part.split(";", 1)
            tag = tag_part.strip()
            rest = rest.strip()
            q = _parse_q_millis(rest[2:]) if rest.startswith("q=") else 1000
        else:
            tag = part
            q = 1000
        if q > best_q:
            matched = _find_supported(tag, supported)
            if matched:
                best_q = q
                best_loc = matched
    return best_loc
