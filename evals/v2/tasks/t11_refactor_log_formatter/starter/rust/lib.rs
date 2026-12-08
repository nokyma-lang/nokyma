pub fn format_log_line(level: &str, message: &str, secret_key: &str, secret_val: &str) -> String {
    format!(r#"{{"level":"{}","msg":"{}","{}":"{}"}}"#, level, message, secret_key, secret_val)
}
