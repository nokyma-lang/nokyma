//! Fase 28 (#110) — Frontera de adaptadores para fallos recuperables tipados.
//!
//! Este módulo es la única pieza Rust que conoce la forma de los valores Nokyma
//! `Result[T, E]`, `ErrorKind` y `DriverError`. Los adaptadores de drivers
//! (PostgreSQL, MongoDB, filesystem, HTTP, TCP, KV, Queue, SFTP/Email) deben
//! traducir sus fallos *esperados* a estos valores en lugar de devolver un
//! `Err(String)` de Rust que escaparía de la VM como fallo de tarea.
//!
//! Garantías que aplica este módulo (ver
//! `docs/architecture/recoverable_failure_semantics_v1.1.2.md` §3.3 y §5):
//! - La categoría (`ErrorKind`) es cerrada y estable: es el contrato público.
//! - El detalle textual es diagnóstico, acotado y redactado: nunca contiene
//!   credenciales, userinfo de URIs, cabeceras `Authorization` ni pares
//!   `password=`/`token=`/`secret=`.
//! - La semántica no depende de Rust: un driver nativo `.nk` futuro debe
//!   construir exactamente los mismos valores.

use crate::runtime::vm::Value;

/// Longitud máxima (en caracteres) del detalle público de un `DriverError`.
pub const MAX_DETAIL_CHARS: usize = 512;

pub use nokyma_driver_error::ErrorKind;

fn error_kind_to_value(kind: ErrorKind) -> Value {
    Value::Enum {
        enum_name: "ErrorKind".into(),
        variant: kind.variant_name().into(),
        args: vec![],
    }
}

/// Fallo recuperable de un driver, ya clasificado y redactado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverFailure {
    pub kind: ErrorKind,
    detail: String,
}

impl DriverFailure {
    /// Construye un fallo con contexto de operación (`"<op>: <detalle>"`), redactado y acotado.
    pub fn new(kind: ErrorKind, operation: &str, detail: impl AsRef<str>) -> Self {
        let raw = if operation.is_empty() {
            detail.as_ref().to_string()
        } else {
            format!("{}: {}", operation, detail.as_ref())
        };
        Self {
            kind,
            detail: sanitize_detail(&raw),
        }
    }

    /// Fallo derivado de un error de E/S del sistema operativo.
    pub fn from_io(operation: &str, err: &std::io::Error) -> Self {
        Self::new(ErrorKind::from_io(err), operation, err.to_string())
    }

    /// Fallo derivado de un `nokyma_driver_error::DriverError` preservando su categoría y código.
    pub fn from_driver_error(operation: &str, err: &nokyma_driver_error::DriverError) -> Self {
        let detail = match &err.code {
            Some(code) => format!("[{}] {}", code, err.detail()),
            None => err.detail().to_string(),
        };
        Self::new(err.kind, operation, detail)
    }

    /// Fallo clasificado desde un mensaje de error de adaptador/runtime (usado para rutas legacy).
    pub fn from_message(operation: &str, message: &str) -> Self {
        Self::new(classify_message(message), operation, message)
    }

    /// Detalle público ya redactado.
    pub fn detail(&self) -> &str {
        &self.detail
    }

    /// Valor Nokyma `DriverError::Failure(ErrorKind::<k>, "<detalle>")`.
    pub fn to_value(&self) -> Value {
        Value::Enum {
            enum_name: "DriverError".into(),
            variant: "Failure".into(),
            args: vec![
                error_kind_to_value(self.kind),
                Value::String(self.detail.clone()),
            ],
        }
    }
}

impl std::fmt::Display for DriverFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind.code(), self.detail)
    }
}

/// Clasificación determinista de mensajes de error de adaptadores/E/S en `ErrorKind`.
pub fn classify_message(msg: &str) -> ErrorKind {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("ambiguous")
        || lower.contains("incierto")
        || lower.contains("uncertain")
        || lower.contains("commit no confirm")
        || lower.contains("sin confirmar")
    {
        return ErrorKind::AmbiguousWrite;
    }
    if lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("wouldblock")
        || lower.contains("deadline")
    {
        return ErrorKind::Timeout;
    }
    if lower.contains("28p01")
        || lower.contains("28000")
        || lower.contains("auth")
        || lower.contains("scram")
        || lower.contains("credential")
        || lower.contains("unauthorized")
        || lower.contains("invalid token")
    {
        return ErrorKind::AuthFailed;
    }
    if lower.contains("violación netcap")
        || lower.contains("violación fscap")
        || lower.contains("netcap violation")
        || lower.contains("permission denied")
        || lower.contains("no autorizado")
        || lower.contains("not in allowlist")
        || lower.contains("read-only")
        || lower.contains("solo lectura")
        || lower.contains("path traversal")
        || lower.contains("confinamiento")
        || lower.contains("forbidden")
        || lower.contains("dominio no permitido")
        || lower.contains("domain not allowed")
    {
        return ErrorKind::PermissionDenied;
    }
    if lower.contains("not found")
        || lower.contains("no such file")
        || lower.contains("no encontrado")
        || lower.contains("inexistente")
        || lower.contains("no existe")
    {
        return ErrorKind::NotFound;
    }
    if lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("broken pipe")
        || lower.contains("unreachable")
        || lower.contains("already closed")
        || lower.contains("ya cerrada")
        || lower.contains("no disponible")
        || lower.contains("unavailable")
        || lower.contains("error conectando")
        || lower.contains("error resolviendo")
        || lower.contains("failed to connect")
        || lower.contains("unexpected eof")
        || lower.contains("early eof")
    {
        return ErrorKind::Unavailable;
    }
    if lower.contains("quota")
        || lower.contains("cuota")
        || lower.contains("límite")
        || lower.contains("limit exceeded")
        || lower.contains("resource exhausted")
        || lower.contains("too large")
        || lower.contains("storage full")
        || lower.contains("out of memory")
    {
        return ErrorKind::ResourceExhausted;
    }
    if lower.contains("conflict")
        || lower.contains("transacción activa")
        || lower.contains("active transaction")
        || lower.contains("already finalized")
        || lower.contains("ya fue finalizada")
        || lower.contains("ya consumido")
        || lower.contains("already consumed")
        || lower.contains("duplicate")
        || lower.contains("already exists")
        || lower.contains("no ejecutable")
        || lower.contains("no confirmable")
        || lower.contains("no reversible")
    {
        return ErrorKind::Conflict;
    }
    if lower.contains("malformed")
        || lower.contains("corrupt")
        || lower.contains("bson")
        || lower.contains("op_msg")
        || lower.contains("pem inválido")
        || lower.contains("invalid response")
        || lower.contains("respuesta inválida")
        || lower.contains("inválido")
        || lower.contains("inválida")
        || lower.contains("invalid")
        || lower.contains("json")
        || lower.contains("espera ")
        || lower.contains("expects ")
        || lower.contains("se esperaba")
    {
        if lower.contains("bson")
            || lower.contains("op_msg")
            || lower.contains("malformed")
            || lower.contains("corrupt")
            || lower.contains("invalid response")
            || lower.contains("respuesta inválida")
            || lower.contains("pem inválido")
        {
            return ErrorKind::Malformed;
        }
        return ErrorKind::InvalidInput;
    }
    ErrorKind::Internal
}

/// Valor Nokyma `Result::Ok(value)`.
pub fn result_ok(value: Value) -> Value {
    Value::Enum {
        enum_name: "Result".into(),
        variant: "Ok".into(),
        args: vec![value],
    }
}

/// Valor Nokyma `Result::Err(DriverError::Failure(...))`.
pub fn result_err(failure: &DriverFailure) -> Value {
    Value::Enum {
        enum_name: "Result".into(),
        variant: "Err".into(),
        args: vec![failure.to_value()],
    }
}

/// Valor Nokyma `Option::Some(value)`.
pub fn option_some(value: Value) -> Value {
    Value::Enum {
        enum_name: "Option".into(),
        variant: "Some".into(),
        args: vec![value],
    }
}

/// Valor Nokyma `Option::None`.
pub fn option_none() -> Value {
    Value::Enum {
        enum_name: "Option".into(),
        variant: "None".into(),
        args: vec![],
    }
}

/// Traduce el resultado de un driver al `Result[T, DriverError]` público.
pub fn into_result_value(outcome: Result<Value, DriverFailure>) -> Value {
    match outcome {
        Ok(v) => result_ok(v),
        Err(f) => result_err(&f),
    }
}

/// Redacta secretos, neutraliza caracteres de control y acota la longitud.
pub fn sanitize_detail(raw: &str) -> String {
    let redacted = redact_secrets(raw);
    let mut out = String::with_capacity(redacted.len().min(MAX_DETAIL_CHARS + 1));
    for (count, ch) in redacted.chars().enumerate() {
        if count == MAX_DETAIL_CHARS {
            out.push('…');
            break;
        }
        out.push(if ch.is_control() { ' ' } else { ch });
    }
    out
}

const SECRET_KEYS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "access_key",
    "private_key",
];

/// Elimina credenciales conocidas de un texto de diagnóstico.
///
/// Reglas (deterministas, sin dependencias):
/// 1. `esquema://usuario:clave@host` → `esquema://***@host`.
/// 2. `authorization: …` / `authorization=…` → valor redactado hasta fin de línea.
/// 3. `Bearer <token>` → `Bearer ***`.
/// 4. `<clave sensible>=valor` / `<clave sensible>: valor` → `<clave>=***`.
pub fn redact_secrets(input: &str) -> String {
    let step1 = redact_uri_userinfo(input);
    let step2 = redact_authorization(&step1);
    let step3 = redact_bearer(&step2);
    redact_key_values(&step3)
}

fn redact_bearer(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let needle = "bearer ";
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(needle) {
        let start = search_from + rel;
        let boundary_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let val_start = start + needle.len();
        if boundary_ok && val_start < bytes.len() {
            let mut val_end = val_start;
            while val_end < bytes.len()
                && !matches!(
                    bytes[val_end],
                    b' ' | b'\n' | b'\r' | b'\t' | b'"' | b'\'' | b',' | b';'
                )
            {
                val_end += 1;
            }
            if val_end > val_start && &input[val_start..val_end] != "***" {
                out.push_str(&input[cursor..val_start]);
                out.push_str("***");
                cursor = val_end;
                search_from = val_end;
                continue;
            }
        }
        search_from = val_start;
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_uri_userinfo(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find("://") {
        let (head, tail) = rest.split_at(pos + 3);
        out.push_str(head);
        let authority_end = tail
            .find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace())
            .unwrap_or(tail.len());
        let authority = &tail[..authority_end];
        if let Some(at) = authority.rfind('@') {
            out.push_str("***");
            out.push_str(&tail[at..authority_end]);
        } else {
            out.push_str(authority);
        }
        rest = &tail[authority_end..];
    }
    out.push_str(rest);
    out
}

fn redact_authorization(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let key = "authorization";
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(key) {
        let start = search_from + rel;
        let mut i = start + key.len();
        let bytes = input.as_bytes();
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        if i < bytes.len() && (bytes[i] == b':' || bytes[i] == b'=') {
            i += 1;
            let value_end = input[i..]
                .find(['\n', '\r'])
                .map(|p| i + p)
                .unwrap_or(input.len());
            out.push_str(&input[cursor..i]);
            out.push_str(" ***");
            cursor = value_end;
            search_from = value_end;
        } else {
            search_from = start + key.len();
        }
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_key_values(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let lower_bytes = lower.as_bytes();
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let mut matched = None;
        for key in SECRET_KEYS {
            if lower_bytes[i..].starts_with(key.as_bytes()) {
                let boundary_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
                if boundary_ok {
                    matched = Some(key.len());
                    break;
                }
            }
        }
        if let Some(klen) = matched {
            let mut j = i + klen;
            // Permite sufijos de identificador: `password_hash`, `token2`, `secretKey`.
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            let mut k = j;
            while k < bytes.len() && bytes[k] == b' ' {
                k += 1;
            }
            if k < bytes.len() && (bytes[k] == b'=' || bytes[k] == b':') {
                k += 1;
                while k < bytes.len() && bytes[k] == b' ' {
                    k += 1;
                }
                let quoted = k < bytes.len() && (bytes[k] == b'\'' || bytes[k] == b'"');
                let value_end = if quoted {
                    let q = bytes[k];
                    match bytes[k + 1..].iter().position(|b| *b == q) {
                        Some(p) => k + 1 + p + 1,
                        None => bytes.len(),
                    }
                } else {
                    let mut e = k;
                    while e < bytes.len()
                        && !matches!(bytes[e], b' ' | b'&' | b';' | b',' | b'\n' | b'\r' | b'\t')
                    {
                        e += 1;
                    }
                    e
                };
                if value_end > k {
                    out.push_str(&input[cursor..k]);
                    out.push_str("***");
                    cursor = value_end;
                }
                i = value_end.max(i + 1);
                continue;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out.push_str(&input[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_kind_names_and_codes_are_unique_and_stable() {
        let names: std::collections::HashSet<_> =
            ErrorKind::ALL.iter().map(|k| k.variant_name()).collect();
        let codes: std::collections::HashSet<_> = ErrorKind::ALL.iter().map(|k| k.code()).collect();
        assert_eq!(names.len(), ErrorKind::ALL.len());
        assert_eq!(codes.len(), ErrorKind::ALL.len());
        assert_eq!(ErrorKind::AmbiguousWrite.code(), "ambiguous_write");
    }

    #[test]
    fn io_errors_are_classified_deterministically() {
        use std::io::{Error, ErrorKind as Io};
        assert_eq!(
            ErrorKind::from_io(&Error::from(Io::TimedOut)),
            ErrorKind::Timeout
        );
        assert_eq!(
            ErrorKind::from_io(&Error::from(Io::ConnectionRefused)),
            ErrorKind::Unavailable
        );
        assert_eq!(
            ErrorKind::from_io(&Error::from(Io::PermissionDenied)),
            ErrorKind::PermissionDenied
        );
        assert_eq!(
            ErrorKind::from_io(&Error::from(Io::NotFound)),
            ErrorKind::NotFound
        );
        assert_eq!(
            ErrorKind::from_io(&Error::from(Io::InvalidData)),
            ErrorKind::Malformed
        );
        assert_eq!(
            ErrorKind::from_io(&Error::other("boom")),
            ErrorKind::Internal
        );
    }

    #[test]
    fn uri_userinfo_is_redacted() {
        let s = redact_secrets("dial mongodb://admin:hunter2@db:27017/app failed");
        assert_eq!(s, "dial mongodb://***@db:27017/app failed");
        assert!(!s.contains("hunter2") && !s.contains("admin"));
        assert_eq!(
            redact_secrets("postgres://db:5432/app"),
            "postgres://db:5432/app"
        );
    }

    #[test]
    fn authorization_and_key_values_are_redacted() {
        let s = redact_secrets("headers: Authorization: Bearer abc.def.ghi\nnext");
        assert!(!s.contains("abc.def.ghi"), "{s}");
        assert!(s.ends_with("\nnext"), "{s}");
        let s = redact_secrets("conn host=db user=app password=s3cr3t sslmode=require");
        assert_eq!(s, "conn host=db user=app password=*** sslmode=require");
        let s = redact_secrets("PG_PASSWORD: 'with space' API_TOKEN=xyz&x=1");
        assert!(!s.contains("with space") && !s.contains("xyz"), "{s}");
        // Lenguaje natural sin separador no se altera.
        let s = redact_secrets("password authentication failed for user \"app\"");
        assert_eq!(s, "password authentication failed for user \"app\"");
    }

    #[test]
    fn detail_is_bounded_and_control_free() {
        let long = "x".repeat(MAX_DETAIL_CHARS + 50);
        let f = DriverFailure::new(ErrorKind::Internal, "op", format!("{long}\r\nINJECT"));
        assert!(f.detail().chars().count() <= MAX_DETAIL_CHARS + 1);
        assert!(!f.detail().contains('\n') && !f.detail().contains('\r'));
        let f = DriverFailure::new(ErrorKind::Timeout, "pg_exec", "read\r\ntimeout");
        assert_eq!(f.detail(), "pg_exec: read  timeout");
        assert_eq!(f.to_string(), "timeout: pg_exec: read  timeout");
    }

    #[test]
    fn values_have_public_nokyma_shape() {
        let f = DriverFailure::new(ErrorKind::AuthFailed, "mongo_find_one", "auth required");
        match result_err(&f) {
            Value::Enum {
                enum_name,
                variant,
                args,
            } => {
                assert_eq!((enum_name.as_str(), variant.as_str()), ("Result", "Err"));
                assert!(matches!(
                    &args[0],
                    Value::Enum { enum_name, variant, args }
                        if enum_name == "DriverError" && variant == "Failure"
                        && matches!(&args[0], Value::Enum { variant, .. } if variant == "AuthFailed")
                ));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(matches!(
            into_result_value(Ok(Value::Int(1))),
            Value::Enum { variant, .. } if variant == "Ok"
        ));
    }
}
