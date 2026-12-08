use std::collections::BTreeMap;
use t04_multifile_config::config::merge_and_validate;

#[test]
fn t04_valid_override() {
    let mut ov = BTreeMap::new();
    ov.insert("port".into(), "9090".into());
    ov.insert("jwt_secret".into(), "s3cr3t".into());
    assert_eq!(merge_and_validate(&ov, &["jwt_secret", "host"]), "OK:127.0.0.1:9090:prod");
}

#[test]
fn t04_invalid_cases() {
    let empty = BTreeMap::new();
    assert_eq!(merge_and_validate(&empty, &["jwt_secret"]), "ERR:MISSING:jwt_secret");
    let mut bad1 = BTreeMap::new();
    bad1.insert("port".into(), "70000".into());
    assert_eq!(merge_and_validate(&bad1, &["host"]), "ERR:INVALID_PORT");
    let mut bad2 = BTreeMap::new();
    bad2.insert("port".into(), "abc".into());
    assert_eq!(merge_and_validate(&bad2, &["host"]), "ERR:INVALID_PORT");
}
