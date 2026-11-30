//! Library-wide error type.
//!
//! The CLI is a thin port: it maps [`Error::Usage`] to exit code 2 and every
//! other variant to exit code 1. Library callers (GUI, daemon, tests) get a
//! single type with a stable `Display` message instead of mixing `String`,
//! `html::Error` and a binary-private `CliError`.
//!
//! Low-level parsers still return `String`; `From<String>` lifts them into
//! [`Error::Parse`] at the pipeline boundary so their actionable text survives.

use std::fmt;

/// Result alias for all public library entry points.
pub type Result<T> = std::result::Result<T, Error>;

/// Object-count between two cancellation checks in a hot scan loop.
///
/// A stage-boundary check alone can delay cancellation for the whole parse;
/// checking every object would add tens of thousands of indirect calls. This
/// keeps the worst-case wait bounded without putting a virtual call into the
/// inner byte-scan path.
pub const OBJECT_CANCEL_CHECK_INTERVAL: usize = 1024;

/// Check a cancellation callback and return a typed stage error when requested.
///
/// Callers must never continue with partially built data after this returns
/// `Err`; the result is the only signal that keeps half-built IR off the
/// delivery path.
pub fn check_cancel(cancel: &dyn Fn() -> bool, stage: &'static str) -> Result<()> {
    if cancel() {
        Err(Error::Cancelled(stage))
    } else {
        Ok(())
    }
}

#[derive(Debug)]
pub enum Error {
    /// Invalid invocation or input contract. CLI exit code 2.
    Usage(String),
    /// Filesystem / I/O failure.
    Io(String),
    /// Parse, deserialise, or schema-version failure.
    Parse(String),
    /// Template resolution or placeholder failure.
    Template(String),
    /// Cancellation requested. Holds the logical stage name for the event log.
    Cancelled(&'static str),
}

impl Error {
    pub fn usage(message: impl Into<String>) -> Self {
        Self::Usage(message.into())
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::Io(message.into())
    }

    pub fn parse(message: impl Into<String>) -> Self {
        Self::Parse(message.into())
    }

    pub fn template(message: impl Into<String>) -> Self {
        Self::Template(message.into())
    }

    /// True for exit-code-2 errors (bad arguments / bad input contract).
    pub fn is_usage(&self) -> bool {
        matches!(self, Self::Usage(_))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(m) => write!(f, "{m}"),
            Self::Io(m) => write!(f, "io: {m}"),
            Self::Parse(m) => write!(f, "parse: {m}"),
            Self::Template(m) => write!(f, "template: {m}"),
            Self::Cancelled(stage) => write!(f, "cancelled at {stage}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::Parse(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self::Parse(message.to_owned())
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self::Parse(err.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

impl From<crate::html::Error> for Error {
    fn from(err: crate::html::Error) -> Self {
        match err {
            crate::html::Error::Io(m) => Self::Io(m),
            crate::html::Error::Parse(m) => Self::Parse(m),
            crate::html::Error::Template(m) => Self::Template(m),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_errors_keep_their_message() {
        let e = Error::from("bad magic".to_string());
        assert_eq!(e.to_string(), "parse: bad magic");
        assert!(!e.is_usage());
    }

    #[test]
    fn usage_is_distinguished_from_runtime() {
        assert!(Error::usage("missing argument").is_usage());
        assert!(!Error::io("disk full").is_usage());
    }

    #[test]
    fn check_cancel_returns_typed_stage_error() {
        assert!(check_cancel(&|| false, "parse").is_ok());
        assert!(matches!(
            check_cancel(&|| true, "parse"),
            Err(Error::Cancelled("parse"))
        ));
    }
}
