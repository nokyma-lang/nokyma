use t23_sec_rbac_policy::authorize;

#[test]
fn t23_rbac() {
    assert_eq!(authorize("ADMIN", "pets:read,pets:write", "USER", "pets:read", 2000, 1000), "ALLOW");
    assert_eq!(authorize("ADMIN", "pets:read", "USER", "pets:read", 1000, 1000), "DENY:EXPIRED");
    assert_eq!(authorize("USER", "pets:write", "ADMIN", "pets:write", 2000, 1000), "DENY:ROLE");
    assert_eq!(authorize("ADMIN", "*", "ADMIN", "pets:write", 2000, 1000), "DENY:SCOPE");
}
