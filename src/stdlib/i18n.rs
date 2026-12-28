//! Thin Nokyma stdlib adapter over [`nokyma_i18n`]: `ClockCap`, exact ISO 4217 `Money`,
//! CLDR numbers/dates/time zones, plurals, ICU messages, `Accept-Language` negotiation, and Unicode.

use super::caps::NativeHandle;
use crate::runtime::vm::Value;
use nokyma_i18n::{
    datetime::{self, DateStyle, TimeStyle},
    locale::resolve_locale,
    message::{ArgValue, format_message},
    money::{self, MoneyStyle},
    negotiate::negotiate_language,
    number,
    plural::plural_category,
    text,
};
use std::cmp::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

fn borrow_money(val: Option<&Value>, fn_name: &str) -> Result<nokyma_i18n::money::Money, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::Money(m)) => Ok(*m),
        _ => Err(format!("{}: expected Money", fn_name)),
    }
}

fn parse_money_style(s: &str) -> MoneyStyle {
    match s.trim().to_ascii_lowercase().as_str() {
        "code" => MoneyStyle::Code,
        "name" => MoneyStyle::Name,
        _ => MoneyStyle::Symbol,
    }
}

fn parse_date_style(s: &str) -> DateStyle {
    match s.trim().to_ascii_lowercase().as_str() {
        "short" => DateStyle::Short,
        "medium" => DateStyle::Medium,
        "full" => DateStyle::Full,
        _ => DateStyle::Long,
    }
}

fn parse_time_style(s: &str) -> TimeStyle {
    match s.trim().to_ascii_lowercase().as_str() {
        "medium" => TimeStyle::Medium,
        _ => TimeStyle::Short,
    }
}

pub fn try_call_i18n(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        // --- ClockCap (deterministic vs system wall clock) ---
        "clock_system" => Some(Ok(Value::handle(NativeHandle::ClockCap(None)))),
        "clock_fixed" => Some(match args.first() {
            Some(Value::Int(ms)) => Ok(Value::handle(NativeHandle::ClockCap(Some(*ms)))),
            _ => Err("clock_fixed expects (Int)".into()),
        }),
        "clock_now_ms" => Some(match args.first().and_then(Value::as_handle) {
            Some(NativeHandle::ClockCap(Some(ms))) => Ok(Value::Int(*ms)),
            Some(NativeHandle::ClockCap(None)) => {
                let ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                Ok(Value::Int(ms))
            }
            _ => Err("clock_now_ms expects (ClockCap)".into()),
        }),

        // --- Exact ISO 4217 Money ---
        "money_parse" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(amt)), Some(Value::String(cur))) => {
                money::money_parse(amt, cur).map(|m| Value::handle(NativeHandle::Money(m)))
            }
            _ => Err("money_parse expects (String, String)".into()),
        }),
        "money_from_minor" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Int(minor)), Some(Value::String(cur))) => {
                money::money_from_minor(*minor, cur).map(|m| Value::handle(NativeHandle::Money(m)))
            }
            _ => Err("money_from_minor expects (Int, String)".into()),
        }),
        "money_minor" => {
            Some(borrow_money(args.first(), "money_minor").map(|m| Value::Int(m.minor())))
        }
        "money_currency" => Some(
            borrow_money(args.first(), "money_currency")
                .map(|m| Value::from_string(m.currency_code().into())),
        ),
        "money_add" => Some({
            match (
                borrow_money(args.first(), "money_add"),
                borrow_money(args.get(1), "money_add"),
            ) {
                (Ok(a), Ok(b)) => {
                    money::money_add(&a, &b).map(|m| Value::handle(NativeHandle::Money(m)))
                }
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }),
        "money_sub" => Some({
            match (
                borrow_money(args.first(), "money_sub"),
                borrow_money(args.get(1), "money_sub"),
            ) {
                (Ok(a), Ok(b)) => {
                    money::money_sub(&a, &b).map(|m| Value::handle(NativeHandle::Money(m)))
                }
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }),
        "money_mul" => Some(
            match (borrow_money(args.first(), "money_mul"), args.get(1)) {
                (Ok(m), Some(Value::String(f))) => {
                    money::money_mul(&m, f).map(|res| Value::handle(NativeHandle::Money(res)))
                }
                (Err(e), _) => Err(e),
                _ => Err("money_mul expects (Money, String)".into()),
            },
        ),
        "money_convert" => Some(
            match (
                borrow_money(args.first(), "money_convert"),
                args.get(1),
                args.get(2),
            ) {
                (Ok(m), Some(Value::String(rate)), Some(Value::String(target))) => {
                    money::money_convert(&m, rate, target)
                        .map(|res| Value::handle(NativeHandle::Money(res)))
                }
                (Err(e), _, _) => Err(e),
                _ => Err("money_convert expects (Money, String, String)".into()),
            },
        ),
        "money_to_decimal" => Some(
            borrow_money(args.first(), "money_to_decimal")
                .map(|m| Value::from_string(money::money_to_decimal_string(&m))),
        ),
        "money_format" => Some(
            match (
                args.first(),
                borrow_money(args.get(1), "money_format"),
                args.get(2),
            ) {
                (Some(Value::String(loc)), Ok(m), Some(Value::String(style))) => {
                    Ok(Value::from_string(money::money_format(
                        resolve_locale(loc),
                        &m,
                        parse_money_style(style),
                    )))
                }
                (_, Err(e), _) => Err(e),
                _ => Err("money_format expects (String, Money, String)".into()),
            },
        ),

        // --- Numbers, Dates, Time Zones, Plurals, ICU Messages, Negotiation, Unicode ---
        "i18n_format_int" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(loc)), Some(Value::Int(n))) => Ok(Value::from_string(
                number::format_int(resolve_locale(loc), *n),
            )),
            _ => Err("i18n_format_int expects (String, Int)".into()),
        }),
        "i18n_format_decimal" => Some(
            match (args.first(), args.get(1), args.get(2), args.get(3)) {
                (
                    Some(Value::String(loc)),
                    Some(Value::Float(x)),
                    Some(Value::Int(min_f)),
                    Some(Value::Int(max_f)),
                ) => Ok(Value::from_string(number::format_decimal(
                    resolve_locale(loc),
                    *x,
                    (*min_f).clamp(0, 12) as u8,
                    (*max_f).clamp(0, 12) as u8,
                ))),
                _ => Err("i18n_format_decimal expects (String, Float, Int, Int)".into()),
            },
        ),
        "i18n_format_percent" => Some(match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::String(loc)), Some(Value::Float(r)), Some(Value::Int(max_f))) => {
                Ok(Value::from_string(number::format_percent(
                    resolve_locale(loc),
                    *r,
                    (*max_f).clamp(0, 12) as u8,
                )))
            }
            _ => Err("i18n_format_percent expects (String, Float, Int)".into()),
        }),
        "i18n_parse_iso8601" => Some(match args.first() {
            Some(Value::String(iso)) => datetime::parse_iso8601(iso).map(Value::Int),
            _ => Err("i18n_parse_iso8601 expects (String)".into()),
        }),
        "i18n_format_iso8601" => Some(match (args.first(), args.get(1)) {
            (Some(Value::Int(ms)), Some(Value::String(tz))) => datetime::tz_offset_minutes(tz, *ms)
                .map(|off| Value::from_string(datetime::format_iso8601(*ms, off))),
            _ => Err("i18n_format_iso8601 expects (Int, String)".into()),
        }),
        "i18n_format_date" => Some(
            match (args.first(), args.get(1), args.get(2), args.get(3)) {
                (
                    Some(Value::String(loc)),
                    Some(Value::Int(ms)),
                    Some(Value::String(tz)),
                    Some(Value::String(style)),
                ) => datetime::format_date(resolve_locale(loc), *ms, tz, parse_date_style(style))
                    .map(Value::from_string),
                _ => Err("i18n_format_date expects (String, Int, String, String)".into()),
            },
        ),
        "i18n_format_datetime" => Some(
            match (args.first(), args.get(1), args.get(2), args.get(3)) {
                (
                    Some(Value::String(loc)),
                    Some(Value::Int(ms)),
                    Some(Value::String(tz)),
                    Some(Value::String(style)),
                ) => datetime::format_datetime(
                    resolve_locale(loc),
                    *ms,
                    tz,
                    parse_date_style(style),
                    parse_time_style(style),
                )
                .map(Value::from_string),
                _ => Err("i18n_format_datetime expects (String, Int, String, String)".into()),
            },
        ),
        "i18n_relative_time" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(loc)), Some(Value::Int(delta))) => Ok(Value::from_string(
                datetime::relative_time(resolve_locale(loc), *delta),
            )),
            _ => Err("i18n_relative_time expects (String, Int)".into()),
        }),
        "i18n_tz_offset" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(tz)), Some(Value::Int(ms))) => {
                datetime::tz_offset_minutes(tz, *ms).map(|m| Value::Int(i64::from(m)))
            }
            _ => Err("i18n_tz_offset expects (String, Int)".into()),
        }),
        "i18n_plural_category" => Some(match (args.first(), args.get(1)) {
            (Some(Value::String(loc)), Some(Value::String(n_str))) => Ok(Value::from_string(
                plural_category(loc, n_str).as_str().to_string(),
            )),
            _ => Err("i18n_plural_category expects (String, String)".into()),
        }),
        "i18n_format_message" => Some(match (args.first(), args.get(1), args.get(2)) {
            (
                Some(Value::String(loc)),
                Some(Value::String(pattern)),
                Some(Value::String(args_json)),
            ) => {
                let parsed = match nokyma_json::parse_json_str(args_json) {
                    Ok(nokyma_json::JsonVal::Obj(map)) => map,
                    Ok(_) => {
                        return Some(Err(
                            "i18n_format_message: args_json must be a JSON object".into()
                        ));
                    }
                    Err(e) => {
                        return Some(Err(format!("i18n_format_message: invalid JSON: {}", e)));
                    }
                };
                let owned: Vec<(String, ArgValue)> = parsed
                    .into_iter()
                    .map(|(k, v)| {
                        let av = match v {
                            nokyma_json::JsonVal::Str(s) => ArgValue::Str(s),
                            nokyma_json::JsonVal::Num(f) => {
                                if f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64
                                {
                                    ArgValue::Int(f as i64)
                                } else {
                                    ArgValue::Float(f)
                                }
                            }
                            nokyma_json::JsonVal::Bool(b) => ArgValue::Str(b.to_string()),
                            other => ArgValue::Str(other.to_canonical_string()),
                        };
                        (k, av)
                    })
                    .collect();
                let refs: Vec<(&str, ArgValue)> =
                    owned.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
                format_message(resolve_locale(loc), pattern, &refs).map(Value::from_string)
            }
            _ => Err("i18n_format_message expects (String, String, String)".into()),
        }),
        "i18n_negotiate_lang" => Some(match (args.first(), args.get(1), args.get(2)) {
            (
                Some(Value::String(header)),
                Some(Value::List(avail)),
                Some(Value::String(default_lang)),
            ) => {
                let mut tags: Vec<&str> = Vec::with_capacity(avail.len());
                for item in avail.iter() {
                    if let Value::String(s) = item {
                        tags.push(s.as_str());
                    }
                }
                Ok(Value::from_string(negotiate_language(
                    header,
                    &tags,
                    default_lang,
                )))
            }
            _ => Err("i18n_negotiate_lang expects (String, List[String], String)".into()),
        }),
        "i18n_collate_cmp" => Some(match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::String(loc)), Some(Value::String(a)), Some(Value::String(b))) => {
                let v = match text::collate_cmp(loc, a, b) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                };
                Ok(Value::Int(v))
            }
            _ => Err("i18n_collate_cmp expects (String, String, String)".into()),
        }),
        "i18n_fold_diacritics" => Some(match args.first() {
            Some(Value::String(s)) => Ok(Value::from_string(text::fold_diacritics(s))),
            _ => Err("i18n_fold_diacritics expects (String)".into()),
        }),
        _ => None,
    }
}
