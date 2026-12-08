use t17_val_user_registration::validate_registration;

#[test]
fn t17_registration() {
    assert!(validate_registration("ada_99", "ada@example.com", 32).is_empty());
    assert_eq!(
        validate_registration("a!", "bad-email", 9),
        vec!["USERNAME_LENGTH", "USERNAME_CHARS", "INVALID_EMAIL", "INVALID_AGE"]
    );
}
