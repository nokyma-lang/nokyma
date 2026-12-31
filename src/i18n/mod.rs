//! # Compiler internationalization (`i18n`) — stable diagnostic codes in 8 languages
//!
//! Every diagnostic emitted by `nokymac` carries a **stable code** (`NK0001`..`NK2999`) plus
//! positional arguments. The human message is rendered from per-language catalogs embedded in the
//! binary (`src/i18n/catalog/<lang>.json`), so tools and LLM agents can match on the code while
//! people read the message in their own language.
//!
//! - Supported languages: [`Lang::ALL`] (`en` default, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`).
//! - Resolution order ([`resolve_lang`]): explicit `--lang` > `NOKYMA_LANG` > `LC_ALL` >
//!   `LC_MESSAGES` > `LANG` > English.
//! - Runtime errors are produced as `"NKxxxx: <English message>"`; [`localize_runtime_error`]
//!   recovers the arguments from the English template and re-renders them in any language.
//!
//! ```rust
//! use nokymac::i18n::{render, Lang};
//!
//! let en = render("NK1201", &["tx".to_string()], Lang::En);
//! let es = render("NK1201", &["tx".to_string()], Lang::Es);
//! assert!(en.contains("'tx'") && en.to_lowercase().contains("consumed"));
//! assert!(es.contains("'tx'") && es.contains("consumida"));
//! ```

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

/// Languages supported by compiler diagnostics, `explain` and the Playground UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Es,
    Fr,
    De,
    Pt,
    It,
    Ja,
    Zh,
}

impl Lang {
    /// All embedded language catalogs (`en` default + `es` active; 6 extra locales frozen during Gate 1–2, #262).
    pub const ALL: [Lang; 8] = [
        Lang::En,
        Lang::Es,
        Lang::Fr,
        Lang::De,
        Lang::Pt,
        Lang::It,
        Lang::Ja,
        Lang::Zh,
    ];

    /// Active maintained diagnostic/UI languages until post-Gate 2 (#262): English (primary) & Spanish (secondary).
    pub const ACTIVE_GATE1_LANGS: [Lang; 2] = [Lang::En, Lang::Es];

    /// Returns `true` for the 6 extra locales temporarily frozen until post-Gate 2 (#262).
    pub fn is_frozen_surface(self) -> bool {
        !matches!(self, Lang::En | Lang::Es)
    }

    /// BCP 47 primary language subtag (`"en"`, `"es"`, ...).
    pub fn tag(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::Pt => "pt",
            Lang::It => "it",
            Lang::Ja => "ja",
            Lang::Zh => "zh",
        }
    }

    /// Parses tags such as `es`, `es-MX`, `pt_BR.UTF-8` or `zh-Hans`. Returns `None` for unknown
    /// languages and for `C` / `POSIX`.
    ///
    /// ```rust
    /// use nokymac::i18n::Lang;
    /// assert_eq!(Lang::from_tag("pt_BR.UTF-8"), Some(Lang::Pt));
    /// assert_eq!(Lang::from_tag("C"), None);
    /// ```
    pub fn from_tag(raw: &str) -> Option<Lang> {
        let primary = raw
            .trim()
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.tag() == primary)
    }
}

/// Resolves the active diagnostic language: explicit flag > `NOKYMA_LANG` > `LC_ALL` >
/// `LC_MESSAGES` > `LANG` > English.
pub fn resolve_lang(explicit: Option<&str>) -> Lang {
    if let Some(l) = explicit.and_then(Lang::from_tag) {
        return l;
    }
    for var in ["NOKYMA_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            if v.trim().is_empty() {
                continue;
            }
            // The first non-empty variable decides (POSIX semantics); unknown => English.
            return Lang::from_tag(&v).unwrap_or(Lang::En);
        }
    }
    Lang::En
}

/// One localized catalog entry: short title, message template (`{0}`, `{1}`...) and help text.
#[derive(Debug, Clone, Default)]
pub struct CatalogEntry {
    pub title: String,
    pub message: String,
    pub help: String,
}

/// Language-neutral, compiler-verified examples attached to a code (`nokymac explain`).
#[derive(Debug, Clone, Default)]
pub struct CodeExample {
    pub bad: String,
    pub good: String,
}

const CATALOG_SOURCES: [(Lang, &str); 8] = [
    (Lang::En, include_str!("catalog/en.json")),
    (Lang::Es, include_str!("catalog/es.json")),
    (Lang::Fr, include_str!("catalog/fr.json")),
    (Lang::De, include_str!("catalog/de.json")),
    (Lang::Pt, include_str!("catalog/pt.json")),
    (Lang::It, include_str!("catalog/it.json")),
    (Lang::Ja, include_str!("catalog/ja.json")),
    (Lang::Zh, include_str!("catalog/zh.json")),
];

const EXAMPLES_SOURCE: &str = include_str!("catalog/examples.json");

type Catalogs = HashMap<Lang, BTreeMap<String, CatalogEntry>>;

fn catalogs() -> &'static Catalogs {
    static CATALOGS: OnceLock<Catalogs> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        let mut all = HashMap::new();
        for (lang, raw) in CATALOG_SOURCES {
            all.insert(lang, parse_catalog(raw).unwrap_or_default());
        }
        all
    })
}

fn examples() -> &'static BTreeMap<String, CodeExample> {
    static EXAMPLES: OnceLock<BTreeMap<String, CodeExample>> = OnceLock::new();
    EXAMPLES.get_or_init(|| {
        let mut out = BTreeMap::new();
        if let Ok(nokyma_json::JsonVal::Obj(map)) = nokyma_json::parse_json_str(EXAMPLES_SOURCE) {
            for (code, val) in map {
                if let nokyma_json::JsonVal::Obj(fields) = val {
                    let get = |k: &str| match fields.get(k) {
                        Some(nokyma_json::JsonVal::Str(s)) => s.clone(),
                        _ => String::new(),
                    };
                    out.insert(
                        code,
                        CodeExample {
                            bad: get("bad"),
                            good: get("good"),
                        },
                    );
                }
            }
        }
        out
    })
}

/// Parses a catalog JSON document `{"NK1001": {"t": title, "m": message, "h": help}, ...}`.
pub fn parse_catalog(raw: &str) -> Result<BTreeMap<String, CatalogEntry>, String> {
    let root = nokyma_json::parse_json_str(raw)?;
    let nokyma_json::JsonVal::Obj(map) = root else {
        return Err("catalog root must be a JSON object".into());
    };
    let mut out = BTreeMap::new();
    for (code, val) in map {
        if code.starts_with('_') {
            continue; // metadata keys such as "_lang"
        }
        let nokyma_json::JsonVal::Obj(fields) = val else {
            return Err(format!("catalog entry '{}' must be an object", code));
        };
        let get = |k: &str| match fields.get(k) {
            Some(nokyma_json::JsonVal::Str(s)) => s.clone(),
            _ => String::new(),
        };
        out.insert(
            code,
            CatalogEntry {
                title: get("t"),
                message: get("m"),
                help: get("h"),
            },
        );
    }
    Ok(out)
}

/// Looks up a catalog entry, falling back to English when the language lacks the code.
pub fn entry(code: &str, lang: Lang) -> Option<&'static CatalogEntry> {
    let cats = catalogs();
    cats.get(&lang)
        .and_then(|c| c.get(code))
        .filter(|e| !e.message.is_empty())
        .or_else(|| cats.get(&Lang::En).and_then(|c| c.get(code)))
}

/// Compiler-verified bad/good example for a code, if any.
pub fn example(code: &str) -> Option<&'static CodeExample> {
    examples().get(code)
}

/// All known diagnostic codes (from the canonical English catalog), sorted.
pub fn all_codes() -> Vec<&'static str> {
    catalogs()
        .get(&Lang::En)
        .map(|c| c.keys().map(|k| k.as_str()).collect())
        .unwrap_or_default()
}

/// Substitutes `{0}`..`{n}` placeholders in a template.
pub fn fill_template(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{'
            && let Some(end) = template[i + 1..].find('}')
        {
            let inner = &template[i + 1..i + 1 + end];
            if let Ok(idx) = inner.parse::<usize>() {
                out.push_str(args.get(idx).map(|s| s.as_str()).unwrap_or(""));
                i += end + 2;
                continue;
            }
        }
        let ch = template[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Renders the message of `code` in `lang` (falls back to English, then to the raw code).
pub fn render(code: &str, args: &[String], lang: Lang) -> String {
    match entry(code, lang) {
        Some(e) => fill_template(&e.message, args),
        None => format!("{} {}", code, args.join(" ")).trim().to_string(),
    }
}

/// Localized short title of a code.
pub fn title(code: &str, lang: Lang) -> Option<String> {
    entry(code, lang).map(|e| e.title.clone())
}

/// Localized help text of a code (empty strings become `None`).
pub fn help(code: &str, args: &[String], lang: Lang) -> Option<String> {
    entry(code, lang)
        .map(|e| fill_template(&e.help, args))
        .filter(|h| !h.is_empty())
}

/// Builds a runtime error string `"NKxxxx: <English message>"` that can be localized later.
pub fn rt(code: &str, args: &[String]) -> String {
    format!("{}: {}", code, render(code, args, Lang::En))
}

/// Splits `"NK2101: message"` into `("NK2101", "message")`.
pub fn split_code_prefix(msg: &str) -> Option<(&str, &str)> {
    let b = msg.as_bytes();
    if b.len() >= 8
        && &b[0..2] == b"NK"
        && b[2..6].iter().all(|c| c.is_ascii_digit())
        && &b[6..8] == b": "
    {
        Some((&msg[0..6], &msg[8..]))
    } else {
        None
    }
}

/// Recovers positional arguments from a message rendered with the English template of `code`.
pub fn parse_rendered(code: &str, rendered: &str) -> Option<Vec<String>> {
    let template = &entry(code, Lang::En)?.message;
    // Split template into literal pieces and placeholder indices.
    let mut pieces: Vec<String> = Vec::new();
    let mut slots: Vec<usize> = Vec::new();
    let mut cur = String::new();
    let mut rest = template.as_str();
    while let Some(pos) = rest.find('{') {
        let after = &rest[pos + 1..];
        if let Some(end) = after.find('}')
            && let Ok(idx) = after[..end].parse::<usize>()
        {
            cur.push_str(&rest[..pos]);
            pieces.push(std::mem::take(&mut cur));
            slots.push(idx);
            rest = &after[end + 1..];
            continue;
        }
        cur.push_str(&rest[..pos + 1]);
        rest = after;
    }
    cur.push_str(rest);
    pieces.push(cur);

    let mut text = rendered.strip_prefix(pieces[0].as_str())?;
    let max_idx = slots.iter().copied().max().map(|m| m + 1).unwrap_or(0);
    let mut args = vec![String::new(); max_idx];
    for (k, slot) in slots.iter().enumerate() {
        let next_lit = &pieces[k + 1];
        let value_end = if next_lit.is_empty() {
            if k + 1 == slots.len() {
                text.len()
            } else {
                return None;
            }
        } else if k + 1 == slots.len() {
            // Last literal must be a suffix of the remaining text.
            if !text.ends_with(next_lit.as_str()) {
                return None;
            }
            text.len() - next_lit.len()
        } else {
            text.find(next_lit.as_str())?
        };
        args[*slot] = text[..value_end].to_string();
        text = &text[value_end + next_lit.len()..];
    }
    if !text.is_empty() {
        return None;
    }
    Some(args)
}

/// High-level semantic category distinguishing domain values, driver infra, task aborts,
/// contract violations, capability denials, and VM invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeErrorCategory {
    DomainValue,
    DriverInfra,
    TaskAbort,
    ContractViolation,
    CapabilityDenied,
    VmInvariant,
}

impl RuntimeErrorCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DomainValue => "domain_value",
            Self::DriverInfra => "driver_infra",
            Self::TaskAbort => "task_abort",
            Self::ContractViolation => "contract_violation",
            Self::CapabilityDenied => "capability_denied",
            Self::VmInvariant => "vm_invariant",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "NK2101" => Self::ContractViolation,
            "NK2301" | "NK2504" => Self::CapabilityDenied,
            "NK2501" | "NK2502" | "NK2503" | "NK2505" | "NK2506" | "NK2507" | "NK2508" => {
                Self::DriverInfra
            }
            "NK2509" => Self::TaskAbort,
            "NK2201" | "NK2202" | "NK2401" | "NK2402" | "NK2403" => Self::VmInvariant,
            _ => Self::VmInvariant,
        }
    }
}

/// Structured, localized view of a runtime error string.
#[derive(Debug, Clone)]
pub struct LocalizedRuntimeError {
    pub code: String,
    pub category: &'static str,
    pub title: String,
    pub message: String,
    pub message_en: String,
    pub help: Option<String>,
}

/// Localizes a runtime error. Coded errors (`"NKxxxx: ..."`) are fully re-rendered in `lang`;
/// uncoded errors from native drivers or VM are classified (contract, capability, driver infra,
/// task abort, quota, div0...) and rendered in `lang`. All error text is secret-redacted first.
pub fn localize_runtime_error(raw: &str, lang: Lang) -> LocalizedRuntimeError {
    let safe_raw = crate::stdlib::failure::redact_secrets(raw);
    if let Some((code, english)) = split_code_prefix(&safe_raw) {
        let args = parse_rendered(code, english);
        let message = match &args {
            Some(a) => render(code, a, lang),
            None => english.to_string(),
        };
        let a = args.unwrap_or_default();
        return LocalizedRuntimeError {
            code: code.to_string(),
            category: RuntimeErrorCategory::from_code(code).as_str(),
            title: title(code, lang).unwrap_or_default(),
            message,
            message_en: english.to_string(),
            help: help(code, &a, lang),
        };
    }
    let (code, args) = classify_uncoded_runtime_with_args(&safe_raw);
    LocalizedRuntimeError {
        code: code.to_string(),
        category: RuntimeErrorCategory::from_code(code).as_str(),
        title: title(code, lang).unwrap_or_default(),
        message: render(code, &args, lang),
        message_en: render(code, &args, Lang::En),
        help: help(code, &args, lang),
    }
}

/// Maps uncoded native/VM runtime error texts to a stable code + extracted arguments.
pub fn classify_uncoded_runtime_with_args(raw: &str) -> (&'static str, Vec<String>) {
    if let Some(rest) = raw.strip_prefix("VIOLACIÓN DE CONTRATO: ") {
        return ("NK2101", vec![rest.to_string()]);
    }
    if let Some(rest) = raw.strip_prefix("Contract violation: ") {
        return ("NK2101", vec![rest.to_string()]);
    }
    let low = raw.to_lowercase();
    if low.contains("división por cero")
        || low.contains("módulo por cero")
        || low.contains("division by zero")
    {
        return ("NK2401", vec![]);
    }
    if low.contains("fuera de rango") || low.contains("out of bounds") {
        return ("NK2402", vec![raw.to_string()]);
    }
    if low.contains("presupuesto") || low.contains("step budget") {
        let num = raw
            .split_whitespace()
            .find(|w| w.chars().all(|c| c.is_ascii_digit()) && !w.is_empty())
            .unwrap_or("max");
        return ("NK2201", vec![num.to_string()]);
    }
    if low.contains("cuota") || low.contains("quota") {
        return ("NK2202", vec![raw.to_string()]);
    }
    if low.contains("cap")
        && (low.contains("violación")
            || low.contains("violation")
            || low.contains("no autorizado")
            || low.contains("not authorized"))
    {
        return ("NK2301", vec![raw.to_string()]);
    }
    if low.contains("task cancelled")
        || low.contains("task aborted")
        || low.contains("tarea cancelada")
        || low.contains("tarea abortada")
        || low.contains("cancelled by parent")
    {
        return ("NK2509", vec![raw.to_string()]);
    }
    if low.contains("pg_")
        || low.contains("postgresql")
        || low.contains("mongo")
        || low.contains("http")
        || low.contains("tcp_")
        || low.contains("sftp")
        || low.contains("email")
        || low.contains("kv_")
        || low.contains("queue_")
        || low.contains("fs_")
        || low.contains("timeout")
        || low.contains("timed out")
        || low.contains("connection refused")
        || low.contains("no such file")
    {
        use crate::stdlib::failure::ErrorKind;
        let code = match crate::stdlib::failure::classify_message(raw) {
            ErrorKind::Timeout => "NK2501",
            ErrorKind::Unavailable => "NK2502",
            ErrorKind::AuthFailed => "NK2503",
            ErrorKind::PermissionDenied => "NK2504",
            ErrorKind::NotFound => "NK2505",
            ErrorKind::InvalidInput | ErrorKind::Malformed => "NK2506",
            ErrorKind::Conflict | ErrorKind::AmbiguousWrite => "NK2507",
            ErrorKind::ResourceExhausted => "NK2508",
            ErrorKind::Internal => "NK2900",
        };
        if code != "NK2900" {
            return (code, vec![raw.to_string()]);
        }
    }
    ("NK2900", vec![raw.to_string()])
}

/// Maps uncoded native error texts (Spanish or English) to a generic runtime code.
pub fn classify_uncoded_runtime(raw: &str) -> &'static str {
    classify_uncoded_runtime_with_args(raw).0
}

fn extract_quoted(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find('\'') {
        let after = &rest[start + 1..];
        if let Some(end) = after.find('\'') {
            out.push(after[..end].to_string());
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    out
}

/// Maps static frontend/typecheck errors to a stable `NKxxxx` code and positional arguments so
/// diagnostics render cleanly in all 8 languages while preserving existing internal messages.
pub fn classify_static_error(phase: &str, raw: &str) -> Option<(&'static str, Vec<String>)> {
    let quoted = extract_quoted(raw);
    match phase {
        "lex" => Some((
            "NK0001",
            vec![quoted.first().cloned().unwrap_or_else(|| raw.to_string())],
        )),
        "parse" => {
            if raw.contains("identificador") {
                Some(("NK0102", vec![]))
            } else if raw.contains("import") && raw.contains("comillas") {
                Some(("NK0105", vec![]))
            } else if raw.contains("interface") && raw.contains("struct") {
                Some(("NK0104", vec![]))
            } else if raw.contains("LValue") {
                Some(("NK0106", vec![]))
            } else if let Some(rest) = raw.strip_prefix("Token inesperado: ") {
                Some(("NK0103", vec![rest.to_string()]))
            } else if let Some(rest) = raw.strip_prefix("Se esperaba ") {
                Some(("NK0101", vec![rest.to_string()]))
            } else {
                Some(("NK0103", vec![raw.to_string()]))
            }
        }
        "io" => Some((
            "NK0201",
            vec![quoted.first().cloned().unwrap_or_default(), raw.to_string()],
        )),
        "module" => {
            if raw.contains("circular") || raw.contains("Circular") {
                Some((
                    "NK0202",
                    vec![quoted.first().cloned().unwrap_or_else(|| raw.to_string())],
                ))
            } else {
                Some((
                    "NK0203",
                    vec![quoted.first().cloned().unwrap_or_default(), raw.to_string()],
                ))
            }
        }
        "pkg_policy" => Some((
            "NK0203",
            vec![quoted.first().cloned().unwrap_or_default(), raw.to_string()],
        )),
        "typecheck" => {
            if raw.contains("use-after-move") {
                Some(("NK1201", vec![quoted.first().cloned().unwrap_or_default()]))
            } else if raw.contains("Conflicto de ownership") {
                let root = quoted.first().cloned().unwrap_or_else(|| "?".into());
                Some(("NK1211", vec![root]))
            } else if raw.contains("let _ =") {
                let res = quoted.first().cloned().unwrap_or_else(|| "unique".into());
                Some(("NK1203", vec![res]))
            } else if raw.contains("declara dos calificadores") {
                Some(("NK1209", vec![quoted.first().cloned().unwrap_or_default()]))
            } else if raw.contains("no se puede mover un campo")
                || raw.contains("desestructurar con 'match'")
            {
                let detail = quoted.first().cloned().unwrap_or_else(|| "borrow".into());
                Some(("NK1208", vec![detail]))
            } else if raw.contains("no se puede promover")
                || raw.contains("no puede promocionarse")
                || raw.contains("no se puede convertir un préstamo compartido")
            {
                let kind = if raw.contains("borrow mut") {
                    "borrow -> borrow mut"
                } else {
                    "borrow -> owned"
                };
                Some(("NK1207", vec![kind.into()]))
            } else if raw.contains("closure no puede capturar") && raw.contains("unique") {
                Some(("NK1210", vec![quoted.first().cloned().unwrap_or_default()]))
            } else if raw.contains("Error de ownership:")
                || raw.contains("derivado de un préstamo")
                || (raw.contains("closure no puede capturar") && raw.contains("borrow"))
            {
                let detail = quoted.first().cloned().unwrap_or_else(|| "borrow".into());
                Some(("NK1206", vec![detail]))
            } else if raw.contains("borrow") && raw.contains("unique") {
                Some(("NK1202", vec![]))
            } else if raw.contains("consume dentro de un bucle") {
                Some(("NK1204", vec![quoted.first().cloned().unwrap_or_default()]))
            } else if raw.contains("inmutabilidad") {
                let v = quoted
                    .iter()
                    .find(|q| *q != ".push()")
                    .cloned()
                    .unwrap_or_default();
                Some(("NK1205", vec![v]))
            } else if raw.contains("Share-Nothing") {
                Some((
                    "NK1301",
                    vec![quoted.first().cloned().unwrap_or_else(|| "borrow".into())],
                ))
            } else if raw.contains("Match no exhaustivo") {
                let target = quoted.first().cloned().unwrap_or_else(|| "value".into());
                let missing = if let (Some(l), Some(r)) = (raw.find('['), raw.rfind(']'))
                    && l < r
                {
                    raw[l..=r].to_string()
                } else {
                    "'_'".to_string()
                };
                Some(("NK1401", vec![target, missing]))
            } else if raw.contains("no existe en el tipo suma") {
                Some((
                    "NK1402",
                    vec![
                        quoted.first().cloned().unwrap_or_default(),
                        quoted.get(1).cloned().unwrap_or_default(),
                    ],
                ))
            } else if raw.contains("La variante") && raw.contains("espera") {
                let full = quoted.first().cloned().unwrap_or_default();
                let mut sp = full.split("::");
                let en = sp.next().unwrap_or("").to_string();
                let va = sp.next().unwrap_or("").to_string();
                let nums: Vec<String> = raw
                    .split_whitespace()
                    .filter(|w| w.chars().all(|c| c.is_ascii_digit()) && !w.is_empty())
                    .map(|s| s.to_string())
                    .collect();
                Some((
                    "NK1403",
                    vec![
                        en,
                        va,
                        nums.first().cloned().unwrap_or_default(),
                        nums.get(1).cloned().unwrap_or_else(|| "?".into()),
                    ],
                ))
            } else if raw.contains("control de flujo") {
                Some((
                    "NK1501",
                    vec![
                        quoted
                            .first()
                            .cloned()
                            .unwrap_or_else(|| "break/continue".into()),
                    ],
                ))
            } else if raw.contains("http_json") && raw.contains("exige un") {
                Some((
                    "NK1009",
                    vec![
                        raw.split("encontrado ")
                            .nth(1)
                            .unwrap_or("unknown")
                            .to_string(),
                    ],
                ))
            } else if raw.contains("Falta implementar el método") {
                Some((
                    "NK1101",
                    vec![
                        quoted.first().cloned().unwrap_or_default(),
                        quoted.get(1).cloned().unwrap_or_default(),
                        quoted.get(2).cloned().unwrap_or_default(),
                    ],
                ))
            } else if raw.contains("Firma incompatible")
                || raw.contains("Tipo de retorno incompatible")
                || raw.contains("Tipo o calificador lineal incompatible")
            {
                let full = quoted.first().cloned().unwrap_or_default();
                let mut sp = full.split("::");
                Some((
                    "NK1102",
                    vec![
                        sp.next().unwrap_or("").to_string(),
                        sp.next().unwrap_or("").to_string(),
                        quoted.get(1).cloned().unwrap_or_default(),
                        raw.to_string(),
                    ],
                ))
            } else if raw.starts_with("Incompatibilidad de tipos.") {
                let exp = raw
                    .split("Esperado: ")
                    .nth(1)
                    .and_then(|s| s.split(", Encontrado: ").next())
                    .unwrap_or("?");
                let act = raw.split(", Encontrado: ").nth(1).unwrap_or("?");
                Some(("NK1001", vec![exp.to_string(), act.to_string()]))
            } else if raw.starts_with("Variable no declarada:") {
                Some(("NK1002", vec![quoted.first().cloned().unwrap_or_default()]))
            } else if raw.starts_with("Función no declarada") {
                Some(("NK1003", vec![quoted.first().cloned().unwrap_or_default()]))
            } else if raw.contains("espera") && raw.contains("argumento") {
                let nums: Vec<String> = raw
                    .split_whitespace()
                    .filter(|w| w.chars().all(|c| c.is_ascii_digit()) && !w.is_empty())
                    .map(|s| s.to_string())
                    .collect();
                Some((
                    "NK1004",
                    vec![
                        quoted.first().cloned().unwrap_or_default(),
                        nums.first().cloned().unwrap_or_default(),
                        nums.get(1).cloned().unwrap_or_default(),
                    ],
                ))
            } else if raw.starts_with("Struct no declarado:") {
                Some(("NK1005", vec![quoted.first().cloned().unwrap_or_default()]))
            } else if raw.starts_with("El campo") && raw.contains("no existe en el struct") {
                Some((
                    "NK1006",
                    vec![
                        quoted.first().cloned().unwrap_or_default(),
                        quoted.get(1).cloned().unwrap_or_default(),
                    ],
                ))
            } else if raw.starts_with("Falta el campo obligatorio") {
                Some((
                    "NK1007",
                    vec![
                        quoted.first().cloned().unwrap_or_default(),
                        quoted.get(1).cloned().unwrap_or_default(),
                    ],
                ))
            } else if raw.starts_with("El operador") {
                Some((
                    "NK1008",
                    vec![
                        quoted.first().cloned().unwrap_or_default(),
                        quoted.get(1).cloned().unwrap_or_else(|| raw.to_string()),
                    ],
                ))
            } else if raw.contains("Unused return value of pure function") {
                Some((
                    "NK1203",
                    vec![quoted.first().cloned().unwrap_or_else(|| "value".into())],
                ))
            } else if raw.contains("does not implement method")
                || raw.contains("Cannot call method")
            {
                Some((
                    "NK1003",
                    vec![
                        quoted
                            .get(1)
                            .or_else(|| quoted.first())
                            .cloned()
                            .unwrap_or_else(|| raw.to_string()),
                    ],
                ))
            } else if raw.contains("no es indexable")
                || raw.contains("Cannot index")
                || raw.contains("Indexing is only supported")
                || raw.contains("indexar")
            {
                Some(("NK1008", vec!["[]".into(), raw.to_string()]))
            } else {
                Some(("NK1001", vec!["valid expression".into(), raw.to_string()]))
            }
        }
        _ => None,
    }
}

/// Localized success message for `nokymac check`.
pub fn check_ok_message(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Check passed. Modules, interfaces, types, linear memory, concurrency, and contracts verified."
        }
        Lang::Es => {
            "Análisis superado. Módulos, interfaces, tipos, memoria lineal, concurrencia y contratos validados."
        }
        Lang::Fr => {
            "Vérification réussie. Modules, interfaces, types, mémoire linéaire, concurrence et contrats validés."
        }
        Lang::De => {
            "Prüfung bestanden. Module, Interfaces, Typen, linearer Speicher, Nebenläufigkeit und Verträge verifiziert."
        }
        Lang::Pt => {
            "Verificação concluída. Módulos, interfaces, tipos, memória linear, concorrência e contratos validados."
        }
        Lang::It => {
            "Verifica superata. Moduli, interfacce, tipi, memoria lineare, concorrenza e contratti validati."
        }
        Lang::Ja => {
            "検査に合格しました。モジュール・インターフェース・型・線形メモリ・並行性・契約が検証されました。"
        }
        Lang::Zh => "检查通过。模块、接口、类型、线性内存、并发和契约均已验证。",
    }
}

/// Human-readable symbol for a binary operator (used in diagnostics).
pub fn binop_symbol(op: &crate::frontend::ast::BinaryOp) -> &'static str {
    use crate::frontend::ast::BinaryOp::*;
    match op {
        Add => "+",
        Sub => "-",
        Mul => "*",
        Div => "/",
        Mod => "%",
        Eq => "==",
        Neq => "!=",
        Lt => "<",
        Lte => "<=",
        Gt => ">",
        Gte => ">=",
        And => "and",
        Or => "or",
    }
}

/// Pretty-prints a type expression the way it is written in Nokyma source code
/// (`Int`, `unique HttpReply`, `List[Mascota]`, `Channel[Int]`).
///
/// ```rust
/// use nokymac::frontend::ast::{LinearQualifier, TypeExpr};
/// use nokymac::i18n::type_to_string;
/// let t = TypeExpr::Simple { qualifier: Some(LinearQualifier::Unique), name: "HttpReply".into(), generics: vec![] };
/// assert_eq!(type_to_string(&t), "unique HttpReply");
/// ```
pub fn type_to_string(ty: &crate::frontend::ast::TypeExpr) -> String {
    use crate::frontend::ast::{LinearQualifier, TypeExpr};
    match ty {
        TypeExpr::Simple {
            qualifier,
            name,
            generics,
        } => {
            let q = match qualifier {
                Some(LinearQualifier::Unique) => "unique ",
                Some(LinearQualifier::Borrow) => "borrow ",
                Some(LinearQualifier::MutableBorrow) => "borrow mut ",
                None => "",
            };
            if generics.is_empty() {
                format!("{}{}", q, name)
            } else {
                let inner: Vec<String> = generics.iter().map(type_to_string).collect();
                format!("{}{}[{}]", q, name, inner.join(", "))
            }
        }
        TypeExpr::Channel(inner) => format!("Channel[{}]", type_to_string(inner)),
        TypeExpr::Fn { params, ret } => {
            let ps: Vec<String> = params.iter().map(type_to_string).collect();
            format!("Fn({}) -> {}", ps.join(", "), type_to_string(ret))
        }
        TypeExpr::Sum(variants) => variants
            .iter()
            .map(|v| {
                if v.parameters.is_empty() {
                    v.name.clone()
                } else {
                    let ps: Vec<String> = v.parameters.iter().map(type_to_string).collect();
                    format!("{}({})", v.name, ps.join(", "))
                }
            })
            .collect::<Vec<_>>()
            .join(" | "),
        TypeExpr::Product(fields) => {
            let fs: Vec<String> = fields
                .iter()
                .map(|f| format!("{}: {}", f.name, type_to_string(&f.type_expr)))
                .collect();
            format!("{{ {} }}", fs.join(", "))
        }
    }
}

/// JSON document describing a code for `nokymac explain --json` and the MCP/Playground APIs.
pub fn explain_json(code: &str, lang: Lang) -> Option<String> {
    let e = entry(code, lang)?;
    let ex = example(code).cloned().unwrap_or_default();
    let esc = nokyma_json::escape_json_str;
    Some(format!(
        "{{\"code\":{},\"lang\":\"{}\",\"title\":{},\"message\":{},\"help\":{},\"example_bad\":{},\"example_good\":{}}}",
        esc(code),
        lang.tag(),
        esc(&e.title),
        esc(&e.message),
        esc(&e.help),
        esc(&ex.bad),
        esc(&ex.good)
    ))
}
