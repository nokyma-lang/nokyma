def _csv_contains(csv: str, target: str) -> bool:
    if not csv.strip() or not target:
        return False
    return any(item.strip() == target for item in csv.split(","))


def _has_effective_role(roles_csv: str, required_role: str) -> bool:
    if _csv_contains(roles_csv, required_role):
        return True
    if required_role in ("USER", "AUDITOR") and _csv_contains(roles_csv, "ADMIN"):
        return True
    return False


def authorize(
    roles_csv: str,
    scopes_csv: str,
    required_role: str,
    required_scope: str,
    exp_epoch_ms: int,
    now_epoch_ms: int,
) -> str:
    if now_epoch_ms >= exp_epoch_ms:
        return "DENY:EXPIRED"
    if not _has_effective_role(roles_csv, required_role):
        return "DENY:ROLE"
    if not _csv_contains(scopes_csv, required_scope):
        return "DENY:SCOPE"
    return "ALLOW"
