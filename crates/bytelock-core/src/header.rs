// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! The header at the start of every `.blk` file: everything needed to open
//! it except the key.
//!
//! # Format 2 (how new files store their header)
//!
//! ```text
//! magic       8   "BYTELOCK"
//! format      1   2
//! meta nonce 24   random
//! meta len    4   little-endian, at most 64 KiB
//! meta        n   the metadata fields below, sealed with XChaCha20-Poly1305
//!                 under ByteLock's built-in metadata key (associated data:
//!                 magic + format)
//! ```
//!
//! The metadata is a list of `tag:u8 len:u16 value` fields, zero-padded to at
//! least 256 bytes and then a multiple of 128, so a hint's length doesn't
//! show in the file size (hints up to about 130 bytes all look the same):
//!
//! | tag  | field                                                       |
//! |------|-------------------------------------------------------------|
//! | 0x81 | encryption method version (u16, 1 = v1), see [`METHODS`]    |
//! | 0x82 | key derivation: alg u8 (1 = Argon2id v1.3), mem KiB u32, passes u32, lanes u32 |
//! | 0x83 | salt (16 bytes)                                             |
//! | 0x84 | STREAM nonce prefix (19 bytes)                              |
//! | 0x05 | level (u8)                                                  |
//! | 0x06 | flags (u8, bit 0 = contents padded)                         |
//! | 0x07 | hint (UTF-8)                                                |
//! | 0x08 | made by: commit time i64, then the commit hash (ASCII)      |
//! | 0x00 | padding: zeros from here to the end                         |
//!
//! Tags with the high bit set are *critical*: a build that doesn't know one
//! refuses the file and says a newer ByteLock is needed. Others are
//! informational and skipped when unknown, so later builds can add fields
//! that older builds still read past.
//!
//! **The metadata key is not a secret.** It is the same in every build, so
//! every build (old and new) can show a file's hint without the key. That
//! keeps the hint and the other fields from being readable in a text editor
//! or a hex dump, and detects damage to them, but anyone with ByteLock or
//! its source can still read them. Only the contents are protected by your
//! key.
//!
//! # Format 1 (the first release; still opened, never written)
//!
//! ```text
//! magic 8 | format 1 | level 1 | flags 1 | kdf 1 | mem_kib 4 | passes 4 | lanes 4
//! | salt 16 | nonce prefix 19 | hint_len 2 | hint (plain text)
//! ```
//!
//! In both formats the whole header, byte for byte, is the associated data
//! of every encrypted chunk, so changing any of it makes unlocking fail.
//! Neither format stores the key or anything derived from it.

use std::io::Read;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

use crate::build_info;
use crate::error::{Error, IoContext, Result};
use crate::level::{KdfParams, Level};

pub const MAGIC: &[u8; 8] = b"BYTELOCK";
/// The header format new files are written in.
pub const FORMAT: u8 = 2;
pub const SALT_LEN: usize = 16;
pub const NONCE_PREFIX_LEN: usize = 19;
pub const META_NONCE_LEN: usize = 24;
pub const MAX_HINT_BYTES: usize = 1024;
const MAX_META_LEN: usize = 64 * 1024;
const META_PAD: usize = 128;
const META_MIN: usize = 256;
const KDF_ARGON2ID: u8 = 1;
const FLAG_PADDED: u8 = 1;

/// Refuse to spend more than this on a file's key derivation, so a crafted
/// header can't make ByteLock allocate unbounded memory.
const MAX_MEM_KIB: u32 = 4 * 1024 * 1024;
const MAX_ITERATIONS: u32 = 64;
const MAX_LANES: u32 = 16;

const T_PAD: u8 = 0x00;
const T_LEVEL: u8 = 0x05;
const T_FLAGS: u8 = 0x06;
const T_HINT: u8 = 0x07;
const T_MADE_BY: u8 = 0x08;
const T_METHOD: u8 = 0x81;
const T_KDF: u8 = 0x82;
const T_SALT: u8 = 0x83;
const T_NONCE: u8 = 0x84;
const CRITICAL: u8 = 0x80;

/// An encryption method version (v1, v2, ...): how the key is derived from
/// the passphrase and how the contents are sealed. Each file records the
/// version it was made with, so when a later ByteLock moves to a new version
/// it still opens older files with the version they used.
///
/// To add one: append it here, bump [`CURRENT_METHOD`], and add its arm
/// wherever the code matches on `header.method` (key derivation in lib.rs,
/// and the stream if the cipher changes). Never remove an old one.
#[derive(Clone, Copy, Debug)]
pub struct Method {
    pub id: u16,
    pub name: &'static str,
}

impl Method {
    /// `v1`
    pub fn label(&self) -> String {
        format!("v{}", self.id)
    }
}

/// Every method version this build can open, oldest first.
pub const METHODS: &[Method] = &[Method {
    id: 1,
    name: "Argon2id key, XChaCha20-Poly1305 in 64 KiB chunks",
}];

/// The method version new files are made with.
pub const CURRENT_METHOD: u16 = 1;

pub fn method(id: u16) -> Option<&'static Method> {
    METHODS.iter().find(|s| s.id == id)
}

/// The newest method version this build can open.
pub fn max_method() -> u16 {
    METHODS.iter().map(|m| m.id).max().unwrap_or(0)
}

/// The build that made a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeBy {
    /// Full commit hash, or "unknown" for builds made outside git.
    pub commit: String,
    /// Unix time of that commit (0 if unknown).
    pub commit_time: i64,
}

impl MadeBy {
    pub fn this_build() -> MadeBy {
        MadeBy {
            commit: build_info::COMMIT.to_string(),
            commit_time: build_info::commit_time(),
        }
    }

    pub fn short(&self) -> &str {
        build_info::short_of(&self.commit)
    }

    /// `146e19b (2026-11-28)`
    pub fn describe(&self) -> String {
        let date = build_info::date_of(self.commit_time);
        if date.is_empty() {
            self.short().to_string()
        } else {
            format!("{} ({date})", self.short())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Header format: 1 (plain-text header) or 2 (hidden metadata).
    pub format: u8,
    /// Encryption method, see [`METHODS`].
    pub method: u16,
    pub level: Level,
    pub padded: bool,
    pub kdf: KdfParams,
    pub salt: [u8; SALT_LEN],
    pub nonce_prefix: [u8; NONCE_PREFIX_LEN],
    pub hint: String,
    /// The build that made the file (format 1 files don't say).
    pub made_by: Option<MadeBy>,
    /// Informational fields this build doesn't know, kept as read.
    pub unknown_fields: Vec<(u8, Vec<u8>)>,
    meta_nonce: [u8; META_NONCE_LEN],
}

/// The metadata key every build shares. Public by design: see the module docs.
fn meta_key() -> [u8; 32] {
    blake3::derive_key(
        "ByteLock 2026-11-28 header metadata, format 2 (public, not a secret)",
        b"",
    )
}

fn meta_cipher() -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(&meta_key().into())
}

fn field(out: &mut Vec<u8>, tag: u8, value: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&(value.len() as u16).to_le_bytes());
    out.extend_from_slice(value);
}

fn check_kdf(k: &KdfParams) -> Result<()> {
    if !(1..=MAX_LANES).contains(&k.lanes)
        || !(1..=MAX_ITERATIONS).contains(&k.iterations)
        || k.mem_kib < 8 * k.lanes
        || k.mem_kib > MAX_MEM_KIB
    {
        return Err(Error::BadHeader("key derivation settings out of range"));
    }
    Ok(())
}

impl Header {
    /// A header for a new file: current format and method, stamped with
    /// this build's commit.
    pub fn new(level: Level, hint: &str) -> Result<Header> {
        let mut salt = [0u8; SALT_LEN];
        let mut nonce_prefix = [0u8; NONCE_PREFIX_LEN];
        let mut meta_nonce = [0u8; META_NONCE_LEN];
        random(&mut salt)?;
        random(&mut nonce_prefix)?;
        random(&mut meta_nonce)?;
        Ok(Header {
            format: FORMAT,
            method: CURRENT_METHOD,
            level,
            padded: level.pad_floor().is_some(),
            kdf: level.kdf(),
            salt,
            nonce_prefix,
            hint: hint.to_string(),
            made_by: Some(MadeBy::this_build()),
            unknown_fields: Vec::new(),
            meta_nonce,
        })
    }

    /// Whether this file uses an older encryption method than new files do
    /// (it still opens; this build keeps every method it ever wrote).
    pub fn older_method(&self) -> bool {
        self.method < CURRENT_METHOD
    }

    /// The exact header bytes. Deterministic for a given header.
    pub fn to_bytes(&self) -> Vec<u8> {
        match self.format {
            1 => self.to_bytes_v1(),
            _ => self.to_bytes_v2(),
        }
    }

    fn metadata(&self) -> Vec<u8> {
        let mut m = Vec::with_capacity(128 + self.hint.len());
        field(&mut m, T_METHOD, &self.method.to_le_bytes());
        let mut kdf = vec![KDF_ARGON2ID];
        kdf.extend_from_slice(&self.kdf.mem_kib.to_le_bytes());
        kdf.extend_from_slice(&self.kdf.iterations.to_le_bytes());
        kdf.extend_from_slice(&self.kdf.lanes.to_le_bytes());
        field(&mut m, T_KDF, &kdf);
        field(&mut m, T_SALT, &self.salt);
        field(&mut m, T_NONCE, &self.nonce_prefix);
        field(&mut m, T_LEVEL, &[self.level.id()]);
        field(
            &mut m,
            T_FLAGS,
            &[if self.padded { FLAG_PADDED } else { 0 }],
        );
        if !self.hint.is_empty() {
            field(&mut m, T_HINT, self.hint.as_bytes());
        }
        if let Some(b) = &self.made_by {
            let mut v = b.commit_time.to_le_bytes().to_vec();
            v.extend_from_slice(b.commit.as_bytes());
            field(&mut m, T_MADE_BY, &v);
        }
        for (tag, value) in &self.unknown_fields {
            field(&mut m, *tag, value);
        }
        // Zero padding reads as T_PAD fields of length 0 (tag 0, len 0).
        m.resize((m.len().div_ceil(META_PAD) * META_PAD).max(META_MIN), 0);
        m
    }

    fn to_bytes_v2(&self) -> Vec<u8> {
        let mut aad = MAGIC.to_vec();
        aad.push(2);
        let sealed = meta_cipher()
            .encrypt(
                XNonce::from_slice(&self.meta_nonce),
                Payload {
                    msg: &self.metadata(),
                    aad: &aad,
                },
            )
            .expect("sealing metadata");
        let mut b = aad;
        b.extend_from_slice(&self.meta_nonce);
        b.extend_from_slice(&(sealed.len() as u32).to_le_bytes());
        b.extend_from_slice(&sealed);
        b
    }

    fn to_bytes_v1(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(64 + self.hint.len());
        b.extend_from_slice(MAGIC);
        b.push(1);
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

    /// Reads and checks a header, in any format this build knows. Returns
    /// it with its exact bytes, which are the associated data for
    /// decrypting the contents.
    pub fn read(r: &mut impl Read) -> Result<(Header, Vec<u8>)> {
        let mut rd = Reader { r, raw: Vec::new() };
        if rd.take(8)? != MAGIC {
            return Err(Error::NotBytelock);
        }
        match rd.take(1)?[0] {
            1 => read_v1(&mut rd),
            2 => read_v2(&mut rd),
            v => Err(Error::UnsupportedVersion(v)),
        }
    }
}

struct Reader<'a, R: Read> {
    r: &'a mut R,
    raw: Vec<u8>,
}

impl<R: Read> Reader<'_, R> {
    fn take(&mut self, n: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; n];
        match self.r.read_exact(&mut buf) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Err(if self.raw.len() < MAGIC.len() {
                    Error::NotBytelock
                } else {
                    Error::BadHeader("cut short")
                })
            }
            Err(e) => return Err(e).ctx(|| "reading header".into()),
        }
        self.raw.extend_from_slice(&buf);
        Ok(buf)
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
}

fn read_v1<R: Read>(rd: &mut Reader<'_, R>) -> Result<(Header, Vec<u8>)> {
    let level = Level::from_id(rd.take(1)?[0]).ok_or(Error::BadHeader("unknown level"))?;
    let flags = rd.take(1)?[0];
    if flags & !FLAG_PADDED != 0 {
        return Err(Error::BadHeader("unknown flags"));
    }
    if rd.take(1)?[0] != KDF_ARGON2ID {
        return Err(Error::BadHeader("unknown key derivation"));
    }
    let kdf = KdfParams {
        mem_kib: rd.u32()?,
        iterations: rd.u32()?,
        lanes: rd.u32()?,
    };
    check_kdf(&kdf)?;
    let salt: [u8; SALT_LEN] = rd.take(SALT_LEN)?.try_into().unwrap();
    let nonce_prefix: [u8; NONCE_PREFIX_LEN] = rd.take(NONCE_PREFIX_LEN)?.try_into().unwrap();
    let hint_len = u16::from_le_bytes(rd.take(2)?.try_into().unwrap()) as usize;
    if hint_len > MAX_HINT_BYTES {
        return Err(Error::BadHeader("hint too long"));
    }
    let hint =
        String::from_utf8(rd.take(hint_len)?).map_err(|_| Error::BadHeader("hint is not text"))?;
    let header = Header {
        format: 1,
        method: 1,
        level,
        padded: flags & FLAG_PADDED != 0,
        kdf,
        salt,
        nonce_prefix,
        hint,
        made_by: None,
        unknown_fields: Vec::new(),
        meta_nonce: [0; META_NONCE_LEN],
    };
    Ok((header, std::mem::take(&mut rd.raw)))
}

fn read_v2<R: Read>(rd: &mut Reader<'_, R>) -> Result<(Header, Vec<u8>)> {
    let meta_nonce: [u8; META_NONCE_LEN] = rd.take(META_NONCE_LEN)?.try_into().unwrap();
    let len = rd.u32()? as usize;
    if !(16..=MAX_META_LEN).contains(&len) {
        return Err(Error::BadHeader("metadata size out of range"));
    }
    let sealed = rd.take(len)?;
    let mut aad = MAGIC.to_vec();
    aad.push(2);
    let meta = meta_cipher()
        .decrypt(
            XNonce::from_slice(&meta_nonce),
            Payload {
                msg: &sealed,
                aad: &aad,
            },
        )
        .map_err(|_| Error::BadHeader("metadata damaged"))?;

    let mut method = None;
    let mut kdf = None;
    let mut salt = None;
    let mut nonce = None;
    let mut level = Level::Standard;
    let mut padded = false;
    let mut hint = String::new();
    let mut made_by = None;
    let mut unknown_fields = Vec::new();
    let mut unknown_critical = false;

    let mut m = &meta[..];
    while !m.is_empty() {
        if m[0] == T_PAD {
            // Padding runs to the end and is all zeros.
            if m.iter().any(|&b| b != 0) {
                return Err(Error::BadHeader("metadata malformed"));
            }
            break;
        }
        if m.len() < 3 {
            return Err(Error::BadHeader("metadata malformed"));
        }
        let tag = m[0];
        let n = u16::from_le_bytes([m[1], m[2]]) as usize;
        if m.len() < 3 + n {
            return Err(Error::BadHeader("metadata malformed"));
        }
        let v = &m[3..3 + n];
        m = &m[3 + n..];
        let bad = || Error::BadHeader("metadata malformed");
        match tag {
            T_METHOD => method = Some(u16::from_le_bytes(v.try_into().map_err(|_| bad())?)),
            T_KDF => {
                if v.len() != 13 || v[0] != KDF_ARGON2ID {
                    // A new key derivation would come with a new method id.
                    return Err(Error::BadHeader("unknown key derivation"));
                }
                let u = |i: usize| u32::from_le_bytes(v[i..i + 4].try_into().unwrap());
                kdf = Some(KdfParams {
                    mem_kib: u(1),
                    iterations: u(5),
                    lanes: u(9),
                });
            }
            T_SALT => salt = Some(<[u8; SALT_LEN]>::try_from(v).map_err(|_| bad())?),
            T_NONCE => nonce = Some(<[u8; NONCE_PREFIX_LEN]>::try_from(v).map_err(|_| bad())?),
            T_LEVEL => {
                level = v
                    .first()
                    .and_then(|&id| Level::from_id(id))
                    .unwrap_or(Level::Standard)
            }
            T_FLAGS => padded = v.first().is_some_and(|f| f & FLAG_PADDED != 0),
            T_HINT => {
                if v.len() > MAX_HINT_BYTES {
                    return Err(Error::BadHeader("hint too long"));
                }
                hint = String::from_utf8(v.to_vec())
                    .map_err(|_| Error::BadHeader("hint is not text"))?;
            }
            T_MADE_BY => {
                if v.len() >= 8 {
                    let commit_time = i64::from_le_bytes(v[..8].try_into().unwrap());
                    let commit = String::from_utf8_lossy(&v[8..]).into_owned();
                    made_by = Some(MadeBy {
                        commit,
                        commit_time,
                    });
                }
            }
            t if t & CRITICAL != 0 => unknown_critical = true,
            t => unknown_fields.push((t, v.to_vec())),
        }
    }

    // A method or a required field this build doesn't know means a newer
    // ByteLock made the file; say which build so the user knows to update.
    let method = method.ok_or(Error::BadHeader("no encryption method"))?;
    let made_by_text = made_by.as_ref().map(MadeBy::describe);
    if self::method(method).is_none() {
        return Err(Error::UnsupportedMethod {
            file: method,
            supported: max_method(),
            made_by: made_by_text,
        });
    }
    if unknown_critical {
        return Err(Error::NeedsNewer {
            made_by: made_by_text,
        });
    }
    let kdf = kdf.ok_or(Error::BadHeader("no key derivation settings"))?;
    check_kdf(&kdf)?;
    let header = Header {
        format: 2,
        method,
        level,
        padded,
        kdf,
        salt: salt.ok_or(Error::BadHeader("no salt"))?,
        nonce_prefix: nonce.ok_or(Error::BadHeader("no nonce"))?,
        hint,
        made_by,
        unknown_fields,
        meta_nonce,
    };
    Ok((header, std::mem::take(&mut rd.raw)))
}

pub(crate) fn random(buf: &mut [u8]) -> Result<()> {
    getrandom::getrandom(buf).map_err(|e| Error::Io {
        context: "getting random bytes from the OS".into(),
        source: std::io::Error::other(e.to_string()),
    })
}
