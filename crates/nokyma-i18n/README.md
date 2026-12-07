# `nokyma-i18n`

Zero-dependency Rust internationalization crate for the **Nokyma** ecosystem.

## Features
- **13 CLDR locales**: `en-US`, `en-GB`, `en-IN`, `es-ES`, `es-MX`, `fr-FR`, `de-DE`, `de-CH`, `pt-BR`, `pt-PT`, `it-IT`, `ja-JP`, `zh-CN` with deterministic BCP 47 fallback (`es_AR -> es-ES`, `pt -> pt-BR`, unknown `-> en-US`).
- **Locale-aware numbers**: Standard 3-digit grouping, Indian 3-then-2 grouping (`12,34,567.89`), `min_grouping_digits` (`es-ES`, `pt-PT`), NBSP/NNBSP/apostrophe separators, and IEEE 754 **HALF-EVEN** rounding.
- **Exact ISO 4217 `Money`**: Signed `i64` minor units (never `f64`), 38 currencies (`0`, `2`, and `3` minor digits), `i128` HALF-EVEN multiplication/conversion, lossless largest-remainder allocation (`money_allocate`), and CLDR symbol/code/name formatting.
- **Dates & Time Zones**: Proleptic Gregorian calendar (Hinnant algorithms), strict ISO 8601 parsing/formatting, **22 IANA time zones** with EU/US/AU/NZ DST transitions, CLDR date/time presets & custom patterns, and localized relative time.
- **CLDR Plurals & ICU MessageFormat**: Decimal operand plural rules (`en`, `es`, `fr`, `de`, `pt-BR`/`pt-PT`, `it`, `ja`, `zh`, `ru`, `pl`, `ar`), `{n, plural, ...}`, `{g, select, ...}`, `{n, number}`, and JSON `CatalogSet` fallback resolution.
- **RFC 4647 `Accept-Language` Negotiation & Unicode Helpers**: `negotiate_language`, Turkish/Azeri casing, diacritic folding, Spanish `ñ`-aware collation, and safe char truncation.

## Known Limitations
- Current DST rules (EU, US, Australia, New Zealand) are applied uniformly across all years rather than tabulating historical pre-2007 legislative changes.
