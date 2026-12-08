from rbac import authorize


def test_rbac() -> None:
    assert authorize("ADMIN", "pets:read,pets:write", "USER", "pets:read", 2000, 1000) == "ALLOW"
    assert authorize("ADMIN", "pets:read", "USER", "pets:read", 1000, 1000) == "DENY:EXPIRED"
    assert authorize("USER", "pets:write", "ADMIN", "pets:write", 2000, 1000) == "DENY:ROLE"
    assert authorize("ADMIN", "*", "ADMIN", "pets:write", 2000, 1000) == "DENY:SCOPE"
