use t14_err_semver_compare::compare_semver;

#[test]
fn t14_semver() {
    assert_eq!(compare_semver("1.2.10", "1.2.2"), "GT");
    assert_eq!(compare_semver("0.9.0", "1.0.0"), "LT");
    assert_eq!(compare_semver("1.1.0", "1.1.0"), "EQ");
    assert_eq!(compare_semver("01.2.3", "1.2.3"), "ERR:INVALID_SEMVER");
    assert_eq!(compare_semver("1.2", "1.2.0"), "ERR:INVALID_SEMVER");
}
