use crate::matcher::{extract_param, match_route};

pub fn parse_query_value(path: &str, key: &str) -> String {
    let Some(idx) = path.find('?') else {
        return String::new();
    };
    for pair in path[idx + 1..].split('&') {
        if let Some(eq) = pair.find('=') {
            if eq > 0 && &pair[..eq] == key {
                return pair[eq + 1..].to_string();
            }
        }
    }
    String::new()
}

pub fn resolve_pet_request(path: &str) -> String {
    if !match_route("/pets/:id", path) {
        return "not_found".to_string();
    }
    let id = extract_param("/pets/:id", path, "id");
    let q_lang = parse_query_value(path, "lang");
    let lang = if q_lang.is_empty() { "en".to_string() } else { q_lang };
    format!("pet:{}:{}", id, lang)
}
