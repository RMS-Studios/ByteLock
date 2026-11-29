// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! The layout of the encrypted contents: a list of folders and files
//! followed by an end marker and, at padded levels, zero bytes.
//!
//! ```text
//! folder: 0x01  path_len:u16  path
//! file:   0x02  path_len:u16  path  size:u64  bytes
//! end:    0x00
//! ```
//!
//! Paths are relative, `/`-separated UTF-8. Names live only in here, so
//! they are encrypted along with the data at every level.

use crate::error::{Error, Result};

pub const TAG_END: u8 = 0;
pub const TAG_DIR: u8 = 1;
pub const TAG_FILE: u8 = 2;
pub const MAX_PATH_BYTES: usize = 4096;

/// Bytes an entry's header takes in the contents (not counting file data).
pub fn entry_overhead(path: &str, is_file: bool) -> u64 {
    1 + 2 + path.len() as u64 + if is_file { 8 } else { 0 }
}

/// Size the contents are padded to: Padmé (Nikitin et al., 2019), which
/// rounds a length so it leaks only O(log log n) bits, at most ~12% bigger,
/// and never below `floor`.
pub fn padded_len(len: u64, floor: u64) -> u64 {
    padme(len).max(floor)
}

pub fn padme(len: u64) -> u64 {
    if len < 2 {
        return len;
    }
    let e = 63 - len.leading_zeros() as u64; // floor(log2 len)
    let s = 64 - e.leading_zeros() as u64; // floor(log2 e) + 1
    let last_bits = e - s;
    let mask = (1u64 << last_bits) - 1;
    len.checked_add(mask).map_or(len, |v| v & !mask)
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Checks one path component: it must be a plain name that is safe to
/// create on Windows, macOS and Linux and can't climb out of the folder.
pub fn check_name(name: &str) -> Result<()> {
    let bad = |why: &str| {
        Err(Error::Invalid(format!(
            "unsupported file name {name:?}: {why}"
        )))
    };
    if name.is_empty() || name == "." || name == ".." {
        return bad("not a plain name");
    }
    if let Some(c) = name
        .chars()
        .find(|&c| c.is_control() || "\\/:*?\"<>|".contains(c))
    {
        return bad(&format!("contains {c:?}"));
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return bad("ends with a space or dot");
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return bad("reserved name on Windows");
    }
    Ok(())
}

/// Checks a stored relative path and splits it into its components.
pub fn check_path(path: &str) -> Result<Vec<&str>> {
    if path.is_empty() || path.len() > MAX_PATH_BYTES {
        return Err(Error::Invalid("unsupported path length".into()));
    }
    let parts: Vec<&str> = path.split('/').collect();
    for p in &parts {
        check_name(p)?;
    }
    Ok(parts)
}
