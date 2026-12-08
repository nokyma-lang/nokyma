def is_safe_rel_path(rel_path: str) -> bool:
    if not rel_path.strip():
        return False
    if rel_path.startswith("/") or "\\" in rel_path:
        return False
    return ".." not in rel_path.split("/")


def _is_forbidden_host(host: str) -> bool:
    if host in ("", "localhost", "127.0.0.1", "::1", "0.0.0.0"):
        return True
    return host.startswith("169.254.") or host.startswith("10.")


def is_allowed_egress_host(host: str, allowlist: list[str]) -> bool:
    h = host.strip()
    if _is_forbidden_host(h):
        return False
    return h in allowlist
