//! Shared typed failure vocabulary for external Nokyma drivers.
//!
//! This crate is deliberately independent from the compiler/runtime so protocol
//! adapters can preserve failure classification without depending on `nokymac`.

use std::fmt;

/// Stable public failure categories shared by Rust adapters and native Nokyma drivers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    Timeout,
    Unavailable,
    AuthFailed,
    PermissionDenied,
    NotFound,
    InvalidInput,
    Conflict,
    ResourceExhausted,
    Malformed,
    AmbiguousWrite,
    Internal,
}

impl ErrorKind {
    pub const ALL: [ErrorKind; 11] = [
        Self::Timeout,
        Self::Unavailable,
        Self::AuthFailed,
        Self::PermissionDenied,
        Self::NotFound,
        Self::InvalidInput,
        Self::Conflict,
        Self::ResourceExhausted,
        Self::Malformed,
        Self::AmbiguousWrite,
        Self::Internal,
    ];

    pub fn variant_name(self) -> &'static str {
        match self {
            Self::Timeout => "Timeout",
            Self::Unavailable => "Unavailable",
            Self::AuthFailed => "AuthFailed",
            Self::PermissionDenied => "PermissionDenied",
            Self::NotFound => "NotFound",
            Self::InvalidInput => "InvalidInput",
            Self::Conflict => "Conflict",
            Self::ResourceExhausted => "ResourceExhausted",
            Self::Malformed => "Malformed",
            Self::AmbiguousWrite => "AmbiguousWrite",
            Self::Internal => "Internal",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Unavailable => "unavailable",
            Self::AuthFailed => "auth_failed",
            Self::PermissionDenied => "permission_denied",
            Self::NotFound => "not_found",
            Self::InvalidInput => "invalid_input",
            Self::Conflict => "conflict",
            Self::ResourceExhausted => "resource_exhausted",
            Self::Malformed => "malformed",
            Self::AmbiguousWrite => "ambiguous_write",
            Self::Internal => "internal",
        }
    }

    pub fn from_io(err: &std::io::Error) -> Self {
        use std::io::ErrorKind as Io;
        match err.kind() {
            Io::TimedOut | Io::WouldBlock => Self::Timeout,
            Io::ConnectionRefused
            | Io::ConnectionReset
            | Io::ConnectionAborted
            | Io::NotConnected
            | Io::BrokenPipe
            | Io::AddrNotAvailable
            | Io::AddrInUse
            | Io::HostUnreachable
            | Io::NetworkUnreachable
            | Io::NetworkDown => Self::Unavailable,
            Io::NotFound => Self::NotFound,
            Io::PermissionDenied | Io::ReadOnlyFilesystem => Self::PermissionDenied,
            Io::AlreadyExists | Io::DirectoryNotEmpty => Self::Conflict,
            Io::InvalidInput | Io::InvalidFilename | Io::IsADirectory | Io::NotADirectory => {
                Self::InvalidInput
            }
            Io::InvalidData | Io::UnexpectedEof => Self::Malformed,
            Io::OutOfMemory | Io::StorageFull | Io::QuotaExceeded | Io::FileTooLarge => {
                Self::ResourceExhausted
            }
            _ => Self::Internal,
        }
    }
}

/// How far an operation progressed when the adapter observed the failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FailurePhase {
    /// Failure while establishing or authenticating a connection.
    Connecting,
    /// Failure before any operation bytes were handed to the transport.
    BeforeSend,
    /// A write/flush began; some or all request bytes may have reached the server.
    Sending,
    /// The request was sent and the adapter was waiting for its response.
    AwaitingResponse,
    /// A response arrived but could not be decoded or validated.
    ProcessingResponse,
}

/// Machine-readable retry guidance. This is a conservative transport contract,
/// not a guarantee that a domain-level retry will succeed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RetryDisposition {
    /// The adapter proves that no operation bytes reached the transport.
    Safe,
    /// Retry only the complete transaction, and only after rollback is confirmed.
    AfterRollback,
    /// Retrying the same operation is not an appropriate recovery action.
    Never,
    /// The operation may have reached the server; reconcile before proceeding.
    Unknown,
}

impl RetryDisposition {
    pub fn variant_name(self) -> &'static str {
        match self {
            Self::Safe => "Safe",
            Self::AfterRollback => "AfterRollback",
            Self::Never => "Never",
            Self::Unknown => "Unknown",
        }
    }
}

/// Typed driver failure. `detail` is private to the Rust boundary and must be
/// sanitized before it is exposed to Nokyma source code or user-facing logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverError {
    pub kind: ErrorKind,
    pub phase: FailurePhase,
    pub code: Option<String>,
    pub retry: RetryDisposition,
    detail: String,
}

impl DriverError {
    pub fn new(kind: ErrorKind, phase: FailurePhase, detail: impl Into<String>) -> Self {
        Self {
            kind,
            phase,
            code: None,
            retry: RetryDisposition::Unknown,
            detail: detail.into(),
        }
    }

    pub fn with_code(
        kind: ErrorKind,
        phase: FailurePhase,
        code: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            phase,
            code: Some(code.into()),
            retry: RetryDisposition::Unknown,
            detail: detail.into(),
        }
    }

    /// Set the retry contract explicitly after protocol evidence is evaluated.
    pub fn with_retry(mut self, retry: RetryDisposition) -> Self {
        self.retry = retry;
        self
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }

    pub fn is_post_send(&self) -> bool {
        matches!(
            self.phase,
            FailurePhase::Sending
                | FailurePhase::AwaitingResponse
                | FailurePhase::ProcessingResponse
        )
    }
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.code {
            Some(code) => write!(f, "{} [{}]: {}", self.kind.code(), code, self.detail),
            None => write!(f, "{}: {}", self.kind.code(), self.detail),
        }
    }
}

impl std::error::Error for DriverError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_kind_names_and_codes_are_stable_and_unique() {
        let names: std::collections::HashSet<_> = ErrorKind::ALL
            .iter()
            .map(|kind| kind.variant_name())
            .collect();
        let codes: std::collections::HashSet<_> =
            ErrorKind::ALL.iter().map(|kind| kind.code()).collect();
        assert_eq!(names.len(), ErrorKind::ALL.len());
        assert_eq!(codes.len(), ErrorKind::ALL.len());
        assert_eq!(ErrorKind::AmbiguousWrite.code(), "ambiguous_write");
    }

    #[test]
    fn retry_disposition_defaults_to_unknown_and_can_be_set_explicitly() {
        let error = DriverError::new(ErrorKind::Unavailable, FailurePhase::Sending, "write");
        assert_eq!(error.retry, RetryDisposition::Unknown);
        let safe = error.with_retry(RetryDisposition::Safe);
        assert_eq!(safe.retry, RetryDisposition::Safe);
        assert_eq!(
            RetryDisposition::AfterRollback.variant_name(),
            "AfterRollback"
        );
    }

    #[test]
    fn post_send_phase_is_explicit() {
        let connecting = DriverError::new(ErrorKind::Unavailable, FailurePhase::Connecting, "dial");
        let before_send =
            DriverError::new(ErrorKind::Unavailable, FailurePhase::BeforeSend, "checkout");
        let sending = DriverError::new(ErrorKind::Unavailable, FailurePhase::Sending, "write");
        let awaiting_response =
            DriverError::new(ErrorKind::Timeout, FailurePhase::AwaitingResponse, "read");

        assert!(!connecting.is_post_send());
        assert!(!before_send.is_post_send());
        assert!(sending.is_post_send());
        assert!(awaiting_response.is_post_send());
    }
}
