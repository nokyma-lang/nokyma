//! # `nokyma-json` — Motor JSON RFC 8259 Canónico y Cero Dependencias
//!
//! Proporciona el árbol inmutable [`JsonVal`] respaldado por `BTreeMap` para garantizar
//! serialización determinista (claves ordenadas alfabéticamente) reproducible entre agentes IA.

use std::collections::BTreeMap;
mod indexed;
pub use indexed::DocumentView;

/// Árbol JSON en memoria con objetos sobre `BTreeMap` para garantizar orden canónico de claves.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonTree<N> {
    Null,
    Bool(bool),
    Num(N),
    Str(String),
    Arr(Vec<JsonTree<N>>),
    Obj(BTreeMap<String, JsonTree<N>>),
}

/// Existing wire/protocol representation.
pub type JsonVal = JsonTree<f64>;
/// JsonDoc preserves integer precision before any floating-point conversion.
pub type Document = JsonTree<DocNumber>;

#[derive(Debug, Clone, PartialEq)]
pub enum DocNumber {
    Integer(i64),
    Decimal(String),
    DriverFloat(f64),
}

impl DocNumber {
    pub fn integer(&self) -> Option<i64> {
        match self {
            Self::Integer(n) => Some(*n),
            Self::DriverFloat(n) if n.fract() == 0.0 && n.abs() < 9007199254740992.0 => {
                Some(*n as i64)
            }
            _ => None,
        }
    }
    pub fn float(&self) -> f64 {
        match self {
            Self::Integer(n) => *n as f64,
            Self::Decimal(s) => s.parse().expect("validated JSON number"),
            Self::DriverFloat(n) => *n,
        }
    }
}

impl From<JsonVal> for Document {
    fn from(v: JsonVal) -> Self {
        match v {
            JsonVal::Null => Self::Null,
            JsonVal::Bool(b) => Self::Bool(b),
            JsonVal::Str(s) => Self::Str(s),
            JsonVal::Num(n) => Self::Num(DocNumber::DriverFloat(n)),
            JsonVal::Arr(a) => Self::Arr(a.into_iter().map(Self::from).collect()),
            JsonVal::Obj(o) => Self::Obj(o.into_iter().map(|(k, v)| (k, v.into())).collect()),
        }
    }
}

// Given a validated JSON number, move the decimal point using digit counts.
// Never round via f64 or expand an exponent into an unbounded allocation.
fn exact_int(token: &str) -> Option<i64> {
    if let Ok(i) = token.parse() {
        return Some(i);
    }
    let negative = token.starts_with('-');
    let unsigned = token.trim_start_matches('-');
    let (mantissa, exp) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let frac = mantissa.split_once('.').map_or(0, |(_, tail)| tail.len());
    let mut digits = mantissa
        .bytes()
        .filter(u8::is_ascii_digit)
        .skip_while(|d| *d == b'0')
        .peekable();
    if digits.peek().is_none() {
        return Some(0);
    }
    let scale = exp.parse::<i64>().ok()?.checked_sub(frac as i64)?;
    let len = digits.clone().count() as i64;
    let keep = len.checked_add(scale)?;
    if !(1..=19).contains(&keep) {
        return None;
    }
    let mut n = 0i64;
    for (i, d) in digits.enumerate() {
        if i >= keep as usize {
            if d != b'0' {
                return None;
            }
        } else {
            n = n.checked_mul(10)?.checked_sub(i64::from(d - b'0'))?;
        }
    }
    for _ in len..keep {
        n = n.checked_mul(10)?;
    }
    if negative { Some(n) } else { n.checked_neg() }
}

/// Numeric policies for protocol messages and lossless JsonDoc parsing.
pub trait JsonNumber: Sized {
    fn parse_token(token: &str) -> Result<Self, String>;
    fn canonical(&self) -> String;
}
impl JsonNumber for f64 {
    fn parse_token(token: &str) -> Result<Self, String> {
        token
            .parse()
            .map_err(|_| format!("Número JSON inválido: '{}'", token))
    }
    fn canonical(&self) -> String {
        if self.fract() == 0.0 && self.abs() < (i64::MAX as f64) {
            (*self as i64).to_string()
        } else {
            self.to_string()
        }
    }
}
impl JsonNumber for DocNumber {
    fn parse_token(token: &str) -> Result<Self, String> {
        if let Some(n) = exact_int(token) {
            Ok(Self::Integer(n))
        } else {
            Ok(Self::Decimal(token.to_owned()))
        }
    }
    fn canonical(&self) -> String {
        match self {
            Self::Integer(n) => n.to_string(),
            Self::Decimal(s) => s.clone(),
            Self::DriverFloat(n) => n.canonical(),
        }
    }
}

/// Escapa una cadena UTF-8 conforme a RFC 8259 incluyendo comillas exteriores.
pub fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Cuenta el número total de nodos del árbol [`JsonVal`] para cuotas deterministas de memoria.
pub fn count_json_nodes<N>(v: &JsonTree<N>) -> usize {
    match v {
        JsonTree::Arr(items) => 1 + items.iter().map(count_json_nodes).sum::<usize>(),
        JsonTree::Obj(map) => 1 + map.values().map(count_json_nodes).sum::<usize>(),
        _ => 1,
    }
}

impl<N: JsonNumber> JsonTree<N> {
    /// Serializa el valor a JSON canónico determinista sin espacios superfluos y con claves ordenadas.
    pub fn to_canonical_string(&self) -> String {
        match self {
            Self::Null => "null".into(),
            Self::Bool(b) => b.to_string(),
            Self::Num(n) => n.canonical(),
            Self::Str(s) => escape_json_str(s),
            Self::Arr(items) => {
                let parts: Vec<String> = items.iter().map(|v| v.to_canonical_string()).collect();
                format!("[{}]", parts.join(","))
            }
            Self::Obj(map) => {
                let parts: Vec<String> = map
                    .iter()
                    .map(|(k, v)| format!("{}:{}", escape_json_str(k), v.to_canonical_string()))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
    }

    /// Nombre legible de la variante JSON para diagnósticos de configuración y esquema.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Null => "Null",
            Self::Bool(_) => "Bool",
            Self::Num(_) => "Number",
            Self::Str(_) => "String",
            Self::Arr(_) => "Array",
            Self::Obj(_) => "Object",
        }
    }
}

struct JsonParser<'a, const COUNT: bool> {
    nodes: usize,
    bytes: &'a [u8],
    src: &'a str,
    pos: usize,
}

impl<'a, const COUNT: bool> JsonParser<'a, COUNT> {
    fn new(src: &'a str) -> Self {
        Self {
            nodes: 0,
            bytes: src.as_bytes(),
            src,
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value<N: JsonNumber>(&mut self) -> Result<JsonTree<N>, String> {
        if COUNT {
            self.nodes += 1;
        }
        self.skip_ws();
        match self.peek() {
            Some(b'"') => self.parse_string().map(JsonTree::Str),
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b't') => {
                if self.src[self.pos..].starts_with("true") {
                    self.pos += 4;
                    Ok(JsonTree::Bool(true))
                } else {
                    Err("JSON inválido esperando 'true'".into())
                }
            }
            Some(b'f') => {
                if self.src[self.pos..].starts_with("false") {
                    self.pos += 5;
                    Ok(JsonTree::Bool(false))
                } else {
                    Err("JSON inválido esperando 'false'".into())
                }
            }
            Some(b'n') => {
                if self.src[self.pos..].starts_with("null") {
                    self.pos += 4;
                    Ok(JsonTree::Null)
                } else {
                    Err("JSON inválido esperando 'null'".into())
                }
            }
            Some(c) if c == b'-' || c.is_ascii_digit() => self.parse_number(),
            _ => Err("JSON inválido: token inesperado".into()),
        }
    }

    fn hex_quad(&mut self) -> Result<u32, String> {
        let hex = self
            .src
            .get(self.pos..self.pos + 4)
            .ok_or("Invalid Unicode escape")?;
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Invalid Unicode escape".into());
        }
        self.pos += 4;
        u32::from_str_radix(hex, 16).map_err(|_| "Invalid Unicode escape".into())
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err("Se esperaba '\"' en JSON".into());
        }
        self.pos += 1;
        let start = self.pos;
        // Phase 18.5 fast-path: scan raw bytes until '"' or '\\' without per-char UTF-8 decode/push.
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b < 0x20 {
                return Err("Unescaped control character".into());
            }
            if b == b'"' {
                let s = self.src[start..self.pos].to_string();
                self.pos += 1;
                return Ok(s);
            }
            if b == b'\\' {
                break;
            }
            self.pos += 1;
        }
        if self.pos >= self.bytes.len() {
            return Err("Cadena JSON sin cerrar".into());
        }
        let mut out = String::with_capacity(self.pos - start + 16);
        out.push_str(&self.src[start..self.pos]);
        while self.pos < self.bytes.len() {
            let rest = &self.src[self.pos..];
            let ch = rest.chars().next().ok_or("Fin inesperado en string JSON")?;
            self.pos += ch.len_utf8();
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let esc = self.src[self.pos..]
                        .chars()
                        .next()
                        .ok_or("Escape incompleto en JSON")?;
                    self.pos += esc.len_utf8();
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000c}'),
                        'u' => {
                            let high = self.hex_quad()?;
                            let code = if (0xd800..=0xdbff).contains(&high) {
                                if !self.src[self.pos..].starts_with("\\u") {
                                    return Err("Missing low surrogate".into());
                                }
                                self.pos += 2;
                                let low = self.hex_quad()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err("Invalid low surrogate".into());
                                }
                                0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00)
                            } else {
                                high
                            };
                            out.push(
                                char::from_u32(code).ok_or("Código Unicode inválido en \\uXXXX")?,
                            );
                        }
                        other => {
                            return Err(format!("Secuencia de escape JSON inválida: \\{}", other));
                        }
                    }
                }
                c if c.is_control() && (c as u32) < 32 => {
                    return Err("Unescaped control character".into());
                }
                c => out.push(c),
            }
        }
        Err("Cadena JSON sin cerrar".into())
    }

    fn parse_number<N: JsonNumber>(&mut self) -> Result<JsonTree<N>, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits = |p: &mut Self| -> Result<(), String> {
            let begin = p.pos;
            while matches!(p.peek(), Some(b'0'..=b'9')) {
                p.pos += 1;
            }
            if p.pos == begin {
                return Err("Número JSON inválido".into());
            }
            Ok(())
        };
        if self.peek() == Some(b'0') {
            self.pos += 1;
        } else {
            digits(self)?;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            digits(self)?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            digits(self)?;
        }
        Ok(JsonTree::Num(N::parse_token(&self.src[start..self.pos])?))
    }

    fn parse_array<N: JsonNumber>(&mut self) -> Result<JsonTree<N>, String> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonTree::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonTree::Arr(items));
                }
                _ => return Err("Se esperaba ',' o ']' en array JSON".into()),
            }
        }
    }

    fn parse_object<N: JsonNumber>(&mut self) -> Result<JsonTree<N>, String> {
        self.pos += 1;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonTree::Obj(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("Se esperaba ':' tras clave de objeto JSON".into());
            }
            self.pos += 1;
            let val = self.parse_value()?;
            // The quota counts only retained nodes. Walk a discarded subtree
            // once on duplicate decoded keys, never the successful final tree.
            if let Some(old) = map.insert(key, val)
                && COUNT
            {
                self.nodes -= count_json_nodes(&old);
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonTree::Obj(map));
                }
                _ => return Err("Se esperaba ',' o '}' en objeto JSON".into()),
            }
        }
    }
}

/// Parsea una cadena JSON RFC 8259 completa en una única pasada `O(|raw|)`.
pub fn parse_json_str(raw: &str) -> Result<JsonVal, String> {
    parse_tree::<_, false>(raw).map(|(doc, _)| doc)
}
pub fn parse_document(raw: &str) -> Result<Document, String> {
    parse_tree::<_, false>(raw).map(|(doc, _)| doc)
}

/// Parse the full input and return the final tree size under last-key-wins semantics.
pub fn parse_document_counted(raw: &str) -> Result<(Document, usize), String> {
    parse_tree::<_, true>(raw)
}
fn parse_tree<N: JsonNumber, const COUNT: bool>(raw: &str) -> Result<(JsonTree<N>, usize), String> {
    let mut parser = JsonParser::<COUNT>::new(raw);
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("JSON inválido: contenido sobrante tras la raíz".into());
    }
    Ok((val, parser.nodes))
}

/// Cinta zero-copy de pares `(clave, valor_raw)` sobre un objeto JSON plano (Phase 18.5).
///
/// Evita construir un `BTreeMap<String, JsonVal>` y evita copias de claves/valores
/// cuando solo se necesitan extraer campos concretos en rutas calientes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonTape<'a> {
    entries: Vec<(&'a str, &'a str)>,
}

impl<'a> JsonTape<'a> {
    /// Indexa un objeto JSON de nivel superior en una sola pasada `O(|raw|)` sin copiar cadenas.
    pub fn parse_object(raw: &'a str) -> Result<Self, String> {
        let bytes = raw.as_bytes();
        let len = bytes.len();
        let mut pos = 0usize;

        let skip_ws = |p: &mut usize| {
            while *p < len && matches!(bytes[*p], b' ' | b'\t' | b'\n' | b'\r') {
                *p += 1;
            }
        };

        let scan_string = |p: &mut usize| -> Result<&'a str, String> {
            if *p >= len || bytes[*p] != b'"' {
                return Err("Se esperaba '\"' en JsonTape".into());
            }
            *p += 1;
            let start = *p;
            while *p < len {
                match bytes[*p] {
                    b'"' => {
                        let s = &raw[start..*p];
                        *p += 1;
                        return Ok(s);
                    }
                    b'\\' => {
                        *p += 2;
                        if *p > len {
                            return Err("Escape incompleto en JsonTape".into());
                        }
                    }
                    _ => *p += 1,
                }
            }
            Err("Cadena JSON sin cerrar en JsonTape".into())
        };

        skip_ws(&mut pos);
        if pos >= len || bytes[pos] != b'{' {
            return Err("JsonTape::parse_object espera un objeto '{...}'".into());
        }
        pos += 1;
        skip_ws(&mut pos);

        let mut entries = Vec::with_capacity(8);
        if pos < len && bytes[pos] == b'}' {
            pos += 1;
            skip_ws(&mut pos);
            if pos != len {
                return Err("JSON inválido: contenido sobrante tras '}'".into());
            }
            return Ok(Self { entries });
        }

        loop {
            skip_ws(&mut pos);
            let key = scan_string(&mut pos)?;
            skip_ws(&mut pos);
            if pos >= len || bytes[pos] != b':' {
                return Err("Se esperaba ':' tras clave en JsonTape".into());
            }
            pos += 1;
            skip_ws(&mut pos);
            if pos >= len {
                return Err("Valor JSON incompleto en JsonTape".into());
            }
            let val_start = pos;
            match bytes[pos] {
                b'"' => {
                    let _ = scan_string(&mut pos)?;
                }
                b'{' | b'[' => {
                    let mut depth = 0usize;
                    while pos < len {
                        match bytes[pos] {
                            b'"' => {
                                let _ = scan_string(&mut pos)?;
                                continue;
                            }
                            b'{' | b'[' => depth += 1,
                            b'}' | b']' => {
                                depth -= 1;
                                pos += 1;
                                if depth == 0 {
                                    break;
                                }
                                continue;
                            }
                            _ => {}
                        }
                        pos += 1;
                    }
                    if depth != 0 {
                        return Err("Estructura JSON anidada sin cerrar en JsonTape".into());
                    }
                }
                _ => {
                    while pos < len
                        && !matches!(bytes[pos], b',' | b'}' | b' ' | b'\t' | b'\n' | b'\r')
                    {
                        pos += 1;
                    }
                }
            }
            let val_raw = &raw[val_start..pos];
            entries.push((key, val_raw));
            skip_ws(&mut pos);
            if pos >= len {
                return Err("Objeto JSON sin cerrar en JsonTape".into());
            }
            match bytes[pos] {
                b',' => pos += 1,
                b'}' => {
                    pos += 1;
                    skip_ws(&mut pos);
                    if pos != len {
                        return Err("JSON inválido: contenido sobrante tras '}'".into());
                    }
                    return Ok(Self { entries });
                }
                _ => return Err("Se esperaba ',' o '}' en JsonTape".into()),
            }
        }
    }

    /// Raw, unvalidated field slices in input order. Escapes are not decoded.
    pub fn raw_fields(&self) -> impl Iterator<Item = (&'a str, &'a str)> + '_ {
        self.entries.iter().copied()
    }

    /// Número de campos indexados en la cinta.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Devuelve `true` si el objeto JSON no contiene campos.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Devuelve el slice crudo (incluyendo comillas si es string) de una clave.
    pub fn get_raw(&self, key: &str) -> Option<&'a str> {
        self.entries
            .iter()
            .rev()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
    }

    /// Devuelve el slice de cadena sin comillas si el valor es un string JSON sin escapes.
    pub fn get_str(&self, key: &str) -> Option<&'a str> {
        let raw = self.get_raw(key)?;
        if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
            let inner = &raw[1..raw.len() - 1];
            if !inner.as_bytes().contains(&b'\\') {
                return Some(inner);
            }
        }
        None
    }

    /// Extrae un entero `i64` directamente desde el slice sin asignación.
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get_raw(key)?.parse::<i64>().ok()
    }

    /// Extrae un flotante `f64` directamente desde el slice sin asignación.
    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get_raw(key)?.parse::<f64>().ok()
    }

    /// Extrae un booleano directamente desde el slice sin asignación.
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get_raw(key)? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
}

/// Encode a runtime Float as a round-trip decimal. JSON has no infinities or NaN.
pub fn write_json_float(out: &mut impl std::fmt::Write, value: f64) -> std::fmt::Result {
    if value.is_finite() {
        write!(out, "{value}")
    } else {
        out.write_str("null")
    }
}
