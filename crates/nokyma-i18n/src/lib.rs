//! # `nokyma-i18n` — Zero-Dependency Internationalization for Nokyma
//!
//! Provides CLDR-derived locale metadata, exact ISO 4217 integer [`money::Money`] arithmetic
//! (never `f64`), proleptic Gregorian dates with 22 IANA time zones and DST rules, CLDR cardinal
//! plural rules, an ICU MessageFormat subset with JSON translation catalogs, RFC 4647
//! `Accept-Language` negotiation, and Unicode-aware text helpers.
//!
//! ```rust
//! use nokyma_i18n::locale::resolve_locale;
//! use nokyma_i18n::money::{money_allocate, money_format, money_parse, MoneyStyle};
//! use nokyma_i18n::datetime::{format_date, parse_iso8601, DateStyle};
//!
//! let es = resolve_locale("es-ES");
//! let total = money_parse("100.00", "EUR").unwrap();
//! let parts = money_allocate(&total, &[1, 1, 1]).unwrap();
//! assert_eq!(parts[0].minor() + parts[1].minor() + parts[2].minor(), 10_000);
//! assert_eq!(money_format(es, &parts[0], MoneyStyle::Symbol), "33,34\u{a0}€");
//!
//! let ms = parse_iso8601("2026-12-04T14:59:16Z").unwrap();
//! assert_eq!(format_date(es, ms, "Europe/Madrid", DateStyle::Long).unwrap(), "4 de diciembre de 2026");
//! ```

pub mod datetime;
pub mod locale;
pub mod message;
pub mod money;
pub mod negotiate;
pub mod number;
pub mod plural;
pub mod text;

#[cfg(test)]
mod tests {
    use crate::datetime::*;
    use crate::locale::*;
    use crate::message::*;
    use crate::money::*;
    use crate::negotiate::*;
    use crate::number::*;
    use crate::plural::*;
    use crate::text::*;
    use std::cmp::Ordering;

    #[test]
    fn test_locale_resolution_and_numbers() {
        assert_eq!(resolve_locale("es_AR").tag, "es-ES");
        assert_eq!(resolve_locale("pt").tag, "pt-BR");
        assert_eq!(resolve_locale("unknown").tag, "en-US");
        assert_eq!(supported_locales().len(), 13);

        assert_eq!(
            format_decimal(resolve_locale("en-IN"), 1234567.89, 2, 2),
            "12,34,567.89"
        );
        assert_eq!(
            format_decimal(resolve_locale("de-CH"), 1234.5, 2, 2),
            "1\u{2019}234.50"
        );
        assert_eq!(
            format_decimal(resolve_locale("fr-FR"), 1234.56, 2, 2),
            "1\u{202f}234,56"
        );
        assert_eq!(format_int(resolve_locale("es-ES"), 1234), "1234");
        assert_eq!(format_int(resolve_locale("es-ES"), 12345), "12.345");
        assert_eq!(
            format_percent(resolve_locale("fr-FR"), 0.125, 1),
            "12,5\u{202f}%"
        );
        assert_eq!(
            format_percent(resolve_locale("de-DE"), 0.125, 1),
            "12,5\u{a0}%"
        );
        assert_eq!(format_percent(resolve_locale("en-US"), 0.125, 1), "12.5%");
        assert!(
            (parse_decimal(resolve_locale("de-DE"), "1.234,56").unwrap() - 1234.56).abs() < 1e-9
        );
    }

    #[test]
    fn test_exact_money_arithmetic_allocation_conversion_and_formatting() {
        let eur = money_parse("1234.56", "EUR").unwrap();
        assert_eq!(
            money_format(resolve_locale("es-ES"), &eur, MoneyStyle::Symbol),
            "1234,56\u{a0}€"
        );
        assert_eq!(
            money_format(
                resolve_locale("es-ES"),
                &money_parse("12345.67", "EUR").unwrap(),
                MoneyStyle::Symbol
            ),
            "12.345,67\u{a0}€"
        );
        assert_eq!(
            money_format(resolve_locale("fr-FR"), &eur, MoneyStyle::Symbol),
            "1\u{202f}234,56\u{a0}€"
        );
        assert_eq!(
            money_format(resolve_locale("de-DE"), &eur, MoneyStyle::Symbol),
            "1.234,56\u{a0}€"
        );
        assert_eq!(
            money_format(resolve_locale("it-IT"), &eur, MoneyStyle::Symbol),
            "1.234,56\u{a0}€"
        );

        let usd = money_parse("1234.56", "USD").unwrap();
        assert_eq!(
            money_format(resolve_locale("en-US"), &usd, MoneyStyle::Symbol),
            "$1,234.56"
        );
        assert_eq!(
            money_format(
                resolve_locale("en-US"),
                &money_neg(&usd).unwrap(),
                MoneyStyle::Symbol
            ),
            "-$1,234.56"
        );
        assert_eq!(
            money_format(
                resolve_locale("en-GB"),
                &money_parse("1234.56", "GBP").unwrap(),
                MoneyStyle::Symbol
            ),
            "£1,234.56"
        );
        assert_eq!(
            money_format(
                resolve_locale("en-IN"),
                &money_parse("1234567.89", "INR").unwrap(),
                MoneyStyle::Symbol
            ),
            "₹12,34,567.89"
        );
        assert_eq!(
            money_format(
                resolve_locale("de-CH"),
                &money_parse("1234.56", "CHF").unwrap(),
                MoneyStyle::Symbol
            ),
            "CHF\u{a0}1\u{2019}234.56"
        );
        assert_eq!(
            money_format(
                resolve_locale("pt-BR"),
                &money_parse("1234.56", "BRL").unwrap(),
                MoneyStyle::Symbol
            ),
            "R$\u{a0}1.234,56"
        );
        assert_eq!(
            money_format(
                resolve_locale("ja-JP"),
                &money_parse("1235", "JPY").unwrap(),
                MoneyStyle::Symbol
            ),
            "￥1,235"
        );
        assert_eq!(
            money_format(
                resolve_locale("zh-CN"),
                &money_parse("1234.56", "CNY").unwrap(),
                MoneyStyle::Symbol
            ),
            "¥1,234.56"
        );
        assert_eq!(
            money_format(resolve_locale("en-US"), &usd, MoneyStyle::Name),
            "1,234.56 US dollars"
        );

        // Reject excess fractional digits & currency mismatch
        assert!(money_parse("1.005", "EUR").is_err());
        assert!(money_add(&eur, &usd).is_err());

        // Half-even rounding: 0.05 * 0.5 = 0.025 -> 0.02; 0.07 * 0.5 = 0.035 -> 0.04
        assert_eq!(
            money_mul(&money_from_minor(5, "EUR").unwrap(), "0.5")
                .unwrap()
                .minor(),
            2
        );
        assert_eq!(
            money_mul(&money_from_minor(7, "EUR").unwrap(), "0.5")
                .unwrap()
                .minor(),
            4
        );

        // Lossless allocation
        let parts = money_allocate(&money_parse("100.00", "EUR").unwrap(), &[1, 1, 1]).unwrap();
        assert_eq!(
            parts.iter().map(|m| m.minor()).collect::<Vec<_>>(),
            vec![3334, 3333, 3333]
        );

        // Cross-scale conversion: USD (2 digits) -> JPY (0 digits) and EUR (2) -> KWD (3)
        let jpy = money_convert(&money_parse("10.00", "USD").unwrap(), "150.25", "JPY").unwrap();
        assert_eq!(money_to_decimal_string(&jpy), "1502");
        let kwd = money_convert(&money_parse("10.00", "EUR").unwrap(), "0.335", "KWD").unwrap();
        assert_eq!(money_to_decimal_string(&kwd), "3.350");
    }

    #[test]
    fn test_datetime_dst_leap_years_and_cldr_formats() {
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(1900));
        assert!(is_leap_year(2000));
        assert!(parse_iso8601("2024-02-29").is_ok());
        assert!(parse_iso8601("2026-02-29").is_err());

        // DST transition edges
        assert_eq!(
            tz_offset_minutes(
                "Europe/Madrid",
                parse_iso8601("2026-03-29T00:59:59Z").unwrap()
            )
            .unwrap(),
            60
        );
        assert_eq!(
            tz_offset_minutes(
                "Europe/Madrid",
                parse_iso8601("2026-03-29T01:00:00Z").unwrap()
            )
            .unwrap(),
            120
        );
        assert_eq!(
            tz_offset_minutes(
                "America/New_York",
                parse_iso8601("2026-03-08T06:59:59Z").unwrap()
            )
            .unwrap(),
            -300
        );
        assert_eq!(
            tz_offset_minutes(
                "America/New_York",
                parse_iso8601("2026-03-08T07:00:00Z").unwrap()
            )
            .unwrap(),
            -240
        );
        assert_eq!(
            tz_offset_minutes(
                "America/New_York",
                parse_iso8601("2026-11-01T05:59:59Z").unwrap()
            )
            .unwrap(),
            -240
        );
        assert_eq!(
            tz_offset_minutes(
                "America/New_York",
                parse_iso8601("2026-11-01T06:00:00Z").unwrap()
            )
            .unwrap(),
            -300
        );
        assert_eq!(
            tz_offset_minutes(
                "Australia/Sydney",
                parse_iso8601("2026-01-15T00:00:00Z").unwrap()
            )
            .unwrap(),
            660
        );

        let d = parse_iso8601("2026-12-04T14:59:16Z").unwrap();
        assert_eq!(
            format_date(resolve_locale("en-US"), d, "UTC", DateStyle::Long).unwrap(),
            "December 4, 2026"
        );
        assert_eq!(
            format_date(resolve_locale("en-US"), d, "UTC", DateStyle::Full).unwrap(),
            "Friday, December 4, 2026"
        );
        assert_eq!(
            format_date(resolve_locale("en-GB"), d, "UTC", DateStyle::Short).unwrap(),
            "04/12/2026"
        );
        assert_eq!(
            format_date(resolve_locale("es-ES"), d, "UTC", DateStyle::Long).unwrap(),
            "4 de diciembre de 2026"
        );
        assert_eq!(
            format_date(resolve_locale("es-ES"), d, "UTC", DateStyle::Full).unwrap(),
            "viernes, 4 de diciembre de 2026"
        );
        assert_eq!(
            format_date(resolve_locale("fr-FR"), d, "UTC", DateStyle::Long).unwrap(),
            "4 décembre 2026"
        );
        assert_eq!(
            format_date(resolve_locale("de-DE"), d, "UTC", DateStyle::Long).unwrap(),
            "4. Dezember 2026"
        );
        assert_eq!(
            format_date(resolve_locale("ja-JP"), d, "UTC", DateStyle::Full).unwrap(),
            "2026年12月4日金曜日"
        );
        assert_eq!(
            format_date(resolve_locale("zh-CN"), d, "UTC", DateStyle::Full).unwrap(),
            "2026年12月4日星期五"
        );

        // Clamp Jan 31 + 1 month -> Feb 28
        let jan31 = parse_iso8601("2026-01-31T12:00:00Z").unwrap();
        let feb28 = add_months(jan31, 1, "UTC").unwrap();
        assert!(format_iso8601(feb28, 0).starts_with("2026-02-28T12:00:00"));

        assert_eq!(
            relative_time(resolve_locale("es-ES"), -3 * 86400),
            "hace 3 días"
        );
        assert_eq!(
            relative_time(resolve_locale("en-US"), 3 * 86400),
            "in 3 days"
        );
        assert_eq!(relative_time(resolve_locale("ja-JP"), 3 * 86400), "3 日後");
    }

    #[test]
    fn test_plurals_messages_negotiate_and_text() {
        assert_eq!(plural_category("en", "1"), PluralCategory::One);
        assert_eq!(plural_category("en", "1.0"), PluralCategory::Other);
        assert_eq!(plural_category("fr", "1.5"), PluralCategory::One);
        assert_eq!(plural_category("ru", "21"), PluralCategory::One);
        assert_eq!(plural_category("ru", "22"), PluralCategory::Few);
        assert_eq!(plural_category("ru", "25"), PluralCategory::Many);

        let set = CatalogSet::from_json_files(&[
            ("en", r#"{"errors":{"not_found":"Pet {id} not found"},"count":"{n, plural, =0 {none} one {# pet} other {# pets}}"}"#),
            ("es", r#"{"errors":{"not_found":"Mascota {id} no encontrada"}}"#),
        ])
        .unwrap();
        assert_eq!(
            set.translate(
                "es-MX",
                "errors.not_found",
                &[("id", ArgValue::Str("p1".into()))]
            )
            .unwrap(),
            "Mascota p1 no encontrada"
        );
        // Falls back to default 'en' for key missing in 'es'
        assert_eq!(
            set.translate("es-ES", "count", &[("n", ArgValue::Int(1))])
                .unwrap(),
            "1 pet"
        );

        assert_eq!(
            negotiate_language("fr-CA;q=0.9, en;q=0.8", &["en", "fr"], "en"),
            "fr"
        );
        assert_eq!(upper("tr", "istanbul"), "İSTANBUL");
        assert_eq!(collate_cmp("es", "nube", "ñandú"), Ordering::Less);
        assert_eq!(collate_cmp("es", "ñandú", "oso"), Ordering::Less);
        assert_eq!(truncate_chars("こんにちは世界", 4), "こんに…");
    }
}
