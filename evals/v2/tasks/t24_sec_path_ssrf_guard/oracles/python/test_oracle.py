from sec_guard import is_allowed_egress_host, is_safe_rel_path


def test_sec_guard() -> None:
    assert is_safe_rel_path("config/prod.json")
    assert not is_safe_rel_path("../etc/passwd")
    assert not is_safe_rel_path("/etc/passwd")
    allow = ["api.stripe.com", "169.254.169.254"]
    assert is_allowed_egress_host("api.stripe.com", allow)
    assert not is_allowed_egress_host("169.254.169.254", allow)
    assert not is_allowed_egress_host("evil.example", allow)
