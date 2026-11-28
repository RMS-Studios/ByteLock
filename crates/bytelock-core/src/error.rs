use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// The authentication tag didn't match. ByteLock stores nothing that
    /// could tell a wrong key apart from a damaged file, by design.
    #[error("wrong key, or the file has been damaged or changed")]
    WrongKeyOrCorrupt,

    #[error("not a ByteLock file")]
    NotBytelock,

    #[error("this file was made by a newer version of ByteLock (format {0})")]
    UnsupportedVersion(u8),

    #[error("the file's header is damaged ({0})")]
    BadHeader(&'static str),

    #[error("{0}")]
    Invalid(String),

    #[error("{} already exists (turn on overwrite to replace it)", .0.display())]
    Exists(PathBuf),

    #[error("cancelled")]
    Cancelled,

    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
}

/// Marker carried inside an `io::Error` when a chunk fails to authenticate,
/// so it survives being passed through `Read`/`Write` code.
#[derive(Debug)]
pub(crate) struct AuthFailed;

impl std::fmt::Display for AuthFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("authentication failed")
    }
}

impl std::error::Error for AuthFailed {}

#[derive(Debug)]
pub(crate) struct CancelledIo;

impl std::fmt::Display for CancelledIo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for CancelledIo {}

pub(crate) fn auth_failed() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, AuthFailed)
}

pub(crate) fn cancelled_io() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Interrupted, CancelledIo)
}

pub(crate) trait IoContext<T> {
    fn ctx(self, what: impl FnOnce() -> String) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn ctx(self, what: impl FnOnce() -> String) -> Result<T> {
        self.map_err(|e| from_io(e, what))
    }
}

pub(crate) fn from_io(e: std::io::Error, what: impl FnOnce() -> String) -> Error {
    if let Some(inner) = e.get_ref() {
        if inner.is::<AuthFailed>() {
            return Error::WrongKeyOrCorrupt;
        }
        if inner.is::<CancelledIo>() {
            return Error::Cancelled;
        }
    }
    Error::Io {
        context: what(),
        source: e,
    }
}
