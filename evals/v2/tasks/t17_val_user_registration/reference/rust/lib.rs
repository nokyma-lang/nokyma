fn valid_email(email: &str) -> bool {
    if email.contains(' ') {
        return false;
    }
    let parts: Vec<&str> = email.split('@').collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
        return false;
    }
    let domain = parts[1];
    domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

pub fn validate_registration(username: &str, email: &str, age: i64) -> Vec<String> {
    let mut errs = Vec::new();
    let u = username.trim();
    if u.len() < 3 || u.len() > 20 {
        errs.push("USERNAME_LENGTH".to_string());
    }
    if !u.is_empty() && !u.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        errs.push("USERNAME_CHARS".to_string());
    }
    if !valid_email(email) {
        errs.push("INVALID_EMAIL".to_string());
    }
    if !(13..=120).contains(&age) {
        errs.push("INVALID_AGE".to_string());
    }
    errs
}
