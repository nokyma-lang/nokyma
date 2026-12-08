fn parse_part(s: &str) -> Option<u64> {
    if s.is_empty() || (s.len() > 1 && s.starts_with('0')) {
        return None;
    }
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok()
}

fn parse_ver(s: &str) -> Option<(u64, u64, u64)> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    Some((parse_part(parts[0])?, parse_part(parts[1])?, parse_part(parts[2])?))
}

pub fn compare_semver(a: &str, b: &str) -> String {
    let (Some(va), Some(vb)) = (parse_ver(a), parse_ver(b)) else {
        return "ERR:INVALID_SEMVER".to_string();
    };
    if va < vb {
        "LT".to_string()
    } else if va > vb {
        "GT".to_string()
    } else {
        "EQ".to_string()
    }
}
