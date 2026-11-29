// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// The authentication tag didn't match. ByteLock stores nothing that
    /// could tell a wrong key apart from a damaged file, by design.
    #[error("can't decrypt: wrong key, or the file has been damaged or changed")]
    WrongKeyOrCorrupt,

    #[error("can't decrypt: this isn't a ByteLock file")]
    NotBytelock,

    /// A header layout this build doesn't know.
    #[error(
        "can't decrypt: this file uses header format {0}, which this version of ByteLock doesn't know. \
         Update ByteLock to open it"
    )]
    UnsupportedVersion(u8),

    /// The file was encrypted with a method version newer than this build
    /// supports (e.g. the file is v3, this build goes up to v2).
    #[error(
        "can't decrypt: this file uses encryption v{file}, but this version of ByteLock only supports up to \
         v{supported}. Update ByteLock to open it{}",
        made_by_note(.made_by)
    )]
    UnsupportedMethod {
        file: u16,
        supported: u16,
        made_by: Option<String>,
    },

    /// The file needs a header field this build doesn't know: a newer
    /// ByteLock made it.
    #[error(
        "can't decrypt: this file needs features from a newer version of ByteLock. Update ByteLock to open it{}",
        made_by_note(.made_by)
    )]
    NeedsNewer { made_by: Option<String> },

    /// The header (metadata) couldn't be read: damaged, cut short or
    /// tampered with. Nothing was decrypted or written.
    #[error("can't decrypt: this file's metadata is corrupted ({0})")]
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

fn made_by_note(made_by: &Option<String>) -> String {
    made_by
        .as_ref()
        .map(|b| format!(" (the file was made by build {b})"))
        .unwrap_or_default()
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
