//! CLDR cardinal plural rules with decimal operand precision (`i`, `v`, `f`, `t`).

/// CLDR plural categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl PluralCategory {
    /// Canonical lowercase CLDR name (`"zero"`, `"one"`, `"two"`, `"few"`, `"many"`, `"other"`).
    pub fn as_str(self) -> &'static str {
        match self {
            PluralCategory::Zero => "zero",
            PluralCategory::One => "one",
            PluralCategory::Two => "two",
            PluralCategory::Few => "few",
            PluralCategory::Many => "many",
            PluralCategory::Other => "other",
        }
    }
}

struct Operands {
    i: u64,
    v: usize,
    f: u64,
    n: f64,
}

fn parse_operands(n_str: &str) -> Operands {
    let s = n_str.trim().trim_start_matches(['+', '-']);
    let n = s.parse::<f64>().unwrap_or(0.0).abs();
    let (int_part, frac_part) = match s.split_once('.') {
        Some((a, b)) => (a, b),
        None => (s, ""),
    };
    let i = int_part.parse::<u64>().unwrap_or(0);
    let v = frac_part.len();
    let f = if v == 0 {
        0
    } else {
        frac_part.parse::<u64>().unwrap_or(0)
    };
    Operands { i, v, f, n }
}

/// Evaluates CLDR cardinal plural category from a decimal string so `"1"` and `"1.0"` are
/// distinguished accurately.
///
/// ```rust
/// use nokyma_i18n::plural::{plural_category, PluralCategory};
/// assert_eq!(plural_category("en", "1"), PluralCategory::One);
/// assert_eq!(plural_category("en", "1.0"), PluralCategory::Other);
/// assert_eq!(plural_category("fr", "1.5"), PluralCategory::One);
/// assert_eq!(plural_category("ru", "22"), PluralCategory::Few);
/// ```
pub fn plural_category(lang: &str, n_str: &str) -> PluralCategory {
    let norm = lang.trim().replace('_', "-").to_ascii_lowercase();
    let base = norm.split('-').next().unwrap_or("en");
    let op = parse_operands(n_str);

    match base {
        "en" | "de" => {
            if op.i == 1 && op.v == 0 {
                PluralCategory::One
            } else {
                PluralCategory::Other
            }
        }
        "es" => {
            if op.n == 1.0 && op.v == 0 {
                PluralCategory::One
            } else if op.i != 0 && op.i.is_multiple_of(1_000_000) && op.v == 0 {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "fr" => {
            if op.i == 0 || op.i == 1 {
                PluralCategory::One
            } else if op.i != 0 && op.i.is_multiple_of(1_000_000) && op.v == 0 {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "pt" => {
            if norm == "pt-pt" {
                if op.i == 1 && op.v == 0 {
                    PluralCategory::One
                } else if op.i != 0 && op.i.is_multiple_of(1_000_000) && op.v == 0 {
                    PluralCategory::Many
                } else {
                    PluralCategory::Other
                }
            } else if op.i == 0 || op.i == 1 {
                PluralCategory::One
            } else if op.i != 0 && op.i.is_multiple_of(1_000_000) && op.v == 0 {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "it" => {
            if op.i == 1 && op.v == 0 {
                PluralCategory::One
            } else if op.i != 0 && op.i.is_multiple_of(1_000_000) && op.v == 0 {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "ja" | "zh" => PluralCategory::Other,
        "ru" => {
            if op.v == 0 {
                let m10 = op.i % 10;
                let m100 = op.i % 100;
                if m10 == 1 && m100 != 11 {
                    PluralCategory::One
                } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                    PluralCategory::Few
                } else {
                    PluralCategory::Many
                }
            } else {
                PluralCategory::Other
            }
        }
        "pl" => {
            if op.v == 0 {
                let m10 = op.i % 10;
                let m100 = op.i % 100;
                if op.i == 1 {
                    PluralCategory::One
                } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                    PluralCategory::Few
                } else {
                    PluralCategory::Many
                }
            } else {
                PluralCategory::Other
            }
        }
        "ar" => {
            let m100 = op.i % 100;
            if op.v == 0 && op.i == 0 {
                PluralCategory::Zero
            } else if op.v == 0 && op.i == 1 {
                PluralCategory::One
            } else if op.v == 0 && op.i == 2 {
                PluralCategory::Two
            } else if op.v == 0 && (3..=10).contains(&m100) {
                PluralCategory::Few
            } else if op.v == 0 && (11..=99).contains(&m100) {
                PluralCategory::Many
            } else {
                let _ = op.f;
                PluralCategory::Other
            }
        }
        _ => {
            if op.i == 1 && op.v == 0 {
                PluralCategory::One
            } else {
                PluralCategory::Other
            }
        }
    }
}

/// Convenience helper for integer cardinal quantities.
pub fn plural_category_int(lang: &str, n: i64) -> PluralCategory {
    plural_category(lang, &n.to_string())
}
