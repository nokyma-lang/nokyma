//! Strict PostgreSQL ErrorResponse and ReadyForQuery decoding.
//!
//! This module preserves protocol facts at the wire boundary. In particular,
//! a server ErrorResponse is not equivalent to a transport failure: the
//! accompanying ReadyForQuery status determines whether a transaction is idle,
//! active, or aborted.

use nokyma_driver_error::{DriverError, ErrorKind, FailurePhase, RetryDisposition};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadyForQueryStatus {
    Idle,
    InTransaction,
    FailedTransaction,
}

impl ReadyForQueryStatus {
    pub fn parse(payload: &[u8]) -> Result<Self, DriverError> {
        if payload.len() != 1 {
            return Err(DriverError::new(
                ErrorKind::Malformed,
                FailurePhase::ProcessingResponse,
                "PostgreSQL ReadyForQuery payload must contain exactly one status byte",
            )
            .with_retry(RetryDisposition::Unknown));
        }
        match payload[0] {
            b'I' => Ok(Self::Idle),
            b'T' => Ok(Self::InTransaction),
            b'E' => Ok(Self::FailedTransaction),
            _ => Err(DriverError::new(
                ErrorKind::Malformed,
                FailurePhase::ProcessingResponse,
                "PostgreSQL ReadyForQuery contains an unknown transaction status",
            )
            .with_retry(RetryDisposition::Unknown)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PgServerError {
    pub sqlstate: String,
    pub message: String,
}

impl PgServerError {
    /// Convert a server-rejected statement into a typed driver failure.
    /// Retry guidance is conservative and depends on confirmed transaction state.
    pub fn into_driver_error(
        self,
        phase: FailurePhase,
        status: ReadyForQueryStatus,
    ) -> DriverError {
        let (kind, retry) = classify_sqlstate(&self.sqlstate, status);
        DriverError::with_code(kind, phase, self.sqlstate, self.message).with_retry(retry)
    }
}

/// Decode PostgreSQL ErrorResponse fields, rejecting malformed framing rather
/// than silently accepting a truncated SQLSTATE or message.
pub fn parse_error_response(payload: &[u8]) -> Result<PgServerError, DriverError> {
    let malformed = || {
        DriverError::new(
            ErrorKind::Malformed,
            FailurePhase::ProcessingResponse,
            "PostgreSQL ErrorResponse is malformed",
        )
        .with_retry(RetryDisposition::Unknown)
    };

    if payload.is_empty() {
        return Err(malformed());
    }
    let mut pos = 0usize;
    let mut sqlstate: Option<String> = None;
    let mut message: Option<String> = None;
    let mut terminated = false;

    while pos < payload.len() {
        let field = payload[pos];
        pos += 1;
        if field == 0 {
            terminated = true;
            break;
        }
        let tail = &payload[pos..];
        let rel_end = tail
            .iter()
            .position(|byte| *byte == 0)
            .ok_or_else(malformed)?;
        let value_bytes = &tail[..rel_end];
        let value = std::str::from_utf8(value_bytes).map_err(|_| malformed())?;
        match field {
            b'C' => {
                if sqlstate.replace(value.to_owned()).is_some() {
                    return Err(malformed());
                }
            }
            b'M' => {
                if message.replace(value.to_owned()).is_some() {
                    return Err(malformed());
                }
            }
            _ => {}
        }
        pos += rel_end + 1;
    }

    if !terminated || pos != payload.len() {
        return Err(malformed());
    }
    let sqlstate = sqlstate.ok_or_else(malformed)?;
    if sqlstate.len() != 5
        || !sqlstate
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'Z').contains(&b))
    {
        return Err(malformed());
    }
    let message = message.ok_or_else(malformed)?;
    Ok(PgServerError { sqlstate, message })
}

fn classify_sqlstate(code: &str, status: ReadyForQueryStatus) -> (ErrorKind, RetryDisposition) {
    if code == "40003" {
        return (ErrorKind::AmbiguousWrite, RetryDisposition::Unknown);
    }
    if code == "40001" || code == "40P01" {
        return (
            ErrorKind::Conflict,
            if status == ReadyForQueryStatus::FailedTransaction {
                RetryDisposition::AfterRollback
            } else {
                RetryDisposition::Unknown
            },
        );
    }
    if code.starts_with("08") {
        return (ErrorKind::Unavailable, RetryDisposition::Unknown);
    }
    if code.starts_with("28") {
        return (ErrorKind::AuthFailed, RetryDisposition::Never);
    }
    if code == "42501" {
        return (ErrorKind::PermissionDenied, RetryDisposition::Never);
    }
    if code.starts_with("23") {
        return (ErrorKind::Conflict, RetryDisposition::Never);
    }
    if code.starts_with("22") {
        return (ErrorKind::InvalidInput, RetryDisposition::Never);
    }
    if code.starts_with("53") {
        return (ErrorKind::ResourceExhausted, RetryDisposition::Never);
    }
    // query_canceled does not identify whether a user cancellation or a
    // statement timeout caused it. Do not claim Timeout without that context.
    if code == "57014" {
        return (ErrorKind::Internal, RetryDisposition::Never);
    }
    (ErrorKind::Internal, RetryDisposition::Never)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error_payload(code: &str, message: &str) -> Vec<u8> {
        let mut payload = vec![b'C'];
        payload.extend_from_slice(code.as_bytes());
        payload.push(0);
        payload.push(b'M');
        payload.extend_from_slice(message.as_bytes());
        payload.extend_from_slice(&[0, 0]);
        payload
    }

    #[test]
    fn ready_for_query_preserves_all_three_server_states() {
        assert_eq!(
            ReadyForQueryStatus::parse(b"I").unwrap(),
            ReadyForQueryStatus::Idle
        );
        assert_eq!(
            ReadyForQueryStatus::parse(b"T").unwrap(),
            ReadyForQueryStatus::InTransaction
        );
        assert_eq!(
            ReadyForQueryStatus::parse(b"E").unwrap(),
            ReadyForQueryStatus::FailedTransaction
        );
    }

    #[test]
    fn ready_for_query_rejects_missing_extra_and_unknown_status() {
        assert!(ReadyForQueryStatus::parse(b"").is_err());
        assert!(ReadyForQueryStatus::parse(b"IX").is_err());
        assert!(ReadyForQueryStatus::parse(b"?").is_err());
    }

    #[test]
    fn error_response_preserves_sqlstate_and_message() {
        let parsed = parse_error_response(&error_payload("23505", "duplicate key")).unwrap();
        assert_eq!(parsed.sqlstate, "23505");
        assert_eq!(parsed.message, "duplicate key");
    }

    #[test]
    fn malformed_error_response_is_not_silently_accepted() {
        assert!(parse_error_response(&[]).is_err());
        assert!(parse_error_response(b"C23505").is_err());
        assert!(parse_error_response(b"Cbad\0Mbad\0\0").is_err());
        assert!(parse_error_response(&error_payload("23abc", "lowercase SQLSTATE")).is_err());
        assert!(parse_error_response(b"C23505\0C23506\0Mduplicate fields\0\0").is_err());
        assert!(parse_error_response(b"C23505\0Mfirst\0Msecond\0\0").is_err());
    }

    #[test]
    fn sqlstate_retry_policy_requires_confirmed_aborted_transaction() {
        let aborted = ReadyForQueryStatus::FailedTransaction;
        let idle = ReadyForQueryStatus::Idle;
        let serialization =
            parse_error_response(&error_payload("40001", "serialization failure")).unwrap();
        let err = serialization
            .clone()
            .into_driver_error(FailurePhase::AwaitingResponse, aborted);
        assert_eq!(err.kind, ErrorKind::Conflict);
        assert_eq!(err.retry, RetryDisposition::AfterRollback);
        let uncertain = serialization.into_driver_error(FailurePhase::AwaitingResponse, idle);
        assert_eq!(uncertain.retry, RetryDisposition::Unknown);

        let constraint = parse_error_response(&error_payload("23505", "duplicate"))
            .unwrap()
            .into_driver_error(FailurePhase::AwaitingResponse, aborted);
        assert_eq!(constraint.retry, RetryDisposition::Never);
    }

    #[test]
    fn unknown_completion_is_always_ambiguous() {
        let err = parse_error_response(&error_payload("40003", "completion unknown"))
            .unwrap()
            .into_driver_error(
                FailurePhase::AwaitingResponse,
                ReadyForQueryStatus::FailedTransaction,
            );
        assert_eq!(err.kind, ErrorKind::AmbiguousWrite);
        assert_eq!(err.retry, RetryDisposition::Unknown);
    }
}
