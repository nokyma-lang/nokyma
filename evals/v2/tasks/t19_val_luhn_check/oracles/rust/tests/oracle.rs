use t19_val_luhn_check::is_valid_luhn;

#[test]
fn t19_luhn() {
    assert!(is_valid_luhn("7992-7398-713"));
    assert!(!is_valid_luhn("7992-7398-714"));
    assert!(!is_valid_luhn("7992-7398-71a"));
    assert!(!is_valid_luhn("0"));
}
