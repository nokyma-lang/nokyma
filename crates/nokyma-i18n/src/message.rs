//! ICU MessageFormat subset (`{name}`, `{n, number}`, `{n, plural, ...}`, `{g, select, ...}`)
//! and JSON translation catalogs ([`Catalog`], [`CatalogSet`]) with BCP 47 fallback resolution.

use crate::locale::{Locale, resolve_locale};
use crate::number::{format_decimal, format_int};
use crate::plural::plural_category;
use std::collections::BTreeMap;

/// Typed placeholder argument passed to [`format_message`] or [`CatalogSet::translate`].
#[derive(Debug, Clone)]
pub enum ArgValue {
    Str(String),
    Int(i64),
    Float(f64),
}

impl ArgValue {
    fn as_display(&self, loc: &Locale) -> String {
        match self {
            ArgValue::Str(s) => s.clone(),
            ArgValue::Int(i) => i.to_string(),
            ArgValue::Float(f) => format_decimal(loc, *f, 0, 6),
        }
    }

    fn as_number_formatted(&self, loc: &Locale) -> String {
        match self {
            ArgValue::Int(i) => format_int(loc, *i),
            ArgValue::Float(f) => format_decimal(loc, *f, 0, 3),
            ArgValue::Str(s) => s
                .parse::<f64>()
                .map(|f| format_decimal(loc, f, 0, 3))
                .unwrap_or_else(|_| s.clone()),
        }
    }

    fn as_f64(&self) -> Result<f64, String> {
        match self {
            ArgValue::Int(i) => Ok(*i as f64),
            ArgValue::Float(f) => Ok(*f),
            ArgValue::Str(s) => s
                .parse::<f64>()
                .map_err(|_| format!("expected numeric argument, got '{}'", s)),
        }
    }

    fn as_str_key(&self) -> String {
        match self {
            ArgValue::Str(s) => s.clone(),
            ArgValue::Int(i) => i.to_string(),
            ArgValue::Float(f) => f.to_string(),
        }
    }
}

/// Formats an ICU-style message pattern with locale-aware numbers, plurals, and selects.
///
/// ```rust
/// use nokyma_i18n::{locale::resolve_locale, message::{format_message, ArgValue}};
/// let loc = resolve_locale("en-US");
/// let out = format_message(
///     loc,
///     "{n, plural, =0 {no pets} one {# pet} other {# pets}}",
///     &[("n", ArgValue::Int(3))],
/// ).unwrap();
/// assert_eq!(out, "3 pets");
/// ```
pub fn format_message(
    loc: &Locale,
    pattern: &str,
    args: &[(&str, ArgValue)],
) -> Result<String, String> {
    render_segment(loc, pattern, args, None)
}

fn render_segment(
    loc: &Locale,
    pattern: &str,
    args: &[(&str, ArgValue)],
    hash_replacement: Option<&str>,
) -> Result<String, String> {
    let mut out = String::with_capacity(pattern.len() + 16);
    let bytes = pattern.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(ch) = pattern[i..].chars().next() else {
            break;
        };
        if ch == '\'' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                out.push('\'');
                i += 2;
                continue;
            }
            if i + 1 < bytes.len() && matches!(bytes[i + 1], b'{' | b'}' | b'#') {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\'' {
                        if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                            out.push('\'');
                            i += 2;
                        } else {
                            i += 1;
                            break;
                        }
                    } else {
                        let Some(c) = pattern[i..].chars().next() else {
                            break;
                        };
                        out.push(c);
                        i += c.len_utf8();
                    }
                }
                continue;
            }
            out.push('\'');
            i += 1;
            continue;
        }
        if ch == '#' {
            if let Some(rep) = hash_replacement {
                out.push_str(rep);
            } else {
                out.push('#');
            }
            i += 1;
            continue;
        }
        if ch == '}' {
            return Err(format!("unexpected '}}' at byte {}", i));
        }
        if ch == '{' {
            let close = find_matching_brace(pattern, i)?;
            let inner = &pattern[i + 1..close];
            let rendered = eval_placeholder(loc, inner, args, i)?;
            out.push_str(&rendered);
            i = close + 1;
            continue;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(out)
}

fn find_matching_brace(s: &str, open_idx: usize) -> Result<usize, String> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                if i + 1 < bytes.len() && matches!(bytes[i + 1], b'{' | b'}') {
                    i += 2;
                    while i < bytes.len() && bytes[i] != b'\'' {
                        i += 1;
                    }
                }
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    Err(format!("unclosed '{{' starting at byte {}", open_idx))
}

fn eval_placeholder(
    loc: &Locale,
    inner: &str,
    args: &[(&str, ArgValue)],
    pos: usize,
) -> Result<String, String> {
    let (name_part, rest_opt) = match inner.split_once(',') {
        Some((a, b)) => (a.trim(), Some(b.trim())),
        None => (inner.trim(), None),
    };
    if name_part.is_empty() {
        return Err(format!("empty placeholder at byte {}", pos));
    }
    let val = args
        .iter()
        .find(|(k, _)| *k == name_part)
        .map(|(_, v)| v)
        .ok_or_else(|| format!("missing argument '{}' at byte {}", name_part, pos))?;

    let Some(rest) = rest_opt else {
        return Ok(val.as_display(loc));
    };

    let (kind, body_opt) = match rest.split_once(',') {
        Some((k, b)) => (k.trim(), Some(b.trim())),
        None => (rest.trim(), None),
    };

    match kind {
        "number" => Ok(val.as_number_formatted(loc)),
        "plural" => {
            let body =
                body_opt.ok_or_else(|| format!("missing plural branches at byte {}", pos))?;
            let (offset, branches) = parse_plural_branches(body, pos)?;
            let raw_num = val.as_f64()?;
            let exact_key = if raw_num.fract() == 0.0 {
                format!("={}", raw_num as i64)
            } else {
                format!("={}", raw_num)
            };
            let adjusted = raw_num - offset;
            let adj_str = if adjusted.fract() == 0.0 {
                format!("{}", adjusted as i64)
            } else {
                format!("{}", adjusted)
            };
            let adj_formatted = if adjusted.fract() == 0.0 {
                format_int(loc, adjusted as i64)
            } else {
                format_decimal(loc, adjusted, 0, 3)
            };
            let cat = plural_category(loc.tag, &adj_str).as_str();
            let chosen = branches
                .get(&exact_key)
                .or_else(|| branches.get(cat))
                .or_else(|| branches.get("other"))
                .ok_or_else(|| format!("plural missing 'other' branch at byte {}", pos))?;
            render_segment(loc, chosen, args, Some(&adj_formatted))
        }
        "select" => {
            let body =
                body_opt.ok_or_else(|| format!("missing select branches at byte {}", pos))?;
            let (_, branches) = parse_plural_branches(body, pos)?;
            let key = val.as_str_key();
            let chosen = branches
                .get(&key)
                .or_else(|| branches.get("other"))
                .ok_or_else(|| format!("select missing 'other' branch at byte {}", pos))?;
            render_segment(loc, chosen, args, None)
        }
        other => Err(format!("unsupported formatter '{}' at byte {}", other, pos)),
    }
}

fn parse_plural_branches(
    body: &str,
    base_pos: usize,
) -> Result<(f64, BTreeMap<String, String>), String> {
    let mut offset = 0.0f64;
    let mut branches = BTreeMap::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'{' {
            i += 1;
        }
        let token = &body[start..i];
        if let Some(off_s) = token.strip_prefix("offset:") {
            offset = off_s
                .parse::<f64>()
                .map_err(|_| format!("invalid plural offset '{}' at byte {}", off_s, base_pos))?;
            continue;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'{' {
            return Err(format!(
                "expected '{{' after branch selector '{}' at byte {}",
                token, base_pos
            ));
        }
        let close = find_matching_brace(body, i)?;
        branches.insert(token.to_string(), body[i + 1..close].to_string());
        i = close + 1;
    }
    Ok((offset, branches))
}

/// A single locale's flattened key -> message catalog.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub entries: BTreeMap<String, String>,
}

impl Catalog {
    /// Parses a JSON object string, flattening nested objects into dotted keys (`"errors.not_found"`).
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let mut p = MiniJson {
            s: raw.as_bytes(),
            i: 0,
        };
        let mut entries = BTreeMap::new();
        p.parse_object("", &mut entries)?;
        Ok(Self { entries })
    }
}

/// Multi-locale translation bundle with BCP 47 fallback (`exact -> base -> default`).
#[derive(Debug, Clone, Default)]
pub struct CatalogSet {
    catalogs: BTreeMap<String, Catalog>,
    default_tag: String,
}

impl CatalogSet {
    /// Builds a [`CatalogSet`] from `(locale_tag, json_str)` pairs. The first entry becomes the
    /// default fallback unless overridden via [`CatalogSet::set_default`].
    pub fn from_json_files(pairs: &[(&str, &str)]) -> Result<Self, String> {
        let mut set = Self::default();
        for (idx, (tag, raw)) in pairs.iter().enumerate() {
            let norm = tag.trim().replace('_', "-").to_ascii_lowercase();
            let cat = Catalog::from_json(raw)?;
            if idx == 0 {
                set.default_tag = norm.clone();
            }
            set.catalogs.insert(norm, cat);
        }
        Ok(set)
    }

    /// Sets the fallback locale tag.
    pub fn set_default(&mut self, tag: &str) {
        self.default_tag = tag.trim().replace('_', "-").to_ascii_lowercase();
    }

    /// Lists available locale tags in the bundle.
    pub fn available_tags(&self) -> Vec<&str> {
        self.catalogs.keys().map(|s| s.as_str()).collect()
    }

    /// Resolves `key` through `exact -> base language -> default`, then formats it with `args`.
    pub fn translate(
        &self,
        locale_tag: &str,
        key: &str,
        args: &[(&str, ArgValue)],
    ) -> Result<String, String> {
        let norm = locale_tag.trim().replace('_', "-").to_ascii_lowercase();
        let base = norm.split('-').next().unwrap_or("").to_string();
        let pattern = self
            .catalogs
            .get(&norm)
            .and_then(|c| c.entries.get(key))
            .or_else(|| self.catalogs.get(&base).and_then(|c| c.entries.get(key)))
            .or_else(|| {
                self.catalogs
                    .get(&self.default_tag)
                    .and_then(|c| c.entries.get(key))
            })
            .ok_or_else(|| format!("missing_translation:{}", key))?;
        let loc = resolve_locale(locale_tag);
        format_message(loc, pattern, args)
    }
}

struct MiniJson<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> MiniJson<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn parse_object(
        &mut self,
        prefix: &str,
        out: &mut BTreeMap<String, String>,
    ) -> Result<(), String> {
        self.skip_ws();
        if self.i >= self.s.len() || self.s[self.i] != b'{' {
            return Err("expected '{' in catalog JSON".into());
        }
        self.i += 1;
        self.skip_ws();
        if self.i < self.s.len() && self.s[self.i] == b'}' {
            self.i += 1;
            return Ok(());
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.i >= self.s.len() || self.s[self.i] != b':' {
                return Err("expected ':' in catalog JSON".into());
            }
            self.i += 1;
            self.skip_ws();
            let full_key = if prefix.is_empty() {
                key
            } else {
                format!("{}.{}", prefix, key)
            };
            if self.i < self.s.len() && self.s[self.i] == b'{' {
                self.parse_object(&full_key, out)?;
            } else {
                let val = self.parse_string()?;
                out.insert(full_key, val);
            }
            self.skip_ws();
            if self.i < self.s.len() && self.s[self.i] == b',' {
                self.i += 1;
                continue;
            }
            if self.i < self.s.len() && self.s[self.i] == b'}' {
                self.i += 1;
                return Ok(());
            }
            return Err("expected ',' or '}' in catalog JSON".into());
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.i >= self.s.len() || self.s[self.i] != b'"' {
            return Err("expected '\"' in catalog JSON".into());
        }
        self.i += 1;
        let mut out = String::new();
        while self.i < self.s.len() {
            let b = self.s[self.i];
            if b == b'"' {
                self.i += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.i += 1;
                if self.i >= self.s.len() {
                    return Err("unterminated escape in catalog JSON".into());
                }
                match self.s[self.i] {
                    b'"' => {
                        out.push('"');
                        self.i += 1;
                    }
                    b'\\' => {
                        out.push('\\');
                        self.i += 1;
                    }
                    b'/' => {
                        out.push('/');
                        self.i += 1;
                    }
                    b'n' => {
                        out.push('\n');
                        self.i += 1;
                    }
                    b'r' => {
                        out.push('\r');
                        self.i += 1;
                    }
                    b't' => {
                        out.push('\t');
                        self.i += 1;
                    }
                    b'u' => {
                        if self.i + 4 >= self.s.len() {
                            return Err("invalid \\u escape in catalog JSON".into());
                        }
                        let hex = std::str::from_utf8(&self.s[self.i + 1..self.i + 5])
                            .map_err(|_| "invalid utf8 in \\u escape".to_string())?;
                        let cp = u32::from_str_radix(hex, 16)
                            .map_err(|_| "invalid hex in \\u escape".to_string())?;
                        if let Some(c) = char::from_u32(cp) {
                            out.push(c);
                        }
                        self.i += 5;
                    }
                    other => {
                        out.push(other as char);
                        self.i += 1;
                    }
                }
            } else {
                let s = std::str::from_utf8(&self.s[self.i..])
                    .map_err(|_| "invalid utf8 in catalog JSON".to_string())?;
                let Some(ch) = s.chars().next() else {
                    break;
                };
                out.push(ch);
                self.i += ch.len_utf8();
            }
        }
        Err("unterminated string in catalog JSON".into())
    }
}
