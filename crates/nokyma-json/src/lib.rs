//! # `nokyma-json` — Motor JSON RFC 8259 Canónico y Cero Dependencias
//!
//! Proporciona el árbol inmutable [`JsonVal`] respaldado por `BTreeMap` para garantizar
//! serialización determinista (claves ordenadas alfabéticamente) reproducible entre agentes IA.

use std::collections::BTreeMap;

/// Árbol JSON en memoria con objetos sobre `BTreeMap` para garantizar orden canónico de claves.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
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
pub fn count_json_nodes(v: &JsonVal) -> usize {
    match v {
        JsonVal::Arr(items) => 1 + items.iter().map(count_json_nodes).sum::<usize>(),
        JsonVal::Obj(map) => 1 + map.values().map(count_json_nodes).sum::<usize>(),
        _ => 1,
    }
}

impl JsonVal {
    /// Serializa el valor a JSON canónico determinista sin espacios superfluos y con claves ordenadas.
    pub fn to_canonical_string(&self) -> String {
        match self {
            JsonVal::Null => "null".into(),
            JsonVal::Bool(b) => b.to_string(),
            JsonVal::Num(n) => {
                if n.fract() == 0.0 && n.abs() < (i64::MAX as f64) {
                    (*n as i64).to_string()
                } else {
                    n.to_string()
                }
            }
            JsonVal::Str(s) => escape_json_str(s),
            JsonVal::Arr(items) => {
                let parts: Vec<String> = items.iter().map(|v| v.to_canonical_string()).collect();
                format!("[{}]", parts.join(","))
            }
            JsonVal::Obj(map) => {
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
            JsonVal::Null => "Null",
            JsonVal::Bool(_) => "Bool",
            JsonVal::Num(_) => "Number",
            JsonVal::Str(_) => "String",
            JsonVal::Arr(_) => "Array",
            JsonVal::Obj(_) => "Object",
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    src: &'a str,
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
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

    fn parse_value(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b't') => {
                if self.src[self.pos..].starts_with("true") {
                    self.pos += 4;
                    Ok(JsonVal::Bool(true))
                } else {
                    Err("JSON inválido esperando 'true'".into())
                }
            }
            Some(b'f') => {
                if self.src[self.pos..].starts_with("false") {
                    self.pos += 5;
                    Ok(JsonVal::Bool(false))
                } else {
                    Err("JSON inválido esperando 'false'".into())
                }
            }
            Some(b'n') => {
                if self.src[self.pos..].starts_with("null") {
                    self.pos += 4;
                    Ok(JsonVal::Null)
                } else {
                    Err("JSON inválido esperando 'null'".into())
                }
            }
            Some(c) if c == b'-' || c.is_ascii_digit() => self.parse_number(),
            _ => Err("JSON inválido: token inesperado".into()),
        }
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
                            if self.pos + 4 > self.bytes.len() {
                                return Err("Escape \\uXXXX incompleto en JSON".into());
                            }
                            let hex = &self.src[self.pos..self.pos + 4];
                            self.pos += 4;
                            let code = u32::from_str_radix(hex, 16)
                                .map_err(|_| "Hex inválido en \\uXXXX")?;
                            let decoded = char::from_u32(code)
                                .ok_or("Código Unicode inválido en \\uXXXX")?;
                            out.push(decoded);
                        }
                        other => {
                            return Err(format!("Secuencia de escape JSON inválida: \\{}", other))
                        }
                    }
                }
                c => out.push(c),
            }
        }
        Err("Cadena JSON sin cerrar".into())
    }

    fn parse_number(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let slice = &self.src[start..self.pos];
        let num = slice
            .parse::<f64>()
            .map_err(|_| format!("Número JSON inválido: '{}'", slice))?;
        Ok(JsonVal::Num(num))
    }

    fn parse_array(&mut self) -> Result<JsonVal, String> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err("Se esperaba ',' o ']' en array JSON".into()),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonVal, String> {
        self.pos += 1;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(map));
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
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(map));
                }
                _ => return Err("Se esperaba ',' o '}' en objeto JSON".into()),
            }
        }
    }
}

/// Parsea una cadena JSON RFC 8259 completa en una única pasada `O(|raw|)`.
pub fn parse_json_str(raw: &str) -> Result<JsonVal, String> {
    let mut parser = JsonParser::new(raw);
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("JSON inválido: contenido sobrante tras la raíz".into());
    }
    Ok(val)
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

