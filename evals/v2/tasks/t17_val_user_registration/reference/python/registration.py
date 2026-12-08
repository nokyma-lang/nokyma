import re


def _valid_email(email: str) -> bool:
    if " " in email:
        return False
    parts = email.split("@")
    if len(parts) != 2:
        return False
    local, domain = parts
    if not local or not domain:
        return False
    return "." in domain and not domain.startswith(".") and not domain.endswith(".")


def validate_registration(username: str, email: str, age: int) -> list[str]:
    errs: list[str] = []
    u = username.strip()
    if len(u) < 3 or len(u) > 20:
        errs.append("USERNAME_LENGTH")
    if u and not re.fullmatch(r"[A-Za-z0-9_]+", u):
        errs.append("USERNAME_CHARS")
    if not _valid_email(email):
        errs.append("INVALID_EMAIL")
    if age < 13 or age > 120:
        errs.append("INVALID_AGE")
    return errs
