fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}

fn is_sensitive(key: &str) -> bool {
    key.contains("token") || key.contains("secret") || key.contains("password")
}

pub fn format_log_line(level: &str, message: &str, secret_key: &str, secret_val: &str) -> String {
    let safe_val = if is_sensitive(secret_key) {
        "[REDACTED]".to_string()
    } else {
        escape_json(secret_val)
    };
    format!(
        r#"{{"level":"{}","msg":"{}","{}":"{}"}}"#,
        escape_json(level),
        escape_json(message),
        escape_json(secret_key),
        safe_val
    )
}
