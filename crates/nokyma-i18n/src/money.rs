//! Exact ISO 4217 decimal money arithmetic (minor-unit integers, never `f64`).

use crate::locale::{CurrencyPosition, Locale};
use crate::number::group_int_digits;
use crate::plural::{PluralCategory, plural_category};
use std::cmp::Ordering;

/// Static ISO 4217 currency descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Currency {
    pub code: &'static str,
    pub minor_digits: u8,
    pub default_symbol: &'static str,
    pub narrow_symbol: &'static str,
}

pub static CURRENCIES: &[Currency] = &[
    Currency {
        code: "USD",
        minor_digits: 2,
        default_symbol: "US$",
        narrow_symbol: "$",
    },
    Currency {
        code: "EUR",
        minor_digits: 2,
        default_symbol: "€",
        narrow_symbol: "€",
    },
    Currency {
        code: "GBP",
        minor_digits: 2,
        default_symbol: "£",
        narrow_symbol: "£",
    },
    Currency {
        code: "JPY",
        minor_digits: 0,
        default_symbol: "¥",
        narrow_symbol: "¥",
    },
    Currency {
        code: "CNY",
        minor_digits: 2,
        default_symbol: "CN¥",
        narrow_symbol: "¥",
    },
    Currency {
        code: "MXN",
        minor_digits: 2,
        default_symbol: "MX$",
        narrow_symbol: "$",
    },
    Currency {
        code: "BRL",
        minor_digits: 2,
        default_symbol: "R$",
        narrow_symbol: "R$",
    },
    Currency {
        code: "CHF",
        minor_digits: 2,
        default_symbol: "CHF",
        narrow_symbol: "CHF",
    },
    Currency {
        code: "INR",
        minor_digits: 2,
        default_symbol: "₹",
        narrow_symbol: "₹",
    },
    Currency {
        code: "CAD",
        minor_digits: 2,
        default_symbol: "CA$",
        narrow_symbol: "$",
    },
    Currency {
        code: "AUD",
        minor_digits: 2,
        default_symbol: "A$",
        narrow_symbol: "$",
    },
    Currency {
        code: "SEK",
        minor_digits: 2,
        default_symbol: "kr",
        narrow_symbol: "kr",
    },
    Currency {
        code: "NOK",
        minor_digits: 2,
        default_symbol: "kr",
        narrow_symbol: "kr",
    },
    Currency {
        code: "DKK",
        minor_digits: 2,
        default_symbol: "kr",
        narrow_symbol: "kr",
    },
    Currency {
        code: "PLN",
        minor_digits: 2,
        default_symbol: "zł",
        narrow_symbol: "zł",
    },
    Currency {
        code: "CZK",
        minor_digits: 2,
        default_symbol: "Kč",
        narrow_symbol: "Kč",
    },
    Currency {
        code: "HUF",
        minor_digits: 2,
        default_symbol: "Ft",
        narrow_symbol: "Ft",
    },
    Currency {
        code: "KRW",
        minor_digits: 0,
        default_symbol: "₩",
        narrow_symbol: "₩",
    },
    Currency {
        code: "CLP",
        minor_digits: 0,
        default_symbol: "CLP$",
        narrow_symbol: "$",
    },
    Currency {
        code: "COP",
        minor_digits: 2,
        default_symbol: "COL$",
        narrow_symbol: "$",
    },
    Currency {
        code: "ARS",
        minor_digits: 2,
        default_symbol: "ARS$",
        narrow_symbol: "$",
    },
    Currency {
        code: "PEN",
        minor_digits: 2,
        default_symbol: "S/",
        narrow_symbol: "S/",
    },
    Currency {
        code: "TRY",
        minor_digits: 2,
        default_symbol: "₺",
        narrow_symbol: "₺",
    },
    Currency {
        code: "ZAR",
        minor_digits: 2,
        default_symbol: "R",
        narrow_symbol: "R",
    },
    Currency {
        code: "HKD",
        minor_digits: 2,
        default_symbol: "HK$",
        narrow_symbol: "$",
    },
    Currency {
        code: "SGD",
        minor_digits: 2,
        default_symbol: "S$",
        narrow_symbol: "$",
    },
    Currency {
        code: "NZD",
        minor_digits: 2,
        default_symbol: "NZ$",
        narrow_symbol: "$",
    },
    Currency {
        code: "RUB",
        minor_digits: 2,
        default_symbol: "₽",
        narrow_symbol: "₽",
    },
    Currency {
        code: "KWD",
        minor_digits: 3,
        default_symbol: "KWD",
        narrow_symbol: "KWD",
    },
    Currency {
        code: "BHD",
        minor_digits: 3,
        default_symbol: "BHD",
        narrow_symbol: "BHD",
    },
    Currency {
        code: "JOD",
        minor_digits: 3,
        default_symbol: "JOD",
        narrow_symbol: "JOD",
    },
    Currency {
        code: "TND",
        minor_digits: 3,
        default_symbol: "TND",
        narrow_symbol: "TND",
    },
    Currency {
        code: "ILS",
        minor_digits: 2,
        default_symbol: "₪",
        narrow_symbol: "₪",
    },
    Currency {
        code: "AED",
        minor_digits: 2,
        default_symbol: "AED",
        narrow_symbol: "AED",
    },
    Currency {
        code: "SAR",
        minor_digits: 2,
        default_symbol: "SAR",
        narrow_symbol: "SAR",
    },
    Currency {
        code: "THB",
        minor_digits: 2,
        default_symbol: "฿",
        narrow_symbol: "฿",
    },
    Currency {
        code: "IDR",
        minor_digits: 2,
        default_symbol: "Rp",
        narrow_symbol: "Rp",
    },
    Currency {
        code: "VND",
        minor_digits: 0,
        default_symbol: "₫",
        narrow_symbol: "₫",
    },
];

/// Looks up an ISO 4217 currency by 3-letter code (case-insensitive).
pub fn lookup_currency(code: &str) -> Result<&'static Currency, String> {
    let up = code.trim().to_ascii_uppercase();
    CURRENCIES
        .iter()
        .find(|c| c.code == up)
        .ok_or_else(|| format!("unknown ISO 4217 currency code: '{}'", code))
}

/// Exact monetary value stored as signed integer minor units (e.g. cents for EUR/USD, yen for JPY).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Money {
    minor: i64,
    currency: &'static Currency,
}

impl Money {
    /// Signed integer count of minor units.
    pub fn minor(&self) -> i64 {
        self.minor
    }

    /// ISO 4217 3-letter currency code.
    pub fn currency_code(&self) -> &'static str {
        self.currency.code
    }

    /// Number of fractional decimal digits (`0`, `2`, or `3`).
    pub fn minor_digits(&self) -> u8 {
        self.currency.minor_digits
    }
}

/// Formatting style for [`money_format`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoneyStyle {
    Symbol,
    Code,
    Name,
}

fn pow10_i128(n: u32) -> i128 {
    10i128.pow(n)
}

/// Parses an exact decimal amount string (`"19.99"`, `"-0.5"`, `"1500"`) into [`Money`].
/// Rejects unknown currencies and excess fractional digits (`"1.005"` for EUR).
///
/// ```rust
/// use nokyma_i18n::money::{money_parse, money_to_decimal_string};
/// let m = money_parse("19.95", "EUR").unwrap();
/// assert_eq!(m.minor(), 1995);
/// assert_eq!(money_to_decimal_string(&m), "19.95");
/// assert!(money_parse("1.005", "EUR").is_err());
/// ```
pub fn money_parse(amount: &str, currency: &str) -> Result<Money, String> {
    let cur = lookup_currency(currency)?;
    let s = amount.trim();
    if s.is_empty() {
        return Err("empty money amount".into());
    }
    let (neg, body) = if let Some(r) = s.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = s.strip_prefix('+') {
        (false, r)
    } else {
        (false, s)
    };
    let (int_s, frac_s) = match body.split_once('.') {
        Some((a, b)) => (a, b),
        None => (body, ""),
    };
    if int_s.is_empty() && frac_s.is_empty() {
        return Err(format!("invalid money amount '{}'", amount));
    }
    if !int_s.bytes().all(|b| b.is_ascii_digit()) || !frac_s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid money amount '{}'", amount));
    }
    let max_d = usize::from(cur.minor_digits);
    if frac_s.len() > max_d {
        return Err(format!(
            "amount '{}' has {} fractional digits, but {} allows at most {}",
            amount,
            frac_s.len(),
            cur.code,
            max_d
        ));
    }
    let int_val: i128 = if int_s.is_empty() {
        0
    } else {
        int_s
            .parse::<i128>()
            .map_err(|_| format!("money amount overflow '{}'", amount))?
    };
    let mut padded_frac = frac_s.to_string();
    while padded_frac.len() < max_d {
        padded_frac.push('0');
    }
    let frac_val: i128 = if padded_frac.is_empty() {
        0
    } else {
        padded_frac.parse::<i128>().unwrap_or(0)
    };
    let scale = pow10_i128(u32::from(cur.minor_digits));
    let total = int_val
        .checked_mul(scale)
        .and_then(|v| v.checked_add(frac_val))
        .ok_or_else(|| format!("money amount overflow '{}'", amount))?;
    let signed = if neg { -total } else { total };
    let minor =
        i64::try_from(signed).map_err(|_| format!("money amount out of i64 range '{}'", amount))?;
    Ok(Money {
        minor,
        currency: cur,
    })
}

/// Constructs [`Money`] directly from minor units and an ISO 4217 code.
pub fn money_from_minor(minor: i64, currency: &str) -> Result<Money, String> {
    let cur = lookup_currency(currency)?;
    Ok(Money {
        minor,
        currency: cur,
    })
}

fn ensure_same_currency(a: &Money, b: &Money) -> Result<(), String> {
    if a.currency.code != b.currency.code {
        return Err(format!(
            "currency mismatch: {} vs {}",
            a.currency.code, b.currency.code
        ));
    }
    Ok(())
}

/// Exact addition; fails on currency mismatch or `i64` overflow.
pub fn money_add(a: &Money, b: &Money) -> Result<Money, String> {
    ensure_same_currency(a, b)?;
    let minor = a
        .minor
        .checked_add(b.minor)
        .ok_or_else(|| "money addition overflow".to_string())?;
    Ok(Money {
        minor,
        currency: a.currency,
    })
}

/// Exact subtraction; fails on currency mismatch or `i64` overflow.
pub fn money_sub(a: &Money, b: &Money) -> Result<Money, String> {
    ensure_same_currency(a, b)?;
    let minor = a
        .minor
        .checked_sub(b.minor)
        .ok_or_else(|| "money subtraction overflow".to_string())?;
    Ok(Money {
        minor,
        currency: a.currency,
    })
}

/// Exact negation.
pub fn money_neg(a: &Money) -> Result<Money, String> {
    let minor = a
        .minor
        .checked_neg()
        .ok_or_else(|| "money negation overflow".to_string())?;
    Ok(Money {
        minor,
        currency: a.currency,
    })
}

/// Exact comparison (fails on currency mismatch).
pub fn money_cmp(a: &Money, b: &Money) -> Result<Ordering, String> {
    ensure_same_currency(a, b)?;
    Ok(a.minor.cmp(&b.minor))
}

/// Parses a plain decimal factor string into `(signed_unscaled_i128, scale_digits)`.
fn parse_decimal_factor(factor: &str) -> Result<(i128, u32), String> {
    let s = factor.trim();
    if s.is_empty() {
        return Err("empty decimal factor".into());
    }
    let (neg, body) = if let Some(r) = s.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = s.strip_prefix('+') {
        (false, r)
    } else {
        (false, s)
    };
    let (int_s, frac_s) = match body.split_once('.') {
        Some((a, b)) => (a, b),
        None => (body, ""),
    };
    if (int_s.is_empty() && frac_s.is_empty())
        || !int_s.bytes().all(|b| b.is_ascii_digit())
        || !frac_s.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(format!("invalid decimal factor '{}'", factor));
    }
    let combined = format!("{}{}", if int_s.is_empty() { "0" } else { int_s }, frac_s);
    let val = combined
        .parse::<i128>()
        .map_err(|_| format!("decimal factor overflow '{}'", factor))?;
    Ok((if neg { -val } else { val }, frac_s.len() as u32))
}

/// Divides `num / den` (`den > 0`) with IEEE 754 HALF-EVEN rounding.
pub(crate) fn div_round_half_even(num: i128, den: i128) -> i128 {
    let neg = num < 0;
    let abs_num = num.abs();
    let q = abs_num / den;
    let r = abs_num % den;
    let twice_r = r.saturating_mul(2);
    let rounded = if twice_r > den || (twice_r == den && q % 2 == 1) {
        q + 1
    } else {
        q
    };
    if neg { -rounded } else { rounded }
}

/// Multiplies [`Money`] by an exact decimal string factor (e.g. `"1.21"` VAT) with HALF-EVEN
/// rounding using `i128` intermediates.
pub fn money_mul(m: &Money, factor: &str) -> Result<Money, String> {
    let (f_val, f_scale) = parse_decimal_factor(factor)?;
    let num = i128::from(m.minor)
        .checked_mul(f_val)
        .ok_or_else(|| "money multiplication overflow".to_string())?;
    let den = pow10_i128(f_scale);
    let res = div_round_half_even(num, den);
    let minor =
        i64::try_from(res).map_err(|_| "money multiplication result overflow".to_string())?;
    Ok(Money {
        minor,
        currency: m.currency,
    })
}

/// Lossless allocation according to integer `weights` (largest-remainder method).
/// The sum of the returned parts is guaranteed to equal `m.minor()`.
pub fn money_allocate(m: &Money, weights: &[u64]) -> Result<Vec<Money>, String> {
    if weights.is_empty() {
        return Err("weights cannot be empty".into());
    }
    let total_w: u128 = weights.iter().map(|&w| u128::from(w)).sum();
    if total_w == 0 {
        return Err("sum of weights must be > 0".into());
    }
    let neg = m.minor < 0;
    let abs_total = i128::from(m.minor).unsigned_abs();
    let mut base_shares: Vec<u128> = Vec::with_capacity(weights.len());
    let mut remainders: Vec<(usize, u128)> = Vec::with_capacity(weights.len());
    let mut allocated = 0u128;

    for (idx, &w) in weights.iter().enumerate() {
        let num = abs_total
            .checked_mul(u128::from(w))
            .ok_or_else(|| "money allocation overflow".to_string())?;
        let share = num / total_w;
        let rem = num % total_w;
        base_shares.push(share);
        remainders.push((idx, rem));
        allocated += share;
    }

    let mut leftover = abs_total - allocated;
    // Largest remainder first; deterministic tie-break by original index
    remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (idx, _) in remainders {
        if leftover == 0 {
            break;
        }
        base_shares[idx] += 1;
        leftover -= 1;
    }

    let mut out = Vec::with_capacity(weights.len());
    for share in base_shares {
        let signed = if neg { -(share as i128) } else { share as i128 };
        let minor = i64::try_from(signed).map_err(|_| "money allocation overflow".to_string())?;
        out.push(Money {
            minor,
            currency: m.currency,
        });
    }
    Ok(out)
}

/// Converts [`Money`] to `target` currency at an exact decimal `rate` using HALF-EVEN rounding,
/// adjusting cleanly across differing minor-unit scales (e.g. USD 2 -> JPY 0 or EUR 2 -> KWD 3).
pub fn money_convert(m: &Money, rate: &str, target: &str) -> Result<Money, String> {
    let target_cur = lookup_currency(target)?;
    let (r_val, r_scale) = parse_decimal_factor(rate)?;
    let src_d = u32::from(m.currency.minor_digits);
    let dst_d = u32::from(target_cur.minor_digits);

    let mut num = i128::from(m.minor)
        .checked_mul(r_val)
        .ok_or_else(|| "money conversion overflow".to_string())?;
    let mut den = pow10_i128(r_scale);

    if dst_d >= src_d {
        num = num
            .checked_mul(pow10_i128(dst_d - src_d))
            .ok_or_else(|| "money conversion overflow".to_string())?;
    } else {
        den = den
            .checked_mul(pow10_i128(src_d - dst_d))
            .ok_or_else(|| "money conversion overflow".to_string())?;
    }

    let res = div_round_half_even(num, den);
    let minor = i64::try_from(res).map_err(|_| "money conversion result overflow".to_string())?;
    Ok(Money {
        minor,
        currency: target_cur,
    })
}

/// Canonical plain decimal string (`"19.99"`, `"-0.50"`, `"1500"` for JPY, `"1.250"` for KWD).
pub fn money_to_decimal_string(m: &Money) -> String {
    let neg = m.minor < 0;
    let abs_v = i128::from(m.minor).abs();
    let d = usize::from(m.currency.minor_digits);
    let body = if d == 0 {
        abs_v.to_string()
    } else {
        let scale = pow10_i128(d as u32);
        let int_p = abs_v / scale;
        let frac_p = abs_v % scale;
        format!("{}.{:0width$}", int_p, frac_p, width = d)
    };
    if neg { format!("-{}", body) } else { body }
}

fn locale_currency_symbol(loc: &Locale, cur: &Currency) -> &'static str {
    match (loc.tag, cur.code) {
        ("en-US", "USD") => "$",
        ("en-US", "CAD") => "CA$",
        ("en-US", "AUD") => "A$",
        ("en-US", "MXN") => "MX$",
        ("en-GB", "GBP") => "£",
        ("en-GB", "USD") => "US$",
        ("es-MX", "MXN") => "$",
        ("es-MX", "USD") => "USD",
        ("pt-BR", "BRL") => "R$",
        ("pt-BR", "USD") => "US$",
        ("fr-FR", "USD") => "$US",
        ("ja-JP", "JPY") => "￥",
        ("ja-JP", "USD") => "$",
        ("zh-CN", "CNY") => "¥",
        ("zh-CN", "USD") => "US$",
        ("en-IN", "INR") => "₹",
        ("de-CH", "CHF") => "CHF",
        _ if loc.own_currency == cur.code => cur.narrow_symbol,
        _ => cur.default_symbol,
    }
}

fn currency_display_name(lang: &str, code: &str, cat: PluralCategory) -> String {
    let one = cat == PluralCategory::One;
    match (lang, code) {
        ("en", "USD") => if one { "US dollar" } else { "US dollars" }.into(),
        ("en", "EUR") => if one { "euro" } else { "euros" }.into(),
        ("en", "GBP") => if one {
            "British pound"
        } else {
            "British pounds"
        }
        .into(),
        ("en", "JPY") => "Japanese yen".into(),
        ("en", "MXN") => if one { "Mexican peso" } else { "Mexican pesos" }.into(),
        ("en", "BRL") => if one {
            "Brazilian real"
        } else {
            "Brazilian reals"
        }
        .into(),
        ("en", "CNY") => "Chinese yuan".into(),
        ("en", "INR") => if one { "Indian rupee" } else { "Indian rupees" }.into(),
        ("en", "CHF") => if one { "Swiss franc" } else { "Swiss francs" }.into(),
        ("es", "USD") => if one {
            "dólar estadounidense"
        } else {
            "dólares estadounidenses"
        }
        .into(),
        ("es", "EUR") => if one { "euro" } else { "euros" }.into(),
        ("es", "GBP") => if one {
            "libra esterlina"
        } else {
            "libras esterlinas"
        }
        .into(),
        ("es", "JPY") => if one {
            "yen japonés"
        } else {
            "yenes japoneses"
        }
        .into(),
        ("es", "MXN") => if one {
            "peso mexicano"
        } else {
            "pesos mexicanos"
        }
        .into(),
        ("es", "BRL") => if one {
            "real brasileño"
        } else {
            "reales brasileños"
        }
        .into(),
        ("es", "CNY") => if one { "yuan chino" } else { "yuanes chinos" }.into(),
        ("es", "INR") => if one { "rupia india" } else { "rupias indias" }.into(),
        ("es", "CHF") => if one {
            "franco suizo"
        } else {
            "francos suizos"
        }
        .into(),
        ("fr", "USD") => if one {
            "dollar des États-Unis"
        } else {
            "dollars des États-Unis"
        }
        .into(),
        ("fr", "EUR") => if one { "euro" } else { "euros" }.into(),
        ("fr", "GBP") => if one {
            "livre sterling"
        } else {
            "livres sterling"
        }
        .into(),
        ("fr", "JPY") => if one { "yen japonais" } else { "yens japonais" }.into(),
        ("fr", "MXN") => if one {
            "peso mexicain"
        } else {
            "pesos mexicains"
        }
        .into(),
        ("fr", "BRL") => if one {
            "réal brésilien"
        } else {
            "réals brésiliens"
        }
        .into(),
        ("fr", "CNY") => if one {
            "yuan renminbi chinois"
        } else {
            "yuans renminbi chinois"
        }
        .into(),
        ("fr", "INR") => if one {
            "roupie indienne"
        } else {
            "roupies indiennes"
        }
        .into(),
        ("fr", "CHF") => if one {
            "franc suisse"
        } else {
            "francs suisses"
        }
        .into(),
        ("de", "USD") => "US-Dollar".into(),
        ("de", "EUR") => "Euro".into(),
        ("de", "GBP") => "Britisches Pfund".into(),
        ("de", "JPY") => "Japanischer Yen".into(),
        ("de", "MXN") => "Mexikanischer Peso".into(),
        ("de", "BRL") => "Brasilianischer Real".into(),
        ("de", "CNY") => "Renminbi Yuan".into(),
        ("de", "INR") => if one {
            "Indische Rupie"
        } else {
            "Indische Rupien"
        }
        .into(),
        ("de", "CHF") => "Schweizer Franken".into(),
        ("pt", "USD") => if one {
            "dólar americano"
        } else {
            "dólares americanos"
        }
        .into(),
        ("pt", "EUR") => if one { "euro" } else { "euros" }.into(),
        ("pt", "GBP") => if one {
            "libra esterlina"
        } else {
            "libras esterlinas"
        }
        .into(),
        ("pt", "JPY") => if one {
            "iene japonês"
        } else {
            "ienes japoneses"
        }
        .into(),
        ("pt", "MXN") => if one {
            "peso mexicano"
        } else {
            "pesos mexicanos"
        }
        .into(),
        ("pt", "BRL") => if one {
            "real brasileiro"
        } else {
            "reais brasileiros"
        }
        .into(),
        ("pt", "CNY") => if one {
            "yuan chinês"
        } else {
            "yuans chineses"
        }
        .into(),
        ("pt", "INR") => if one {
            "rúpia indiana"
        } else {
            "rúpias indianas"
        }
        .into(),
        ("pt", "CHF") => if one {
            "franco suíço"
        } else {
            "francos suíços"
        }
        .into(),
        ("it", "USD") => if one {
            "dollaro statunitense"
        } else {
            "dollari statunitensi"
        }
        .into(),
        ("it", "EUR") => "euro".into(),
        ("it", "GBP") => if one {
            "sterlina britannica"
        } else {
            "sterline britanniche"
        }
        .into(),
        ("it", "JPY") => "yen giapponese".into(),
        ("it", "MXN") => if one {
            "peso messicano"
        } else {
            "pesos messicani"
        }
        .into(),
        ("it", "BRL") => if one {
            "real brasiliano"
        } else {
            "real brasiliani"
        }
        .into(),
        ("it", "CNY") => "renminbi cinese".into(),
        ("it", "INR") => if one {
            "rupia indiana"
        } else {
            "rupie indiane"
        }
        .into(),
        ("it", "CHF") => if one {
            "franco svizzero"
        } else {
            "franchi svizzeri"
        }
        .into(),
        ("ja", "USD") => "米ドル".into(),
        ("ja", "EUR") => "ユーロ".into(),
        ("ja", "GBP") => "英ポンド".into(),
        ("ja", "JPY") => "日本円".into(),
        ("ja", "MXN") => "メキシコペソ".into(),
        ("ja", "BRL") => "ブラジルレアル".into(),
        ("ja", "CNY") => "中国人民元".into(),
        ("ja", "INR") => "インドルピー".into(),
        ("ja", "CHF") => "スイスフラン".into(),
        ("zh", "USD") => "美元".into(),
        ("zh", "EUR") => "欧元".into(),
        ("zh", "GBP") => "英镑".into(),
        ("zh", "JPY") => "日元".into(),
        ("zh", "MXN") => "墨西哥比索".into(),
        ("zh", "BRL") => "巴西雷亚尔".into(),
        ("zh", "CNY") => "人民币".into(),
        ("zh", "INR") => "印度卢比".into(),
        ("zh", "CHF") => "瑞士法郎".into(),
        _ => code.to_string(),
    }
}

/// Formats [`Money`] according to CLDR placement, separators, and symbol/code/name style.
///
/// ```rust
/// use nokyma_i18n::{locale::resolve_locale, money::{money_format, money_parse, MoneyStyle}};
/// let m = money_parse("1234.56", "EUR").unwrap();
/// assert_eq!(money_format(resolve_locale("de-DE"), &m, MoneyStyle::Symbol), "1.234,56\u{a0}€");
/// assert_eq!(money_format(resolve_locale("fr-FR"), &m, MoneyStyle::Symbol), "1\u{202f}234,56\u{a0}€");
/// ```
pub fn money_format(loc: &Locale, m: &Money, style: MoneyStyle) -> String {
    let neg = m.minor < 0;
    let abs_v = i128::from(m.minor).abs();
    let d = usize::from(m.currency.minor_digits);
    let num_body = if d == 0 {
        group_int_digits(loc, &abs_v.to_string())
    } else {
        let scale = pow10_i128(d as u32);
        let int_s = (abs_v / scale).to_string();
        let frac_s = format!("{:0width$}", abs_v % scale, width = d);
        format!("{}{}{}", group_int_digits(loc, &int_s), loc.decimal, frac_s)
    };

    let sign = if neg { "-" } else { "" };
    match style {
        MoneyStyle::Symbol => {
            let sym = locale_currency_symbol(loc, m.currency);
            match loc.currency_pos {
                CurrencyPosition::Prefix => format!("{}{}{}", sign, sym, num_body),
                CurrencyPosition::PrefixSpace => format!("{}{}\u{a0}{}", sign, sym, num_body),
                CurrencyPosition::SuffixSpace => format!("{}{}\u{a0}{}", sign, num_body, sym),
            }
        }
        MoneyStyle::Code => match loc.currency_pos {
            CurrencyPosition::Prefix | CurrencyPosition::PrefixSpace => {
                format!("{}{}\u{a0}{}", sign, m.currency.code, num_body)
            }
            CurrencyPosition::SuffixSpace => {
                format!("{}{}\u{a0}{}", sign, num_body, m.currency.code)
            }
        },
        MoneyStyle::Name => {
            let dec = money_to_decimal_string(m);
            let cat = plural_category(loc.tag, &dec);
            let name = currency_display_name(loc.language, m.currency.code, cat);
            format!("{}{} {}", sign, num_body, name)
        }
    }
}
