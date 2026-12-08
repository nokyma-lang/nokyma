fn parse_q_millis(raw: &str) -> i64 {
    match raw.trim().parse::<f64>() {
        Ok(v) if v > 0.0 => (v * 1000.0).round().min(1000.0) as i64,
        _ => 0,
    }
}

fn find_supported<'a>(tag: &str, supported: &'a [&'a str]) -> Option<&'a str> {
    if let Some(&m) = supported.iter().find(|&&s| s == tag) {
        return Some(m);
    }
    if let Some((primary, _)) = tag.split_once('-') {
        if let Some(&m) = supported.iter().find(|&&s| s == primary) {
            return Some(m);
        }
    }
    None
}

pub fn negotiate_locale(header: &str, supported: &[&str], default_locale: &str) -> String {
    if header.trim().is_empty() {
        return default_locale.to_string();
    }
    let mut best_loc = default_locale.to_string();
    let mut best_q = 0_i64;
    for raw_item in header.split(',') {
        let part = raw_item.trim();
        let (tag, q) = match part.split_once(';') {
            Some((t, r)) => {
                let r = r.trim();
                let q = if let Some(qv) = r.strip_prefix("q=") {
                    parse_q_millis(qv)
                } else {
                    1000
                };
                (t.trim(), q)
            }
            None => (part, 1000),
        };
        if q > best_q {
            if let Some(m) = find_supported(tag, supported) {
                best_q = q;
                best_loc = m.to_string();
            }
        }
    }
    best_loc
}
