pub fn classify_origin(origin: &str, allowlist: &[&str]) -> &'static str {
    if origin.is_empty() {
        return "CLI";
    }
    if origin == "*" {
        return "DENIED";
    }
    for &entry in allowlist {
        if entry != "*" && entry == origin {
            return "ALLOWED";
        }
    }
    "DENIED"
}
