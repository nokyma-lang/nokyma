fn strip_query(path: &str) -> &str {
    match path.find('?') {
        Some(idx) => &path[..idx],
        None => path,
    }
}

pub fn match_route(pattern: &str, path: &str) -> bool {
    let clean = strip_query(path);
    let p_segs: Vec<&str> = pattern.split('/').collect();
    let s_segs: Vec<&str> = clean.split('/').collect();
    if p_segs.len() != s_segs.len() {
        return false;
    }
    for (ps, ss) in p_segs.iter().zip(s_segs.iter()) {
        if ps.starts_with(':') {
            if ss.is_empty() {
                return false;
            }
        } else if ps != ss {
            return false;
        }
    }
    true
}

pub fn extract_param(pattern: &str, path: &str, param_name: &str) -> String {
    if !match_route(pattern, path) {
        return String::new();
    }
    let clean = strip_query(path);
    let target = format!(":{}", param_name);
    for (ps, ss) in pattern.split('/').zip(clean.split('/')) {
        if ps == target {
            return ss.to_string();
        }
    }
    String::new()
}
