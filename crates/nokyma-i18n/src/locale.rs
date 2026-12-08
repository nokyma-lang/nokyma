//! CLDR-derived locale metadata and BCP 47 fallback resolution.

/// Digit grouping strategy for integer parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grouping {
    /// Standard 3-digit grouping (`1,234,567`).
    Standard3,
    /// Indian grouping: 3 digits then pairs of 2 (`12,34,567`).
    Indian,
}

/// Currency symbol/code placement relative to the formatted amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrencyPosition {
    /// Before the number with no space (`$1,234.56`).
    Prefix,
    /// Before the number separated by NBSP (`R$\u{a0}1.234,56`, `CHF\u{a0}1’234.56`).
    PrefixSpace,
    /// After the number separated by NBSP (`1.234,56\u{a0}€`).
    SuffixSpace,
}

/// Static locale profile for numbers, currency, dates, and times.
#[derive(Debug, Clone, Copy)]
pub struct Locale {
    pub tag: &'static str,
    pub language: &'static str,
    pub decimal: &'static str,
    pub group: &'static str,
    pub grouping: Grouping,
    pub min_grouping_digits: u8,
    pub percent_space: &'static str,
    pub currency_pos: CurrencyPosition,
    pub own_currency: &'static str,
    pub use_12h: bool,
    pub am_label: &'static str,
    pub pm_label: &'static str,
    pub first_day_of_week: u32,
    pub months_wide: [&'static str; 12],
    pub months_abbr: [&'static str; 12],
    pub weekdays_wide: [&'static str; 7],
    pub weekdays_abbr: [&'static str; 7],
    pub date_short: &'static str,
    pub date_medium: &'static str,
    pub date_long: &'static str,
    pub date_full: &'static str,
    pub time_short: &'static str,
    pub time_medium: &'static str,
    pub datetime_join: &'static str,
}

const EN_MONTHS_W: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const EN_MONTHS_A: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const EN_WEEK_W: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const EN_WEEK_A: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

const ES_MONTHS_W: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];
const ES_MONTHS_A: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
];
const ES_WEEK_W: [&str; 7] = [
    "domingo",
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
];
const ES_WEEK_A: [&str; 7] = ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"];

const FR_MONTHS_W: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];
const FR_MONTHS_A: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];
const FR_WEEK_W: [&str; 7] = [
    "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
];
const FR_WEEK_A: [&str; 7] = ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."];

const DE_MONTHS_W: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];
const DE_MONTHS_A: [&str; 12] = [
    "Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez.",
];
const DE_WEEK_W: [&str; 7] = [
    "Sonntag",
    "Montag",
    "Dienstag",
    "Mittwoch",
    "Donnerstag",
    "Freitag",
    "Samstag",
];
const DE_WEEK_A: [&str; 7] = ["So.", "Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa."];

const PT_MONTHS_W: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];
const PT_MONTHS_A: [&str; 12] = [
    "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez.",
];
const PT_WEEK_W: [&str; 7] = [
    "domingo",
    "segunda-feira",
    "terça-feira",
    "quarta-feira",
    "quinta-feira",
    "sexta-feira",
    "sábado",
];
const PT_WEEK_A: [&str; 7] = ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."];

const IT_MONTHS_W: [&str; 12] = [
    "gennaio",
    "febbraio",
    "marzo",
    "aprile",
    "maggio",
    "giugno",
    "luglio",
    "agosto",
    "settembre",
    "ottobre",
    "novembre",
    "dicembre",
];
const IT_MONTHS_A: [&str; 12] = [
    "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic",
];
const IT_WEEK_W: [&str; 7] = [
    "domenica",
    "lunedì",
    "martedì",
    "mercoledì",
    "giovedì",
    "venerdì",
    "sabato",
];
const IT_WEEK_A: [&str; 7] = ["dom", "lun", "mar", "mer", "gio", "ven", "sab"];

const JA_MONTHS_W: [&str; 12] = [
    "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
];
const JA_WEEK_W: [&str; 7] = [
    "日曜日",
    "月曜日",
    "火曜日",
    "水曜日",
    "木曜日",
    "金曜日",
    "土曜日",
];
const JA_WEEK_A: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];

const ZH_MONTHS_W: [&str; 12] = [
    "一月",
    "二月",
    "三月",
    "四月",
    "五月",
    "六月",
    "七月",
    "八月",
    "九月",
    "十月",
    "十一月",
    "十二月",
];
const ZH_MONTHS_A: [&str; 12] = [
    "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
];
const ZH_WEEK_W: [&str; 7] = [
    "星期日",
    "星期一",
    "星期二",
    "星期三",
    "星期四",
    "星期五",
    "星期六",
];
const ZH_WEEK_A: [&str; 7] = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

pub static LOCALES: &[Locale] = &[
    Locale {
        tag: "en-US",
        language: "en",
        decimal: ".",
        group: ",",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "",
        currency_pos: CurrencyPosition::Prefix,
        own_currency: "USD",
        use_12h: true,
        am_label: "AM",
        pm_label: "PM",
        first_day_of_week: 0,
        months_wide: EN_MONTHS_W,
        months_abbr: EN_MONTHS_A,
        weekdays_wide: EN_WEEK_W,
        weekdays_abbr: EN_WEEK_A,
        date_short: "M/d/yy",
        date_medium: "MMM d, yyyy",
        date_long: "MMMM d, yyyy",
        date_full: "EEEE, MMMM d, yyyy",
        time_short: "h:mm\u{202f}a",
        time_medium: "h:mm:ss\u{202f}a",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "en-GB",
        language: "en",
        decimal: ".",
        group: ",",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "",
        currency_pos: CurrencyPosition::Prefix,
        own_currency: "GBP",
        use_12h: false,
        am_label: "am",
        pm_label: "pm",
        first_day_of_week: 1,
        months_wide: EN_MONTHS_W,
        months_abbr: EN_MONTHS_A,
        weekdays_wide: EN_WEEK_W,
        weekdays_abbr: EN_WEEK_A,
        date_short: "dd/MM/yyyy",
        date_medium: "d MMM yyyy",
        date_long: "d MMMM yyyy",
        date_full: "EEEE, d MMMM yyyy",
        time_short: "HH:mm",
        time_medium: "HH:mm:ss",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "en-IN",
        language: "en",
        decimal: ".",
        group: ",",
        grouping: Grouping::Indian,
        min_grouping_digits: 1,
        percent_space: "",
        currency_pos: CurrencyPosition::Prefix,
        own_currency: "INR",
        use_12h: true,
        am_label: "am",
        pm_label: "pm",
        first_day_of_week: 0,
        months_wide: EN_MONTHS_W,
        months_abbr: EN_MONTHS_A,
        weekdays_wide: EN_WEEK_W,
        weekdays_abbr: EN_WEEK_A,
        date_short: "dd/MM/yy",
        date_medium: "dd-MMM-yyyy",
        date_long: "d MMMM yyyy",
        date_full: "EEEE, d MMMM yyyy",
        time_short: "h:mm\u{202f}a",
        time_medium: "h:mm:ss\u{202f}a",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "es-ES",
        language: "es",
        decimal: ",",
        group: ".",
        grouping: Grouping::Standard3,
        min_grouping_digits: 2,
        percent_space: "\u{a0}",
        currency_pos: CurrencyPosition::SuffixSpace,
        own_currency: "EUR",
        use_12h: false,
        am_label: "a. m.",
        pm_label: "p. m.",
        first_day_of_week: 1,
        months_wide: ES_MONTHS_W,
        months_abbr: ES_MONTHS_A,
        weekdays_wide: ES_WEEK_W,
        weekdays_abbr: ES_WEEK_A,
        date_short: "d/M/yy",
        date_medium: "d MMM yyyy",
        date_long: "d 'de' MMMM 'de' yyyy",
        date_full: "EEEE, d 'de' MMMM 'de' yyyy",
        time_short: "H:mm",
        time_medium: "H:mm:ss",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "es-MX",
        language: "es",
        decimal: ".",
        group: ",",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "",
        currency_pos: CurrencyPosition::Prefix,
        own_currency: "MXN",
        use_12h: false,
        am_label: "a. m.",
        pm_label: "p. m.",
        first_day_of_week: 0,
        months_wide: ES_MONTHS_W,
        months_abbr: ES_MONTHS_A,
        weekdays_wide: ES_WEEK_W,
        weekdays_abbr: ES_WEEK_A,
        date_short: "dd/MM/yy",
        date_medium: "d MMM yyyy",
        date_long: "d 'de' MMMM 'de' yyyy",
        date_full: "EEEE, d 'de' MMMM 'de' yyyy",
        time_short: "H:mm",
        time_medium: "H:mm:ss",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "fr-FR",
        language: "fr",
        decimal: ",",
        group: "\u{202f}",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "\u{202f}",
        currency_pos: CurrencyPosition::SuffixSpace,
        own_currency: "EUR",
        use_12h: false,
        am_label: "AM",
        pm_label: "PM",
        first_day_of_week: 1,
        months_wide: FR_MONTHS_W,
        months_abbr: FR_MONTHS_A,
        weekdays_wide: FR_WEEK_W,
        weekdays_abbr: FR_WEEK_A,
        date_short: "dd/MM/yyyy",
        date_medium: "d MMM yyyy",
        date_long: "d MMMM yyyy",
        date_full: "EEEE d MMMM yyyy",
        time_short: "HH:mm",
        time_medium: "HH:mm:ss",
        datetime_join: "{date} à {time}",
    },
    Locale {
        tag: "de-DE",
        language: "de",
        decimal: ",",
        group: ".",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "\u{a0}",
        currency_pos: CurrencyPosition::SuffixSpace,
        own_currency: "EUR",
        use_12h: false,
        am_label: "AM",
        pm_label: "PM",
        first_day_of_week: 1,
        months_wide: DE_MONTHS_W,
        months_abbr: DE_MONTHS_A,
        weekdays_wide: DE_WEEK_W,
        weekdays_abbr: DE_WEEK_A,
        date_short: "dd.MM.yy",
        date_medium: "dd.MM.yyyy",
        date_long: "d. MMMM yyyy",
        date_full: "EEEE, d. MMMM yyyy",
        time_short: "HH:mm",
        time_medium: "HH:mm:ss",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "de-CH",
        language: "de",
        decimal: ".",
        group: "\u{2019}",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "\u{a0}",
        currency_pos: CurrencyPosition::PrefixSpace,
        own_currency: "CHF",
        use_12h: false,
        am_label: "AM",
        pm_label: "PM",
        first_day_of_week: 1,
        months_wide: DE_MONTHS_W,
        months_abbr: DE_MONTHS_A,
        weekdays_wide: DE_WEEK_W,
        weekdays_abbr: DE_WEEK_A,
        date_short: "dd.MM.yy",
        date_medium: "dd.MM.yyyy",
        date_long: "d. MMMM yyyy",
        date_full: "EEEE, d. MMMM yyyy",
        time_short: "HH:mm",
        time_medium: "HH:mm:ss",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "pt-BR",
        language: "pt",
        decimal: ",",
        group: ".",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "",
        currency_pos: CurrencyPosition::PrefixSpace,
        own_currency: "BRL",
        use_12h: false,
        am_label: "AM",
        pm_label: "PM",
        first_day_of_week: 0,
        months_wide: PT_MONTHS_W,
        months_abbr: PT_MONTHS_A,
        weekdays_wide: PT_WEEK_W,
        weekdays_abbr: PT_WEEK_A,
        date_short: "dd/MM/yyyy",
        date_medium: "d 'de' MMM 'de' yyyy",
        date_long: "d 'de' MMMM 'de' yyyy",
        date_full: "EEEE, d 'de' MMMM 'de' yyyy",
        time_short: "HH:mm",
        time_medium: "HH:mm:ss",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "pt-PT",
        language: "pt",
        decimal: ",",
        group: "\u{a0}",
        grouping: Grouping::Standard3,
        min_grouping_digits: 2,
        percent_space: "",
        currency_pos: CurrencyPosition::SuffixSpace,
        own_currency: "EUR",
        use_12h: false,
        am_label: "AM",
        pm_label: "PM",
        first_day_of_week: 1,
        months_wide: PT_MONTHS_W,
        months_abbr: PT_MONTHS_A,
        weekdays_wide: PT_WEEK_W,
        weekdays_abbr: PT_WEEK_A,
        date_short: "dd/MM/yy",
        date_medium: "dd/MM/yyyy",
        date_long: "d 'de' MMMM 'de' yyyy",
        date_full: "EEEE, d 'de' MMMM 'de' yyyy",
        time_short: "HH:mm",
        time_medium: "HH:mm:ss",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "it-IT",
        language: "it",
        decimal: ",",
        group: ".",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "",
        currency_pos: CurrencyPosition::SuffixSpace,
        own_currency: "EUR",
        use_12h: false,
        am_label: "AM",
        pm_label: "PM",
        first_day_of_week: 1,
        months_wide: IT_MONTHS_W,
        months_abbr: IT_MONTHS_A,
        weekdays_wide: IT_WEEK_W,
        weekdays_abbr: IT_WEEK_A,
        date_short: "dd/MM/yy",
        date_medium: "d MMM yyyy",
        date_long: "d MMMM yyyy",
        date_full: "EEEE d MMMM yyyy",
        time_short: "HH:mm",
        time_medium: "HH:mm:ss",
        datetime_join: "{date}, {time}",
    },
    Locale {
        tag: "ja-JP",
        language: "ja",
        decimal: ".",
        group: ",",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "",
        currency_pos: CurrencyPosition::Prefix,
        own_currency: "JPY",
        use_12h: false,
        am_label: "午前",
        pm_label: "午後",
        first_day_of_week: 0,
        months_wide: JA_MONTHS_W,
        months_abbr: JA_MONTHS_W,
        weekdays_wide: JA_WEEK_W,
        weekdays_abbr: JA_WEEK_A,
        date_short: "yyyy/MM/dd",
        date_medium: "yyyy/MM/dd",
        date_long: "yyyy'年'M'月'd'日'",
        date_full: "yyyy'年'M'月'd'日'EEEE",
        time_short: "H:mm",
        time_medium: "H:mm:ss",
        datetime_join: "{date} {time}",
    },
    Locale {
        tag: "zh-CN",
        language: "zh",
        decimal: ".",
        group: ",",
        grouping: Grouping::Standard3,
        min_grouping_digits: 1,
        percent_space: "",
        currency_pos: CurrencyPosition::Prefix,
        own_currency: "CNY",
        use_12h: false,
        am_label: "上午",
        pm_label: "下午",
        first_day_of_week: 0,
        months_wide: ZH_MONTHS_W,
        months_abbr: ZH_MONTHS_A,
        weekdays_wide: ZH_WEEK_W,
        weekdays_abbr: ZH_WEEK_A,
        date_short: "yyyy/M/d",
        date_medium: "yyyy'年'M'月'd'日'",
        date_long: "yyyy'年'M'月'd'日'",
        date_full: "yyyy'年'M'月'd'日'EEEE",
        time_short: "HH:mm",
        time_medium: "HH:mm:ss",
        datetime_join: "{date} {time}",
    },
];

/// Resolves any BCP 47 / POSIX locale tag (case-insensitive, `-` or `_`) to a supported [`Locale`].
///
/// Fallback chain: exact tag -> default region for base language -> `en-US`.
///
/// ```rust
/// use nokyma_i18n::locale::resolve_locale;
/// assert_eq!(resolve_locale("es_AR").tag, "es-ES");
/// assert_eq!(resolve_locale("pt").tag, "pt-BR");
/// assert_eq!(resolve_locale("xx-YY").tag, "en-US");
/// ```
pub fn resolve_locale(tag: &str) -> &'static Locale {
    let cleaned = tag.trim().split(['.', '@']).next().unwrap_or("");
    let norm = cleaned.replace('_', "-");
    if let Some(exact) = LOCALES.iter().find(|l| l.tag.eq_ignore_ascii_case(&norm)) {
        return exact;
    }
    let base = norm.split('-').next().unwrap_or("").to_ascii_lowercase();
    let default_tag = match base.as_str() {
        "en" => "en-US",
        "es" => "es-ES",
        "fr" => "fr-FR",
        "de" => "de-DE",
        "pt" => "pt-BR",
        "it" => "it-IT",
        "ja" => "ja-JP",
        "zh" => "zh-CN",
        _ => "en-US",
    };
    LOCALES
        .iter()
        .find(|l| l.tag == default_tag)
        .unwrap_or(&LOCALES[0])
}

/// Returns the list of all built-in locale tags.
pub fn supported_locales() -> Vec<&'static str> {
    LOCALES.iter().map(|l| l.tag).collect()
}
