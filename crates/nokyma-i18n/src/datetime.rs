//! Proleptic Gregorian calendar, ISO 8601 parsing/formatting, 22 IANA time zones with DST rules,
//! CLDR date/time formatting, and localized relative time.
//!
//! > **Limitation**: Current DST transition rules (EU, US, Australia, New Zealand) are applied
//! > uniformly to all years (historical pre-2007 rule changes are not tabulated).

use crate::locale::Locale;
use crate::plural::{PluralCategory, plural_category_int};

const MS_PER_SEC: i64 = 1_000;
const MS_PER_MIN: i64 = 60_000;
const MS_PER_DAY: i64 = 86_400_000;

/// Returns `true` if `year` is a leap year in the proleptic Gregorian calendar.
pub fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Number of days in `(year, month)` (`1..=12`).
pub fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Converts civil `(year, month 1..=12, day 1..=31)` to days since `1970-01-01` (Howard Hinnant).
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Converts days since `1970-01-01` back to `(year, month 1..=12, day 1..=31)` (Howard Hinnant).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn weekday_from_days(days: i64) -> u32 {
    // 1970-01-01 was Thursday (4)
    (days + 4).rem_euclid(7) as u32
}

/// Returns the day of the month for the `nth` (1-based) occurrence of `target_dow` (0=Sun).
fn nth_weekday_of_month(year: i64, month: u32, target_dow: u32, nth: u32) -> u32 {
    let first_dow = weekday_from_days(days_from_civil(year, month, 1));
    let delta = (target_dow + 7 - first_dow) % 7;
    1 + delta + (nth - 1) * 7
}

/// Returns the day of the month for the last occurrence of `target_dow` (0=Sun).
fn last_weekday_of_month(year: i64, month: u32, target_dow: u32) -> u32 {
    let last_day = days_in_month(year, month);
    let last_dow = weekday_from_days(days_from_civil(year, month, last_day));
    let delta = (last_dow + 7 - target_dow) % 7;
    last_day - delta
}

fn utc_ms_of(y: i64, m: u32, d: u32, hour: i64, min: i64, sec: i64) -> i64 {
    days_from_civil(y, m, d) * MS_PER_DAY + (hour * 3600 + min * 60 + sec) * MS_PER_SEC
}

#[derive(Debug, Clone, Copy)]
enum DstRule {
    None,
    Eu,
    Us,
    Australia,
    NewZealand,
}

#[derive(Debug, Clone, Copy)]
struct TzDef {
    name: &'static str,
    std_offset: i32,
    dst_offset: i32,
    std_abbr: &'static str,
    dst_abbr: &'static str,
    rule: DstRule,
}

const TIME_ZONES: &[TzDef] = &[
    TzDef {
        name: "UTC",
        std_offset: 0,
        dst_offset: 0,
        std_abbr: "UTC",
        dst_abbr: "UTC",
        rule: DstRule::None,
    },
    TzDef {
        name: "Europe/Madrid",
        std_offset: 60,
        dst_offset: 120,
        std_abbr: "CET",
        dst_abbr: "CEST",
        rule: DstRule::Eu,
    },
    TzDef {
        name: "Europe/Lisbon",
        std_offset: 0,
        dst_offset: 60,
        std_abbr: "WET",
        dst_abbr: "WEST",
        rule: DstRule::Eu,
    },
    TzDef {
        name: "Europe/London",
        std_offset: 0,
        dst_offset: 60,
        std_abbr: "GMT",
        dst_abbr: "BST",
        rule: DstRule::Eu,
    },
    TzDef {
        name: "Europe/Paris",
        std_offset: 60,
        dst_offset: 120,
        std_abbr: "CET",
        dst_abbr: "CEST",
        rule: DstRule::Eu,
    },
    TzDef {
        name: "Europe/Berlin",
        std_offset: 60,
        dst_offset: 120,
        std_abbr: "CET",
        dst_abbr: "CEST",
        rule: DstRule::Eu,
    },
    TzDef {
        name: "Europe/Rome",
        std_offset: 60,
        dst_offset: 120,
        std_abbr: "CET",
        dst_abbr: "CEST",
        rule: DstRule::Eu,
    },
    TzDef {
        name: "Europe/Zurich",
        std_offset: 60,
        dst_offset: 120,
        std_abbr: "CET",
        dst_abbr: "CEST",
        rule: DstRule::Eu,
    },
    TzDef {
        name: "Atlantic/Canary",
        std_offset: 0,
        dst_offset: 60,
        std_abbr: "WET",
        dst_abbr: "WEST",
        rule: DstRule::Eu,
    },
    TzDef {
        name: "America/New_York",
        std_offset: -300,
        dst_offset: -240,
        std_abbr: "EST",
        dst_abbr: "EDT",
        rule: DstRule::Us,
    },
    TzDef {
        name: "America/Chicago",
        std_offset: -360,
        dst_offset: -300,
        std_abbr: "CST",
        dst_abbr: "CDT",
        rule: DstRule::Us,
    },
    TzDef {
        name: "America/Denver",
        std_offset: -420,
        dst_offset: -360,
        std_abbr: "MST",
        dst_abbr: "MDT",
        rule: DstRule::Us,
    },
    TzDef {
        name: "America/Phoenix",
        std_offset: -420,
        dst_offset: -420,
        std_abbr: "MST",
        dst_abbr: "MST",
        rule: DstRule::None,
    },
    TzDef {
        name: "America/Los_Angeles",
        std_offset: -480,
        dst_offset: -420,
        std_abbr: "PST",
        dst_abbr: "PDT",
        rule: DstRule::Us,
    },
    TzDef {
        name: "America/Mexico_City",
        std_offset: -360,
        dst_offset: -360,
        std_abbr: "CST",
        dst_abbr: "CST",
        rule: DstRule::None,
    },
    TzDef {
        name: "America/Sao_Paulo",
        std_offset: -180,
        dst_offset: -180,
        std_abbr: "BRT",
        dst_abbr: "BRT",
        rule: DstRule::None,
    },
    TzDef {
        name: "America/Argentina/Buenos_Aires",
        std_offset: -180,
        dst_offset: -180,
        std_abbr: "ART",
        dst_abbr: "ART",
        rule: DstRule::None,
    },
    TzDef {
        name: "Asia/Tokyo",
        std_offset: 540,
        dst_offset: 540,
        std_abbr: "JST",
        dst_abbr: "JST",
        rule: DstRule::None,
    },
    TzDef {
        name: "Asia/Shanghai",
        std_offset: 480,
        dst_offset: 480,
        std_abbr: "CST",
        dst_abbr: "CST",
        rule: DstRule::None,
    },
    TzDef {
        name: "Asia/Kolkata",
        std_offset: 330,
        dst_offset: 330,
        std_abbr: "IST",
        dst_abbr: "IST",
        rule: DstRule::None,
    },
    TzDef {
        name: "Asia/Dubai",
        std_offset: 240,
        dst_offset: 240,
        std_abbr: "GST",
        dst_abbr: "GST",
        rule: DstRule::None,
    },
    TzDef {
        name: "Australia/Sydney",
        std_offset: 600,
        dst_offset: 660,
        std_abbr: "AEST",
        dst_abbr: "AEDT",
        rule: DstRule::Australia,
    },
    TzDef {
        name: "Pacific/Auckland",
        std_offset: 720,
        dst_offset: 780,
        std_abbr: "NZST",
        dst_abbr: "NZDT",
        rule: DstRule::NewZealand,
    },
];

fn parse_fixed_offset(tz: &str) -> Option<i32> {
    if tz == "Z" || tz == "z" || tz.eq_ignore_ascii_case("UTC") || tz.eq_ignore_ascii_case("GMT") {
        return Some(0);
    }
    let (sign, rest) = if let Some(r) = tz.strip_prefix('+') {
        (1, r)
    } else {
        let r = tz.strip_prefix('-')?;
        (-1, r)
    };
    let (hh, mm) = if let Some((h, m)) = rest.split_once(':') {
        (h, m)
    } else if rest.len() == 4 {
        (&rest[..2], &rest[2..])
    } else {
        return None;
    };
    let h: i32 = hh.parse().ok()?;
    let m: i32 = mm.parse().ok()?;
    if h > 14 || m >= 60 {
        return None;
    }
    Some(sign * (h * 60 + m))
}

fn is_dst_active(def: &TzDef, utc_ms: i64) -> bool {
    let approx_days = (utc_ms + i64::from(def.std_offset) * MS_PER_MIN).div_euclid(MS_PER_DAY);
    let (year, _, _) = civil_from_days(approx_days);
    match def.rule {
        DstRule::None => false,
        DstRule::Eu => {
            // Last Sunday of March 01:00 UTC -> Last Sunday of October 01:00 UTC
            let start = utc_ms_of(year, 3, last_weekday_of_month(year, 3, 0), 1, 0, 0);
            let end = utc_ms_of(year, 10, last_weekday_of_month(year, 10, 0), 1, 0, 0);
            utc_ms >= start && utc_ms < end
        }
        DstRule::Us => {
            // 2nd Sunday of March 02:00 std local -> 1st Sunday of November 02:00 DST local
            let start = utc_ms_of(year, 3, nth_weekday_of_month(year, 3, 0, 2), 2, 0, 0)
                - i64::from(def.std_offset) * MS_PER_MIN;
            let end = utc_ms_of(year, 11, nth_weekday_of_month(year, 11, 0, 1), 2, 0, 0)
                - i64::from(def.dst_offset) * MS_PER_MIN;
            utc_ms >= start && utc_ms < end
        }
        DstRule::Australia => {
            // Southern hemisphere: 1st Sunday Oct 02:00 std -> 1st Sunday Apr 03:00 DST
            let end_apr = utc_ms_of(year, 4, nth_weekday_of_month(year, 4, 0, 1), 3, 0, 0)
                - i64::from(def.dst_offset) * MS_PER_MIN;
            let start_oct = utc_ms_of(year, 10, nth_weekday_of_month(year, 10, 0, 1), 2, 0, 0)
                - i64::from(def.std_offset) * MS_PER_MIN;
            utc_ms < end_apr || utc_ms >= start_oct
        }
        DstRule::NewZealand => {
            // Southern hemisphere: last Sunday Sep 02:00 std -> 1st Sunday Apr 03:00 DST
            let end_apr = utc_ms_of(year, 4, nth_weekday_of_month(year, 4, 0, 1), 3, 0, 0)
                - i64::from(def.dst_offset) * MS_PER_MIN;
            let start_sep = utc_ms_of(year, 9, last_weekday_of_month(year, 9, 0), 2, 0, 0)
                - i64::from(def.std_offset) * MS_PER_MIN;
            utc_ms < end_apr || utc_ms >= start_sep
        }
    }
}

/// Returns the UTC offset in minutes for `tz` at `utc_ms` (applying DST transitions).
pub fn tz_offset_minutes(tz: &str, utc_ms: i64) -> Result<i32, String> {
    let t = tz.trim();
    if let Some(off) = parse_fixed_offset(t) {
        return Ok(off);
    }
    let def = TIME_ZONES
        .iter()
        .find(|z| z.name.eq_ignore_ascii_case(t))
        .ok_or_else(|| format!("unknown time zone '{}'", tz))?;
    Ok(if is_dst_active(def, utc_ms) {
        def.dst_offset
    } else {
        def.std_offset
    })
}

/// Returns the short abbreviation (`CET`, `CEST`, `EST`, `EDT`, `JST`, `GMT+5:30`, ...).
pub fn tz_abbreviation(tz: &str, utc_ms: i64) -> String {
    let t = tz.trim();
    if let Some(def) = TIME_ZONES.iter().find(|z| z.name.eq_ignore_ascii_case(t)) {
        return if is_dst_active(def, utc_ms) {
            def.dst_abbr.to_string()
        } else {
            def.std_abbr.to_string()
        };
    }
    if let Some(off) = parse_fixed_offset(t) {
        if off == 0 {
            return "UTC".into();
        }
        let sign = if off < 0 { '-' } else { '+' };
        let abs = off.abs();
        let h = abs / 60;
        let m = abs % 60;
        return if m == 0 {
            format!("GMT{}{}", sign, h)
        } else {
            format!("GMT{}{}:{:02}", sign, h, m)
        };
    }
    "UTC".into()
}

/// Lists all built-in IANA time zone identifiers.
pub fn supported_time_zones() -> Vec<&'static str> {
    TIME_ZONES.iter().map(|z| z.name).collect()
}

/// Parses an ISO 8601 date or timestamp (`YYYY-MM-DD`, `...T...Z`, `...±HH:MM`, `...±HHMM`) into
/// UTC epoch milliseconds.
///
/// ```rust
/// use nokyma_i18n::datetime::{parse_iso8601, format_iso8601};
/// let ms = parse_iso8601("2026-12-04T14:59:16.123-08:00").unwrap();
/// assert_eq!(format_iso8601(ms, 0), "2026-12-04T22:59:16.123Z");
/// assert!(parse_iso8601("2026-02-30").is_err());
/// ```
pub fn parse_iso8601(s: &str) -> Result<i64, String> {
    let t = s.trim();
    let (date_part, time_part) = match t.split_once(['T', 't', ' ']) {
        Some((d, rest)) => (d, Some(rest)),
        None => (t, None),
    };
    let dparts: Vec<&str> = date_part.split('-').collect();
    if dparts.len() != 3 {
        return Err(format!("invalid ISO 8601 date '{}'", s));
    }
    let year: i64 = dparts[0]
        .parse()
        .map_err(|_| format!("invalid year in '{}'", s))?;
    let month: u32 = dparts[1]
        .parse()
        .map_err(|_| format!("invalid month in '{}'", s))?;
    let day: u32 = dparts[2]
        .parse()
        .map_err(|_| format!("invalid day in '{}'", s))?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return Err(format!(
            "invalid calendar date {:04}-{:02}-{:02}",
            year, month, day
        ));
    }
    let base_days = days_from_civil(year, month, day);
    let Some(tp) = time_part else {
        return Ok(base_days * MS_PER_DAY);
    };
    let (hms_frac, offset_min) = if let Some(r) = tp.strip_suffix(['Z', 'z']) {
        (r, 0i32)
    } else if let Some(pos) = tp.rfind(['+', '-']) {
        let off = parse_fixed_offset(&tp[pos..])
            .ok_or_else(|| format!("invalid ISO 8601 offset in '{}'", s))?;
        (&tp[..pos], off)
    } else {
        (tp, 0i32)
    };

    let (hms, frac_ms) = match hms_frac.split_once('.') {
        Some((a, f)) => {
            if !f.bytes().all(|b| b.is_ascii_digit()) || f.is_empty() {
                return Err(format!("invalid fractional seconds in '{}'", s));
            }
            let mut pad = f.chars().take(3).collect::<String>();
            while pad.len() < 3 {
                pad.push('0');
            }
            let ms: i64 = pad.parse().unwrap_or(0);
            (a, ms)
        }
        None => (hms_frac, 0i64),
    };
    let tparts: Vec<&str> = hms.split(':').collect();
    if tparts.len() < 2 || tparts.len() > 3 {
        return Err(format!("invalid ISO 8601 time '{}'", s));
    }
    let hour: i64 = tparts[0]
        .parse()
        .map_err(|_| format!("invalid hour in '{}'", s))?;
    let min: i64 = tparts[1]
        .parse()
        .map_err(|_| format!("invalid minute in '{}'", s))?;
    let sec: i64 = if tparts.len() == 3 {
        tparts[2]
            .parse()
            .map_err(|_| format!("invalid second in '{}'", s))?
    } else {
        0
    };
    if !(0..=23).contains(&hour) || !(0..=59).contains(&min) || !(0..=59).contains(&sec) {
        return Err(format!("time out of range in '{}'", s));
    }
    let local_ms = base_days * MS_PER_DAY + (hour * 3600 + min * 60 + sec) * MS_PER_SEC + frac_ms;
    Ok(local_ms - i64::from(offset_min) * MS_PER_MIN)
}

/// Formats epoch milliseconds as ISO 8601 with explicit UTC offset in minutes (`0` -> `Z`).
pub fn format_iso8601(ms: i64, offset_minutes: i32) -> String {
    let local_ms = ms + i64::from(offset_minutes) * MS_PER_MIN;
    let days = local_ms.div_euclid(MS_PER_DAY);
    let rem = local_ms.rem_euclid(MS_PER_DAY);
    let (y, m, d) = civil_from_days(days);
    let hour = rem / 3_600_000;
    let min = (rem % 3_600_000) / 60_000;
    let sec = (rem % 60_000) / 1_000;
    let millis = rem % 1_000;
    let suffix = if offset_minutes == 0 {
        "Z".to_string()
    } else {
        let sign = if offset_minutes < 0 { '-' } else { '+' };
        let abs = offset_minutes.abs();
        format!("{}{:02}:{:02}", sign, abs / 60, abs % 60)
    };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}{}",
        y, m, d, hour, min, sec, millis, suffix
    )
}

/// Date formatting preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateStyle {
    Short,
    Medium,
    Long,
    Full,
}

/// Time formatting preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeStyle {
    Short,
    Medium,
}

/// Formats `ms` in `tz` using a CLDR-like pattern (`yyyy`, `yy`, `MMMM`, `MMM`, `MM`, `M`,
/// `dd`, `d`, `EEEE`, `EEE`, `HH`, `H`, `hh`, `h`, `mm`, `ss`, `SSS`, `a`, `XXX`, `zzz`,
/// and `'quoted literals'`).
pub fn format_pattern(loc: &Locale, ms: i64, tz: &str, pattern: &str) -> Result<String, String> {
    let off = tz_offset_minutes(tz, ms)?;
    let local_ms = ms + i64::from(off) * MS_PER_MIN;
    let days = local_ms.div_euclid(MS_PER_DAY);
    let rem = local_ms.rem_euclid(MS_PER_DAY);
    let (y, m, d) = civil_from_days(days);
    let dow = weekday_from_days(days) as usize;
    let hour24 = (rem / 3_600_000) as u32;
    let hour12 = match hour24 % 12 {
        0 => 12,
        v => v,
    };
    let min = ((rem % 3_600_000) / 60_000) as u32;
    let sec = ((rem % 60_000) / 1_000) as u32;
    let millis = (rem % 1_000) as u32;

    let mut out = String::with_capacity(pattern.len() + 16);
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' {
            if i + 1 < chars.len() && chars[i + 1] == '\'' {
                out.push('\'');
                i += 2;
                continue;
            }
            i += 1;
            while i < chars.len() {
                if chars[i] == '\'' {
                    if i + 1 < chars.len() && chars[i + 1] == '\'' {
                        out.push('\'');
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < chars.len() && chars[j] == ch {
                j += 1;
            }
            let run: String = chars[i..j].iter().collect();
            match run.as_str() {
                "yyyy" => out.push_str(&format!("{:04}", y)),
                "yy" => out.push_str(&format!("{:02}", y.rem_euclid(100))),
                "MMMM" => out.push_str(loc.months_wide[(m - 1) as usize]),
                "MMM" => out.push_str(loc.months_abbr[(m - 1) as usize]),
                "MM" => out.push_str(&format!("{:02}", m)),
                "M" => out.push_str(&m.to_string()),
                "dd" => out.push_str(&format!("{:02}", d)),
                "d" => out.push_str(&d.to_string()),
                "EEEE" => out.push_str(loc.weekdays_wide[dow]),
                "EEE" => out.push_str(loc.weekdays_abbr[dow]),
                "HH" => out.push_str(&format!("{:02}", hour24)),
                "H" => out.push_str(&hour24.to_string()),
                "hh" => out.push_str(&format!("{:02}", hour12)),
                "h" => out.push_str(&hour12.to_string()),
                "mm" => out.push_str(&format!("{:02}", min)),
                "ss" => out.push_str(&format!("{:02}", sec)),
                "SSS" => out.push_str(&format!("{:03}", millis)),
                "a" => out.push_str(if hour24 < 12 {
                    loc.am_label
                } else {
                    loc.pm_label
                }),
                "XXX" => {
                    if off == 0 {
                        out.push('Z');
                    } else {
                        let sign = if off < 0 { '-' } else { '+' };
                        let abs = off.abs();
                        out.push_str(&format!("{}{:02}:{:02}", sign, abs / 60, abs % 60));
                    }
                }
                "zzz" => out.push_str(&tz_abbreviation(tz, ms)),
                other => out.push_str(other),
            }
            i = j;
        } else {
            out.push(ch);
            i += 1;
        }
    }
    Ok(out)
}

/// Formats only the date component according to `style`.
pub fn format_date(loc: &Locale, ms: i64, tz: &str, style: DateStyle) -> Result<String, String> {
    let pat = match style {
        DateStyle::Short => loc.date_short,
        DateStyle::Medium => loc.date_medium,
        DateStyle::Long => loc.date_long,
        DateStyle::Full => loc.date_full,
    };
    format_pattern(loc, ms, tz, pat)
}

/// Formats only the time component according to `style`.
pub fn format_time(loc: &Locale, ms: i64, tz: &str, style: TimeStyle) -> Result<String, String> {
    let pat = match style {
        TimeStyle::Short => loc.time_short,
        TimeStyle::Medium => loc.time_medium,
    };
    format_pattern(loc, ms, tz, pat)
}

/// Formats both date and time joined by the locale's `datetime_join` template.
pub fn format_datetime(
    loc: &Locale,
    ms: i64,
    tz: &str,
    date_style: DateStyle,
    time_style: TimeStyle,
) -> Result<String, String> {
    let d = format_date(loc, ms, tz, date_style)?;
    let t = format_time(loc, ms, tz, time_style)?;
    Ok(loc
        .datetime_join
        .replace("{date}", &d)
        .replace("{time}", &t))
}

/// Adds `days` whole 24-hour days to `ms`.
pub fn add_days(ms: i64, days: i64) -> i64 {
    ms.saturating_add(days.saturating_mul(MS_PER_DAY))
}

/// Adds `months` calendar months in `tz`, clamping the day of month to the target month's length
/// (e.g. Jan 31 + 1 month -> Feb 28/29).
pub fn add_months(ms: i64, months: i64, tz: &str) -> Result<i64, String> {
    let off = tz_offset_minutes(tz, ms)?;
    let local_ms = ms + i64::from(off) * MS_PER_MIN;
    let days = local_ms.div_euclid(MS_PER_DAY);
    let rem = local_ms.rem_euclid(MS_PER_DAY);
    let (y, m, d) = civil_from_days(days);
    let total_m = y * 12 + i64::from(m - 1) + months;
    let new_y = total_m.div_euclid(12);
    let new_m = (total_m.rem_euclid(12) + 1) as u32;
    let new_d = d.min(days_in_month(new_y, new_m));
    let approx_utc =
        days_from_civil(new_y, new_m, new_d) * MS_PER_DAY + rem - i64::from(off) * MS_PER_MIN;
    let new_off = tz_offset_minutes(tz, approx_utc)?;
    Ok(days_from_civil(new_y, new_m, new_d) * MS_PER_DAY + rem - i64::from(new_off) * MS_PER_MIN)
}

/// Whole-day difference `(b_ms - a_ms) / 86_400_000`.
pub fn diff_days(a_ms: i64, b_ms: i64) -> i64 {
    (b_ms - a_ms) / MS_PER_DAY
}

/// Day of week (`0` = Sunday .. `6` = Saturday) in `tz`.
pub fn weekday(ms: i64, tz: &str) -> Result<u32, String> {
    let off = tz_offset_minutes(tz, ms)?;
    let local_ms = ms + i64::from(off) * MS_PER_MIN;
    Ok(weekday_from_days(local_ms.div_euclid(MS_PER_DAY)))
}

/// Formats a signed delta in seconds (`+` = future, `-` = past) in `loc`.
pub fn relative_time(loc: &Locale, delta_seconds: i64) -> String {
    let future = delta_seconds >= 0;
    let abs = delta_seconds.unsigned_abs();
    let (qty, unit) = if abs < 60 {
        (abs as i64, "second")
    } else if abs < 3600 {
        ((abs / 60) as i64, "minute")
    } else if abs < 86_400 {
        ((abs / 3600) as i64, "hour")
    } else if abs < 2_592_000 {
        ((abs / 86_400) as i64, "day")
    } else if abs < 31_536_000 {
        ((abs / 2_592_000) as i64, "month")
    } else {
        ((abs / 31_536_000) as i64, "year")
    };
    let one = plural_category_int(loc.tag, qty) == PluralCategory::One;
    let u = match (loc.language, unit, one) {
        ("en", "second", true) => "second",
        ("en", "second", false) => "seconds",
        ("en", "minute", true) => "minute",
        ("en", "minute", false) => "minutes",
        ("en", "hour", true) => "hour",
        ("en", "hour", false) => "hours",
        ("en", "day", true) => "day",
        ("en", "day", false) => "days",
        ("en", "month", true) => "month",
        ("en", "month", false) => "months",
        ("en", "year", true) => "year",
        ("en", "year", false) => "years",

        ("es", "second", true) => "segundo",
        ("es", "second", false) => "segundos",
        ("es", "minute", true) => "minuto",
        ("es", "minute", false) => "minutos",
        ("es", "hour", true) => "hora",
        ("es", "hour", false) => "horas",
        ("es", "day", true) => "día",
        ("es", "day", false) => "días",
        ("es", "month", true) => "mes",
        ("es", "month", false) => "meses",
        ("es", "year", true) => "año",
        ("es", "year", false) => "años",

        ("fr", "second", true) => "seconde",
        ("fr", "second", false) => "secondes",
        ("fr", "minute", true) => "minute",
        ("fr", "minute", false) => "minutes",
        ("fr", "hour", true) => "heure",
        ("fr", "hour", false) => "heures",
        ("fr", "day", true) => "jour",
        ("fr", "day", false) => "jours",
        ("fr", "month", _) => "mois",
        ("fr", "year", true) => "an",
        ("fr", "year", false) => "ans",

        ("de", "second", true) => "Sekunde",
        ("de", "second", false) => "Sekunden",
        ("de", "minute", true) => "Minute",
        ("de", "minute", false) => "Minuten",
        ("de", "hour", true) => "Stunde",
        ("de", "hour", false) => "Stunden",
        ("de", "day", true) => "Tag",
        ("de", "day", false) => "Tagen",
        ("de", "month", true) => "Monat",
        ("de", "month", false) => "Monaten",
        ("de", "year", true) => "Jahr",
        ("de", "year", false) => "Jahren",

        ("pt", "second", true) => "segundo",
        ("pt", "second", false) => "segundos",
        ("pt", "minute", true) => "minuto",
        ("pt", "minute", false) => "minutos",
        ("pt", "hour", true) => "hora",
        ("pt", "hour", false) => "horas",
        ("pt", "day", true) => "dia",
        ("pt", "day", false) => "dias",
        ("pt", "month", true) => "mês",
        ("pt", "month", false) => "meses",
        ("pt", "year", true) => "ano",
        ("pt", "year", false) => "anos",

        ("it", "second", true) => "secondo",
        ("it", "second", false) => "secondi",
        ("it", "minute", true) => "minuto",
        ("it", "minute", false) => "minuti",
        ("it", "hour", true) => "ora",
        ("it", "hour", false) => "ore",
        ("it", "day", true) => "giorno",
        ("it", "day", false) => "giorni",
        ("it", "month", true) => "mese",
        ("it", "month", false) => "mesi",
        ("it", "year", true) => "anno",
        ("it", "year", false) => "anni",

        ("ja", "second", _) => "秒",
        ("ja", "minute", _) => "分",
        ("ja", "hour", _) => "時間",
        ("ja", "day", _) => "日",
        ("ja", "month", _) => "か月",
        ("ja", "year", _) => "年",

        ("zh", "second", _) => "秒",
        ("zh", "minute", _) => "分钟",
        ("zh", "hour", _) => "小时",
        ("zh", "day", _) => "天",
        ("zh", "month", _) => "个月",
        ("zh", "year", _) => "年",

        _ => unit,
    };
    match (loc.language, future) {
        ("es", true) => format!("dentro de {} {}", qty, u),
        ("es", false) => format!("hace {} {}", qty, u),
        ("fr", true) => format!("dans {} {}", qty, u),
        ("fr", false) => format!("il y a {} {}", qty, u),
        ("de", true) => format!("in {} {}", qty, u),
        ("de", false) => format!("vor {} {}", qty, u),
        ("pt", true) => format!("em {} {}", qty, u),
        ("pt", false) => format!("há {} {}", qty, u),
        ("it", true) => format!("tra {} {}", qty, u),
        ("it", false) => format!("{} {} fa", qty, u),
        ("ja", true) => format!("{} {}後", qty, u),
        ("ja", false) => format!("{} {}前", qty, u),
        ("zh", true) => format!("{}{}后", qty, u),
        ("zh", false) => format!("{}{}前", qty, u),
        (_, true) => format!("in {} {}", qty, u),
        (_, false) => format!("{} {} ago", qty, u),
    }
}
