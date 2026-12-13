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

/// Categoría cerrada de fallos recuperables expuesta como `ErrorKind` en Nokyma.
///
/// Cancelación, violaciones de contrato e invariantes internas **no** son
/// categorías de esta enumeración: no son fallos recuperables (ver §2 de la
/// especificación).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// La operación no terminó dentro de su plazo.
    Timeout,
    /// El servicio remoto no está disponible o rechazó/cortó la conexión.
    Unavailable,
    /// Credenciales ausentes, inválidas o rechazadas por el servicio.
    AuthFailed,
    /// Autenticado pero sin permiso, o fuera del alcance de la capacidad concedida.
    PermissionDenied,
    /// El recurso direccionado no existe (cuando no es un resultado de dominio legítimo).
    NotFound,
    /// Parámetros inválidos o fuera de límites detectados antes o por el servicio.
    InvalidInput,
    /// Conflicto de estado: duplicado, restricción violada, concurrencia optimista.
    Conflict,
    /// Cuota, tamaño, memoria o capacidad agotada.
    ResourceExhausted,
    /// Respuesta remota o dato persistido mal formado / protocolo violado.
    Malformed,
    /// Escritura cuyo resultado es desconocido (p. ej. conexión perdida durante COMMIT).
    AmbiguousWrite,
    /// Fallo del driver no clasificable en las categorías anteriores.
    Internal,
}

impl ErrorKind {
    /// Todas las categorías en orden canónico (fuente única para el ADT predeclarado).
    pub const ALL: [ErrorKind; 11] = [
        ErrorKind::Timeout,
        ErrorKind::Unavailable,
        ErrorKind::AuthFailed,
        ErrorKind::PermissionDenied,
        ErrorKind::NotFound,
        ErrorKind::InvalidInput,
        ErrorKind::Conflict,
        ErrorKind::ResourceExhausted,
        ErrorKind::Malformed,
        ErrorKind::AmbiguousWrite,
        ErrorKind::Internal,
    ];

    /// Nombre de la variante Nokyma (`ErrorKind::<nombre>`).
    pub fn variant_name(self) -> &'static str {
        match self {
            ErrorKind::Timeout => "Timeout",
            ErrorKind::Unavailable => "Unavailable",
            ErrorKind::AuthFailed => "AuthFailed",
            ErrorKind::PermissionDenied => "PermissionDenied",
            ErrorKind::NotFound => "NotFound",
            ErrorKind::InvalidInput => "InvalidInput",
            ErrorKind::Conflict => "Conflict",
            ErrorKind::ResourceExhausted => "ResourceExhausted",
            ErrorKind::Malformed => "Malformed",
            ErrorKind::AmbiguousWrite => "AmbiguousWrite",
            ErrorKind::Internal => "Internal",
        }
    }

    /// Código estable legible por máquinas (snake_case), idéntico a `error_kind_code` en `std/result.nk`.
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::Timeout => "timeout",
            ErrorKind::Unavailable => "unavailable",
            ErrorKind::AuthFailed => "auth_failed",
            ErrorKind::PermissionDenied => "permission_denied",
            ErrorKind::NotFound => "not_found",
            ErrorKind::InvalidInput => "invalid_input",
            ErrorKind::Conflict => "conflict",
            ErrorKind::ResourceExhausted => "resource_exhausted",
            ErrorKind::Malformed => "malformed",
            ErrorKind::AmbiguousWrite => "ambiguous_write",
            ErrorKind::Internal => "internal",
        }
    }

    /// Clasificación determinista de errores de E/S del sistema operativo.
    pub fn from_io(err: &std::io::Error) -> ErrorKind {
        use std::io::ErrorKind as Io;
        match err.kind() {
            Io::TimedOut | Io::WouldBlock => ErrorKind::Timeout,
            Io::ConnectionRefused
            | Io::ConnectionReset
            | Io::ConnectionAborted
            | Io::NotConnected
            | Io::BrokenPipe
            | Io::AddrNotAvailable
            | Io::AddrInUse
            | Io::HostUnreachable
            | Io::NetworkUnreachable
            | Io::NetworkDown => ErrorKind::Unavailable,
            Io::NotFound => ErrorKind::NotFound,
            Io::PermissionDenied | Io::ReadOnlyFilesystem => ErrorKind::PermissionDenied,
            Io::AlreadyExists | Io::DirectoryNotEmpty => ErrorKind::Conflict,
            Io::InvalidInput | Io::InvalidFilename | Io::IsADirectory | Io::NotADirectory => {
                ErrorKind::InvalidInput
            }
            Io::InvalidData | Io::UnexpectedEof => ErrorKind::Malformed,
            Io::OutOfMemory | Io::StorageFull | Io::QuotaExceeded | Io::FileTooLarge => {
                ErrorKind::ResourceExhausted
            }
            _ => ErrorKind::Internal,
        }
    }

    /// Valor Nokyma `ErrorKind::<variante>`.
    pub fn to_value(self) -> Value {
        Value::Enum {
            enum_name: "ErrorKind".into(),
            variant: self.variant_name().into(),
            args: vec![],
        }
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

    /// Detalle público ya redactado.
    pub fn detail(&self) -> &str {
        &self.detail
    }

    /// Valor Nokyma `DriverError::Failure(ErrorKind::<k>, "<detalle>")`.
    pub fn to_value(&self) -> Value {
        Value::Enum {
            enum_name: "DriverError".into(),
            variant: "Failure".into(),
            args: vec![self.kind.to_value(), Value::String(self.detail.clone())],
        }
    }
}

impl std::fmt::Display for DriverFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind.code(), self.detail)
    }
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
    let mut count = 0usize;
    for ch in redacted.chars() {
        if count == MAX_DETAIL_CHARS {
            out.push('…');
            break;
        }
        out.push(if ch.is_control() { ' ' } else { ch });
        count += 1;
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
/// 3. `<clave sensible>=valor` / `<clave sensible>: valor` → `<clave>=***`.
pub fn redact_secrets(input: &str) -> String {
    let step1 = redact_uri_userinfo(input);
    let step2 = redact_authorization(&step1);
    redact_key_values(&step2)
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
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let mut matched = None;
        for key in SECRET_KEYS {
            if lower[i..].starts_with(key) {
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
