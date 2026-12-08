//! The crate's error type.
use std::fmt;

/// Every error justjp2 returns.
#[derive(Debug)]
#[non_exhaustive]
pub enum Jp2Error {
    /// An I/O error.
    Io(std::io::Error),
    /// A marker that is not valid where it was found.
    InvalidMarker(u16),
    /// Input that breaks ITU-T T.800, or a caller's argument the input cannot satisfy.
    InvalidData(String),
    /// A valid feature this crate does not decode, or encoding.
    UnsupportedFeature(String),
    /// A buffer smaller than what was asked of it.
    BufferTooSmall { need: usize, have: usize },
    /// A read or write past the end of its data.
    OutOfBounds { offset: usize, len: usize },
    /// A call made in a state that does not allow it.
    InvalidState(String),
    /// The decode would allocate more than its limit, and stopped before the
    /// allocation that would pass it. `limit` is the limit in bytes; `needed`
    /// is the bytes the decode had counted, the refused allocation included,
    /// so the whole decode needs at least that many. [`u64::MAX`] stands for
    /// more than a `u64` holds.
    LimitExceeded { limit: u64, needed: u64 },
}

impl fmt::Display for Jp2Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::InvalidMarker(m) => write!(f, "invalid marker: 0x{m:04X}"),
            Self::InvalidData(msg) => write!(f, "invalid data: {msg}"),
            Self::UnsupportedFeature(msg) => write!(f, "unsupported feature: {msg}"),
            Self::BufferTooSmall { need, have } => {
                write!(f, "buffer too small: need {need}, have {have}")
            }
            Self::OutOfBounds { offset, len } => {
                write!(f, "out of bounds: offset {offset}, length {len}")
            }
            Self::InvalidState(msg) => write!(f, "invalid state: {msg}"),
            Self::LimitExceeded { limit, needed } => write!(
                f,
                "allocation limit exceeded: the decode needs at least {needed} bytes, \
                 the limit is {limit}"
            ),
        }
    }
}

impl std::error::Error for Jp2Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Jp2Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// `Result` with [`Jp2Error`].
pub type Result<T> = std::result::Result<T, Jp2Error>;
