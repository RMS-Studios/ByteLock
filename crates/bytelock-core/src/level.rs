// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! Strength levels.
//!
//! Every level uses the same cipher (XChaCha20-Poly1305 with a 256-bit key).
//! What changes is how expensive it is to turn a passphrase into that key
//! (Argon2id memory and passes), which is what slows down someone guessing
//! passphrases, and how much the encrypted file's size gives away.

/// How hard ByteLock works to protect a file. See [`Level::describe`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    Min,
    Standard,
    High,
    Max,
}

/// Argon2id cost parameters, stored in each file's header so that a file
/// can always be opened with the settings it was made with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    /// Memory in KiB.
    pub mem_kib: u32,
    /// Number of passes over that memory.
    pub iterations: u32,
    /// Parallel lanes.
    pub lanes: u32,
}

impl KdfParams {
    pub fn mem_mib(&self) -> u32 {
        self.mem_kib / 1024
    }
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Min, Level::Standard, Level::High, Level::Max];

    pub fn id(self) -> u8 {
        match self {
            Level::Min => 0,
            Level::Standard => 1,
            Level::High => 2,
            Level::Max => 3,
        }
    }

    pub fn from_id(id: u8) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Level::Min => "min",
            Level::Standard => "standard",
            Level::High => "high",
            Level::Max => "max",
        }
    }

    pub fn parse(s: &str) -> Option<Level> {
        let s = s.trim().to_ascii_lowercase();
        match s.as_str() {
            "min" | "minimum" | "low" | "0" => Some(Level::Min),
            "standard" | "std" | "normal" | "medium" | "1" => Some(Level::Standard),
            "high" | "2" => Some(Level::High),
            "max" | "maximum" | "3" => Some(Level::Max),
            _ => None,
        }
    }

    /// Argon2id settings for new files at this level.
    pub fn kdf(self) -> KdfParams {
        // Min is OWASP's recommended floor for Argon2id (19 MiB, 2 passes).
        let (mib, iterations) = match self {
            Level::Min => (19, 2),
            Level::Standard => (64, 3),
            Level::High => (256, 4),
            Level::Max => (1024, 4),
        };
        KdfParams {
            mem_kib: mib * 1024,
            iterations,
            lanes: 1,
        }
    }

    /// Smallest size the encrypted contents are padded to, or `None` when
    /// this level stores them at their real size.
    pub fn pad_floor(self) -> Option<u64> {
        match self {
            Level::Min | Level::Standard => None,
            Level::High => Some(4 * 1024),
            Level::Max => Some(64 * 1024),
        }
    }

    /// Whether a new file gets a random name instead of `<original>.blk`.
    pub fn random_name(self) -> bool {
        matches!(self, Level::High | Level::Max)
    }

    /// One-line summary for menus.
    pub fn summary(self) -> &'static str {
        match self {
            Level::Min => "fast key check, real size and name visible",
            Level::Standard => "recommended for most files",
            Level::High => "slower key check, size rounded, random file name",
            Level::Max => "slowest key check (needs 1 GiB RAM), size rounded, random name",
        }
    }

    /// Plain explanation of what this level does and does not do.
    pub fn describe(self) -> String {
        let k = self.kdf();
        let mut s = format!(
            "Each key attempt runs Argon2id over {} MiB of memory, {} passes. ",
            k.mem_mib(),
            k.iterations
        );
        s.push_str(match self {
            Level::Min => "Opening is near-instant, but a guesser can try keys fastest at this level.",
            Level::Standard => "Opening takes a fraction of a second; each guess costs about 5x more work than at Min.",
            Level::High => "Opening takes around a second; each guess costs about 25x more work than at Min.",
            Level::Max => "Opening takes a few seconds and needs 1 GiB of free RAM; each guess costs about 100x more work than at Min.",
        });
        match self.pad_floor() {
            None => s.push_str(" The encrypted file is about as big as the original."),
            Some(_) => s.push_str(
                " The size is rounded up (at most about 12% bigger) so it reveals less about the contents, \
                 and the file gets a random name.",
            ),
        }
        s
    }
}

impl std::fmt::Display for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}
