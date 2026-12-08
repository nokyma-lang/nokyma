//! Unicode-aware text helpers: locale casing, diacritic folding, collation, and safe truncation.

use std::cmp::Ordering;

/// Counts Unicode scalar values (`char`s) in `s`.
pub fn char_count(s: &str) -> usize {
    s.chars().count()
}

/// Locale-aware uppercase conversion (handles Turkish/Azeri `i` -> `İ`).
///
/// ```rust
/// use nokyma_i18n::text::upper;
/// assert_eq!(upper("tr", "istanbul"), "İSTANBUL");
/// assert_eq!(upper("en", "istanbul"), "ISTANBUL");
/// ```
pub fn upper(lang: &str, s: &str) -> String {
    let base = lang
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if base == "tr" || base == "az" {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            if ch == 'i' {
                out.push('İ');
            } else {
                for u in ch.to_uppercase() {
                    out.push(u);
                }
            }
        }
        out
    } else {
        s.to_uppercase()
    }
}

/// Locale-aware lowercase conversion (handles Turkish/Azeri `I` -> `ı` and `İ` -> `i`).
pub fn lower(lang: &str, s: &str) -> String {
    let base = lang
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if base == "tr" || base == "az" {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                'I' => out.push('ı'),
                'İ' => out.push('i'),
                _ => {
                    for l in ch.to_lowercase() {
                        out.push(l);
                    }
                }
            }
        }
        out
    } else {
        s.to_lowercase()
    }
}

/// Strips combining diacritical marks and maps common Latin accented characters to ASCII bases.
///
/// ```rust
/// use nokyma_i18n::text::fold_diacritics;
/// assert_eq!(fold_diacritics("Niño, Straße, œuvre"), "Nino, Strasse, oeuvre");
/// ```
pub fn fold_diacritics(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ('\u{0300}'..='\u{036F}').contains(&ch) {
            continue;
        }
        match ch {
            'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' | 'Ā' => out.push('A'),
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' => out.push('a'),
            'É' | 'È' | 'Ê' | 'Ë' | 'Ē' => out.push('E'),
            'é' | 'è' | 'ê' | 'ë' | 'ē' => out.push('e'),
            'Í' | 'Ì' | 'Î' | 'Ï' | 'Ī' => out.push('I'),
            'í' | 'ì' | 'î' | 'ï' | 'ī' => out.push('i'),
            'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' | 'Ø' | 'Ō' => out.push('O'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ō' => out.push('o'),
            'Ú' | 'Ù' | 'Û' | 'Ü' | 'Ū' => out.push('U'),
            'ú' | 'ù' | 'û' | 'ü' | 'ū' => out.push('u'),
            'Ñ' => out.push('N'),
            'ñ' => out.push('n'),
            'Ç' => out.push('C'),
            'ç' => out.push('c'),
            'Ý' | 'Ÿ' => out.push('Y'),
            'ý' | 'ÿ' => out.push('y'),
            'ß' => out.push_str("ss"),
            'Æ' => out.push_str("AE"),
            'æ' => out.push_str("ae"),
            'Œ' => out.push_str("OE"),
            'œ' => out.push_str("oe"),
            'Ł' => out.push('L'),
            'ł' => out.push('l'),
            'Ž' => out.push('Z'),
            'ž' => out.push('z'),
            'Š' => out.push('S'),
            'š' => out.push('s'),
            'Č' => out.push('C'),
            'č' => out.push('c'),
            other => out.push(other),
        }
    }
    out
}

fn spanish_primary_key(s: &str) -> Vec<u32> {
    let mut key = Vec::with_capacity(s.len());
    for ch in s.chars() {
        if ('\u{0300}'..='\u{036F}').contains(&ch) {
            continue;
        }
        if ch == 'ñ' || ch == 'Ñ' {
            // Sorts strictly after 'n' (110) and before 'o' (111) by doubling scale
            key.push(('n' as u32) * 2 + 1);
        } else {
            let folded = fold_diacritics(&ch.to_string()).to_lowercase();
            for fc in folded.chars() {
                key.push((fc as u32) * 2);
            }
        }
    }
    key
}

/// Locale-aware deterministic string comparison.
///
/// Primary level is case- and accent-insensitive, except Spanish treats `ñ` as a distinct letter
/// sorting after `n` and before `o`. Ties break deterministically by original codepoints.
pub fn collate_cmp(lang: &str, a: &str, b: &str) -> Ordering {
    let base = lang
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let ord = if base == "es" {
        spanish_primary_key(a).cmp(&spanish_primary_key(b))
    } else {
        fold_diacritics(a)
            .to_lowercase()
            .cmp(&fold_diacritics(b).to_lowercase())
    };
    ord.then_with(|| a.cmp(b))
}

/// Truncates `s` to at most `max_chars` Unicode scalar values, appending `"…"` if truncated.
pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
