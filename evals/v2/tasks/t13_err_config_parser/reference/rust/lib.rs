use std::collections::BTreeSet;

pub fn parse_kv_config(raw_text: &str) -> String {
    let mut seen = BTreeSet::new();
    for (idx, raw) in raw_text.split('\n').enumerate() {
        let line_no = idx + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(eq) = trimmed.find('=') else {
            return format!("ERR:LINE:{}:SYNTAX", line_no);
        };
        if eq == 0 {
            return format!("ERR:LINE:{}:SYNTAX", line_no);
        }
        let key = trimmed[..eq].trim();
        if key.is_empty() {
            return format!("ERR:LINE:{}:SYNTAX", line_no);
        }
        if !seen.insert(key.to_string()) {
            return format!("ERR:LINE:{}:DUPLICATE:{}", line_no, key);
        }
    }
    format!("OK:{}", seen.len())
}
