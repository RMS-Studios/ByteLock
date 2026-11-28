//! The unencrypted header at the start of every `.blk` file.
//!
//! ```text
//! magic        8   "BYTELOCK"
//! version      1   1
//! level        1   0..=3 (informational; the KDF fields below are what count)
//! flags        1   bit 0: contents are padded
//! kdf          1   1 = Argon2id v1.3
//! mem_kib      4   little-endian
//! iterations   4
//! lanes        4
//! salt        16   random
//! nonce       19   random XChaCha20-Poly1305 STREAM nonce prefix
//! hint_len     2
//! hint         n   UTF-8, may be empty
//! ```
//!
//! There is no key hash or key check value. The whole header is fed to the
//! cipher as associated data for every chunk, so changing any byte of it
//! (the hint included) makes decryption fail.

use std::io::Read;

use crate::error::{Error, IoContext, Result};
use crate::level::{KdfParams, Level};

pub const MAGIC: &[u8; 8] = b"BYTELOCK";
pub const VERSION: u8 = 1;
pub const SALT_LEN: usize = 16;
pub const NONCE_PREFIX_LEN: usize = 19;
pub const MAX_HINT_BYTES: usize = 1024;
const KDF_ARGON2ID: u8 = 1;
const FLAG_PADDED: u8 = 1;

/// Refuse to spend more than this on a file's key derivation, so a crafted
/// header can't make ByteLock allocate unbounded memory.
const MAX_MEM_KIB: u32 = 4 * 1024 * 1024;
const MAX_ITERATIONS: u32 = 64;
const MAX_LANES: u32 = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub level: Level,
    pub padded: bool,
    pub kdf: KdfParams,
    pub salt: [u8; SALT_LEN],
    pub nonce_prefix: [u8; NONCE_PREFIX_LEN],
    pub hint: String,
}

impl Header {
    pub fn new(level: Level, hint: &str) -> Result<Header> {
        let mut salt = [0u8; SALT_LEN];
        let mut nonce_prefix = [0u8; NONCE_PREFIX_LEN];
        random(&mut salt)?;
        random(&mut nonce_prefix)?;
        Ok(Header {
            level,
            padded: level.pad_floor().is_some(),
            kdf: level.kdf(),
            salt,
            nonce_prefix,
            hint: hint.to_string(),
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(64 + self.hint.len());
        b.extend_from_slice(MAGIC);
        b.push(VERSION);
        b.push(self.level.id());
        b.push(if self.padded { FLAG_PADDED } else { 0 });
        b.push(KDF_ARGON2ID);
        b.extend_from_slice(&self.kdf.mem_kib.to_le_bytes());
        b.extend_from_slice(&self.kdf.iterations.to_le_bytes());
        b.extend_from_slice(&self.kdf.lanes.to_le_bytes());
        b.extend_from_slice(&self.salt);
        b.extend_from_slice(&self.nonce_prefix);
        b.extend_from_slice(&(self.hint.len() as u16).to_le_bytes());
        b.extend_from_slice(self.hint.as_bytes());
        b
    }

    /// Reads and checks a header. Returns it with its exact bytes, which
    /// are the associated data for decryption.
    pub fn read(r: &mut impl Read) -> Result<(Header, Vec<u8>)> {
        let mut raw = Vec::new();
        let mut take = |n: usize, raw: &mut Vec<u8>| -> Result<Vec<u8>> {
            let mut buf = vec![0u8; n];
            match r.read_exact(&mut buf) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Err(if raw.len() < MAGIC.len() {
                        Error::NotBytelock
                    } else {
                        Error::BadHeader("cut short")
                    })
                }
                Err(e) => return Err(e).ctx(|| "reading header".into()),
            }
            raw.extend_from_slice(&buf);
            Ok(buf)
        };

        if take(8, &mut raw)? != MAGIC {
            return Err(Error::NotBytelock);
        }
        let version = take(1, &mut raw)?[0];
        if version != VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        let level =
            Level::from_id(take(1, &mut raw)?[0]).ok_or(Error::BadHeader("unknown level"))?;
        let flags = take(1, &mut raw)?[0];
        if flags & !FLAG_PADDED != 0 {
            return Err(Error::BadHeader("unknown flags"));
        }
        if take(1, &mut raw)?[0] != KDF_ARGON2ID {
            return Err(Error::BadHeader("unknown key derivation"));
        }
        let u32_at = |b: Vec<u8>| u32::from_le_bytes(b.try_into().unwrap());
        let mem_kib = u32_at(take(4, &mut raw)?);
        let iterations = u32_at(take(4, &mut raw)?);
        let lanes = u32_at(take(4, &mut raw)?);
        if !(1..=MAX_LANES).contains(&lanes)
            || !(1..=MAX_ITERATIONS).contains(&iterations)
            || mem_kib < 8 * lanes
            || mem_kib > MAX_MEM_KIB
        {
            return Err(Error::BadHeader("key derivation settings out of range"));
        }
        let salt: [u8; SALT_LEN] = take(SALT_LEN, &mut raw)?.try_into().unwrap();
        let nonce_prefix: [u8; NONCE_PREFIX_LEN] =
            take(NONCE_PREFIX_LEN, &mut raw)?.try_into().unwrap();
        let hint_len = u16::from_le_bytes(take(2, &mut raw)?.try_into().unwrap()) as usize;
        if hint_len > MAX_HINT_BYTES {
            return Err(Error::BadHeader("hint too long"));
        }
        let hint = String::from_utf8(take(hint_len, &mut raw)?)
            .map_err(|_| Error::BadHeader("hint is not text"))?;

        let header = Header {
            level,
            padded: flags & FLAG_PADDED != 0,
            kdf: KdfParams {
                mem_kib,
                iterations,
                lanes,
            },
            salt,
            nonce_prefix,
            hint,
        };
        Ok((header, raw))
    }
}

pub(crate) fn random(buf: &mut [u8]) -> Result<()> {
    getrandom::getrandom(buf).map_err(|e| Error::Io {
        context: "getting random bytes from the OS".into(),
        source: std::io::Error::other(e.to_string()),
    })
}
