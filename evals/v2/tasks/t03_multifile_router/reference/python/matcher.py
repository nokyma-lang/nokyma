def _strip_query(path: str) -> str:
    idx = path.find("?")
    return path[:idx] if idx >= 0 else path


def match_route(pattern: str, path: str) -> bool:
    clean = _strip_query(path)
    p_segs = pattern.split("/")
    s_segs = clean.split("/")
    if len(p_segs) != len(s_segs):
        return False
    for ps, ss in zip(p_segs, s_segs):
        if ps.startswith(":"):
            if not ss:
                return False
        elif ps != ss:
            return False
    return True


def extract_param(pattern: str, path: str, param_name: str) -> str:
    if not match_route(pattern, path):
        return ""
    clean = _strip_query(path)
    target = f":{param_name}"
    for ps, ss in zip(pattern.split("/"), clean.split("/")):
        if ps == target:
            return ss
    return ""
