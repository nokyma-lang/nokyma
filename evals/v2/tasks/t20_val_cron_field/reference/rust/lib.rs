use std::collections::BTreeSet;

fn parse_uint(s: &str) -> Option<i64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<i64>().ok()
}

pub fn expand_cron_field(expr: &str, min_val: i64, max_val: i64) -> Vec<i64> {
    if expr.trim().is_empty() || min_val > max_val {
        return Vec::new();
    }
    let mut vals = BTreeSet::new();
    for raw in expr.split(',') {
        let item = raw.trim();
        if item == "*" {
            for v in min_val..=max_val {
                vals.insert(v);
            }
        } else if let Some(rest) = item.strip_prefix("*/") {
            let Some(step) = parse_uint(rest) else { return Vec::new(); };
            if step <= 0 {
                return Vec::new();
            }
            let mut v = min_val;
            while v <= max_val {
                vals.insert(v);
                v += step;
            }
        } else if item.contains('-') {
            let parts: Vec<&str> = item.split('-').collect();
            if parts.len() != 2 {
                return Vec::new();
            }
            let (Some(a), Some(b)) = (parse_uint(parts[0]), parse_uint(parts[1])) else {
                return Vec::new();
            };
            if a < min_val || b > max_val || a > b {
                return Vec::new();
            }
            for v in a..=b {
                vals.insert(v);
            }
        } else {
            let Some(n) = parse_uint(item) else { return Vec::new(); };
            if n < min_val || n > max_val {
                return Vec::new();
            }
            vals.insert(n);
        }
    }
    vals.into_iter().collect()
}
