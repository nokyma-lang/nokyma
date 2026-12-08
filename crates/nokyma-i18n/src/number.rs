//! Locale-aware number formatting and parsing (Standard3 & Indian grouping, HALF-EVEN rounding).

use crate::locale::{Grouping, Locale};

/// Applies locale digit grouping to an unsigned ASCII integer string.
pub(crate) fn group_int_digits(loc: &Locale, digits: &str) -> String {
    let len = digits.len();
    let min_digits_for_group = 3usize + usize::from(loc.min_grouping_digits);
    if len < min_digits_for_group {
        return digits.to_string();
    }
    let bytes = digits.as_bytes();
    let mut rev_chunks: Vec<&str> = Vec::new();
    match loc.grouping {
        Grouping::Standard3 => {
            let mut end = len;
            while end > 3 {
                rev_chunks.push(std::str::from_utf8(&bytes[end - 3..end]).unwrap_or_default());
                end -= 3;
            }
            rev_chunks.push(std::str::from_utf8(&bytes[..end]).unwrap_or_default());
        }
        Grouping::Indian => {
            rev_chunks.push(std::str::from_utf8(&bytes[len - 3..len]).unwrap_or_default());
            let mut end = len - 3;
            while end > 2 {
                rev_chunks.push(std::str::from_utf8(&bytes[end - 2..end]).unwrap_or_default());
                end -= 2;
            }
            if end > 0 {
                rev_chunks.push(std::str::from_utf8(&bytes[..end]).unwrap_or_default());
            }
        }
    }
    rev_chunks.reverse();
    rev_chunks.join(loc.group)
}

/// Formats a signed 64-bit integer using the locale's grouping rules.
///
/// ```rust
/// use nokyma_i18n::{locale::resolve_locale, number::format_int};
/// assert_eq!(format_int(resolve_locale("es-ES"), 1234), "1234");
/// assert_eq!(format_int(resolve_locale("es-ES"), 12345), "12.345");
/// assert_eq!(format_int(resolve_locale("en-IN"), 1234567), "12,34,567");
/// ```
pub fn format_int(loc: &Locale, n: i64) -> String {
    let neg = n < 0;
    let abs_str = (n as i128).abs().to_string();
    let grouped = group_int_digits(loc, &abs_str);
    if neg {
        format!("-{}", grouped)
    } else {
        grouped
    }
}

/// Rounds a non-negative plain decimal string (`int_digits`, `frac_digits`) to `max_frac`
/// decimal places using IEEE 754 **HALF-EVEN** (banker's rounding).
pub(crate) fn round_decimal_str_half_even(
    int_digits: &str,
    frac_digits: &str,
    max_frac: usize,
) -> (String, String) {
    if frac_digits.len() <= max_frac {
        return (int_digits.to_string(), frac_digits.to_string());
    }
    let mut digits: Vec<u8> = Vec::with_capacity(int_digits.len() + max_frac);
    for b in int_digits.bytes() {
        digits.push(b - b'0');
    }
    for b in frac_digits.bytes().take(max_frac) {
        digits.push(b - b'0');
    }
    let next_digit = frac_digits.as_bytes()[max_frac] - b'0';
    let rest_nonzero = frac_digits.as_bytes()[max_frac + 1..]
        .iter()
        .any(|&b| b != b'0');
    let last_is_odd = digits.last().copied().unwrap_or(0) % 2 == 1;
    let round_up = next_digit > 5 || (next_digit == 5 && (rest_nonzero || last_is_odd));

    if round_up {
        let mut carry = 1u8;
        for d in digits.iter_mut().rev() {
            let sum = *d + carry;
            if sum >= 10 {
                *d = sum - 10;
                carry = 1;
            } else {
                *d = sum;
                carry = 0;
                break;
            }
        }
        if carry > 0 {
            digits.insert(0, 1);
        }
    }

    let frac_start = digits.len().saturating_sub(max_frac);
    let new_int: String = if frac_start == 0 {
        "0".to_string()
    } else {
        digits[..frac_start]
            .iter()
            .map(|d| (b'0' + *d) as char)
            .collect()
    };
    let new_frac: String = digits[frac_start..]
        .iter()
        .map(|d| (b'0' + *d) as char)
        .collect();
    (new_int, new_frac)
}

/// Formats a floating-point number with locale separators and HALF-EVEN rounding on the shortest
/// exact decimal representation of `x`.
///
/// ```rust
/// use nokyma_i18n::{locale::resolve_locale, number::format_decimal};
/// assert_eq!(format_decimal(resolve_locale("en-IN"), 1234567.89, 2, 2), "12,34,567.89");
/// assert_eq!(format_decimal(resolve_locale("de-CH"), 1234.5, 2, 2), "1\u{2019}234.50");
/// ```
pub fn format_decimal(loc: &Locale, x: f64, min_frac: u8, max_frac: u8) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    let max_f = usize::from(max_frac.max(min_frac));
    let min_f = usize::from(min_frac);
    let neg = x.is_sign_negative() && x != 0.0;
    let abs_x = x.abs();
    // Shortest decimal representation via Display avoids binary float noise like 2.6749999999999998
    let raw = format!("{}", abs_x);
    let (int_s, frac_s) = match raw.split_once('.') {
        Some((a, b)) => (a, b),
        None => (raw.as_str(), ""),
    };
    let (r_int, mut r_frac) = round_decimal_str_half_even(int_s, frac_s, max_f);
    while r_frac.len() > min_f && r_frac.ends_with('0') {
        r_frac.pop();
    }
    while r_frac.len() < min_f {
        r_frac.push('0');
    }
    let grouped = group_int_digits(loc, &r_int);
    let body = if r_frac.is_empty() {
        grouped
    } else {
        format!("{}{}{}", grouped, loc.decimal, r_frac)
    };
    let is_zero = r_int.bytes().all(|b| b == b'0') && r_frac.bytes().all(|b| b == b'0');
    if neg && !is_zero {
        format!("-{}", body)
    } else {
        body
    }
}

/// Formats a ratio (`0.125` -> `12.5%`, `12,5\u{202f}%` in `fr-FR`, `12,5\u{a0}%` in `de-DE`).
pub fn format_percent(loc: &Locale, ratio: f64, max_frac: u8) -> String {
    let pct = format_decimal(loc, ratio * 100.0, 0, max_frac);
    format!("{}{}%", pct, loc.percent_space)
}

/// Parses a locale-formatted decimal string into `f64`.
pub fn parse_decimal(loc: &Locale, s: &str) -> Result<f64, String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err("empty decimal string".into());
    }
    let mut cleaned = trimmed
        .replace(loc.group, "")
        .replace(['\u{a0}', '\u{202f}', ' '], "");
    if loc.decimal != "." {
        cleaned = cleaned.replace(loc.decimal, ".");
    }
    cleaned
        .parse::<f64>()
        .map_err(|e| format!("invalid decimal '{}' for locale '{}': {}", s, loc.tag, e))
}
