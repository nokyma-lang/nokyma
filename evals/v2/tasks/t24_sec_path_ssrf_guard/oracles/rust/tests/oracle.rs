use t24_sec_path_ssrf_guard::{is_allowed_egress_host, is_safe_rel_path};

#[test]
fn t24_guard() {
    assert!(is_safe_rel_path("config/prod.json"));
    assert!(!is_safe_rel_path("../etc/passwd"));
    assert!(!is_safe_rel_path("/etc/passwd"));
    let allow = ["api.stripe.com", "169.254.169.254"];
    assert!(is_allowed_egress_host("api.stripe.com", &allow));
    assert!(!is_allowed_egress_host("169.254.169.254", &allow));
    assert!(!is_allowed_egress_host("evil.example", &allow));
}
