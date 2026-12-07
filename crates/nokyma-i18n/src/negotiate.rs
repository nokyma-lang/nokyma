//! HTTP `Accept-Language` parser (RFC 9110) and language lookup negotiation (RFC 4647).

/// Parses an `Accept-Language` header into `(tag, q)` pairs sorted by `q` descending
/// (preserving original order on ties). Drops `q=0` entries and tolerates malformed tokens.
///
/// ```rust
/// use nokyma_i18n::negotiate::parse_accept_language;
/// let list = parse_accept_language("fr-CA;q=0.9, en;q=0.8, de;q=0");
/// assert_eq!(list.len(), 2);
/// assert_eq!(list[0].0, "fr-CA");
/// ```
pub fn parse_accept_language(header: &str) -> Vec<(String, f32)> {
    let mut items: Vec<(usize, String, f32)> = Vec::new();
    for (idx, part) in header.split(',').enumerate() {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut segs = trimmed.split(';');
        let tag = segs.next().unwrap_or("").trim().replace('_', "-");
        if tag.is_empty()
            || !tag
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '*')
        {
            continue;
        }
        let mut q = 1.0f32;
        for param in segs {
            let p = param.trim();
            if let Some(val) = p.strip_prefix("q=").or_else(|| p.strip_prefix("Q=")) {
                if let Ok(parsed) = val.trim().parse::<f32>() {
                    if parsed.is_finite() {
                        q = parsed.clamp(0.0, 1.0);
                    }
                }
            }
        }
        if q > 0.0 {
            items.push((idx, tag, q));
        }
    }
    items.sort_by(|a, b| {
        b.2.partial_cmp(&a.2)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    items.into_iter().map(|(_, t, q)| (t, q)).collect()
}

/// Negotiates the best available language tag for an `Accept-Language` header (RFC 4647 Lookup).
///
/// ```rust
/// use nokyma_i18n::negotiate::negotiate_language;
/// assert_eq!(
///     negotiate_language("fr-CA;q=0.9, en;q=0.8", &["en", "fr", "es"], "en"),
///     "fr"
/// );
/// ```
pub fn negotiate_language(header: &str, available: &[&str], default: &str) -> String {
    let parsed = parse_accept_language(header);
    for (req, _q) in parsed {
        if req == "*" {
            return default.to_string();
        }
        // 1. Exact case-insensitive match
        if let Some(found) = available.iter().find(|a| a.eq_ignore_ascii_case(&req)) {
            return (*found).to_string();
        }
        // 2. Prefix truncation (RFC 4647 Lookup: fr-CA -> fr)
        let mut prefix = req.as_str();
        while let Some(pos) = prefix.rfind('-') {
            prefix = &prefix[..pos];
            if let Some(found) = available.iter().find(|a| a.eq_ignore_ascii_case(prefix)) {
                return (*found).to_string();
            }
        }
        // 3. Base language matching a regional available tag (e.g. "es" -> "es-ES")
        let req_base = req.split('-').next().unwrap_or("");
        if let Some(found) = available.iter().find(|a| {
            a.split('-')
                .next()
                .map(|b| b.eq_ignore_ascii_case(req_base))
                .unwrap_or(false)
        }) {
            return (*found).to_string();
        }
    }
    default.to_string()
}
