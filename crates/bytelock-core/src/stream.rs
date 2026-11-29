// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! Chunked authenticated encryption (the STREAM construction from
//! Hoang, Reyhanitabar, Rogaway and Vizár, as implemented by the `aead`
//! crate) over XChaCha20-Poly1305.
//!
//! Plaintext is cut into 64 KiB chunks. Each is sealed with its own tag,
//! a 32-bit counter in the nonce, and a "last chunk" flag, so chunks can't
//! be reordered, dropped, duplicated or cut off without detection. The file
//! header is the associated data of every chunk.

use std::io::{self, Read, Write};

use chacha20poly1305::aead::stream::{DecryptorBE32, EncryptorBE32};
use chacha20poly1305::aead::{KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;
use zeroize::Zeroizing;

use crate::error::{auth_failed, cancelled_io};
use crate::header::NONCE_PREFIX_LEN;
use crate::progress::Progress;

pub const CHUNK: usize = 64 * 1024;
pub const TAG: usize = 16;

/// Encrypted size of `plain_len` bytes of contents.
pub fn sealed_len(plain_len: u64) -> u64 {
    let chunks = if plain_len == 0 {
        1
    } else {
        plain_len.div_ceil(CHUNK as u64)
    };
    plain_len + chunks * TAG as u64
}

fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.into())
}

pub struct SealWriter<'p, W: Write> {
    enc: Option<EncryptorBE32<XChaCha20Poly1305>>,
    out: W,
    buf: Zeroizing<Vec<u8>>,
    aad: Vec<u8>,
    hasher: blake3::Hasher,
    progress: Option<&'p Progress>,
}

impl<'p, W: Write> SealWriter<'p, W> {
    pub fn new(
        key: &[u8; 32],
        nonce_prefix: &[u8; NONCE_PREFIX_LEN],
        aad: Vec<u8>,
        out: W,
        progress: Option<&'p Progress>,
    ) -> Self {
        SealWriter {
            enc: Some(EncryptorBE32::from_aead(cipher(key), nonce_prefix.into())),
            out,
            buf: Zeroizing::new(Vec::with_capacity(CHUNK)),
            aad,
            hasher: blake3::Hasher::new(),
            progress,
        }
    }

    fn seal_full_chunk(&mut self) -> io::Result<()> {
        if self.progress.is_some_and(|p| p.is_cancelled()) {
            return Err(cancelled_io());
        }
        let enc = self.enc.as_mut().expect("writer used after finish");
        let ct = enc
            .encrypt_next(Payload {
                msg: &self.buf,
                aad: &self.aad,
            })
            .map_err(|_| io::Error::other("encryption failed"))?;
        self.out.write_all(&ct)?;
        self.buf.clear();
        Ok(())
    }

    /// Seals the final chunk. Returns the writer and a hash of everything
    /// that was encrypted, for checking the result afterwards.
    pub fn finish(mut self) -> io::Result<(W, blake3::Hash)> {
        let enc = self.enc.take().expect("writer finished twice");
        let ct = enc
            .encrypt_last(Payload {
                msg: &self.buf,
                aad: &self.aad,
            })
            .map_err(|_| io::Error::other("encryption failed"))?;
        self.out.write_all(&ct)?;
        self.out.flush()?;
        Ok((self.out, self.hasher.finalize()))
    }
}

impl<W: Write> Write for SealWriter<'_, W> {
    fn write(&mut self, mut data: &[u8]) -> io::Result<usize> {
        let n = data.len();
        self.hasher.update(data);
        while !data.is_empty() {
            // Only seal a full chunk once more data arrives, so the last
            // chunk (which finish() seals) is never empty unless all is.
            if self.buf.len() == CHUNK {
                self.seal_full_chunk()?;
            }
            let take = (CHUNK - self.buf.len()).min(data.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Decrypts a sealed stream. Every byte it hands out has already been
/// authenticated, and it reports the end of the data only after the final
/// chunk's tag has checked out, so a reader that reaches EOF has the whole,
/// untouched plaintext.
pub struct OpenReader<'p, R: Read> {
    dec: Option<DecryptorBE32<XChaCha20Poly1305>>,
    inner: R,
    aad: Vec<u8>,
    pending: Vec<u8>,
    plain: Zeroizing<Vec<u8>>,
    pos: usize,
    started: bool,
    progress: Option<&'p Progress>,
}

impl<'p, R: Read> OpenReader<'p, R> {
    pub fn new(
        key: &[u8; 32],
        nonce_prefix: &[u8; NONCE_PREFIX_LEN],
        aad: Vec<u8>,
        inner: R,
        progress: Option<&'p Progress>,
    ) -> Self {
        OpenReader {
            dec: Some(DecryptorBE32::from_aead(cipher(key), nonce_prefix.into())),
            inner,
            aad,
            pending: Vec::new(),
            plain: Zeroizing::new(Vec::new()),
            pos: 0,
            started: false,
            progress,
        }
    }

    fn read_sealed_chunk(&mut self) -> io::Result<Vec<u8>> {
        let mut buf = vec![0u8; CHUNK + TAG];
        let mut got = 0;
        while got < buf.len() {
            match self.inner.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        buf.truncate(got);
        Ok(buf)
    }

    /// Decrypts the next chunk into `plain`. Returns false at the end.
    fn refill(&mut self) -> io::Result<bool> {
        if self.dec.is_none() {
            return Ok(false);
        }
        if self.progress.is_some_and(|p| p.is_cancelled()) {
            return Err(cancelled_io());
        }
        if !self.started {
            self.started = true;
            self.pending = self.read_sealed_chunk()?;
        }
        let cur = std::mem::take(&mut self.pending);
        if cur.len() < TAG {
            return Err(auth_failed());
        }
        let next = if cur.len() == CHUNK + TAG {
            self.read_sealed_chunk()?
        } else {
            Vec::new()
        };
        let plain = if next.is_empty() {
            let dec = self.dec.take().unwrap();
            dec.decrypt_last(Payload {
                msg: &cur,
                aad: &self.aad,
            })
        } else {
            self.dec.as_mut().unwrap().decrypt_next(Payload {
                msg: &cur,
                aad: &self.aad,
            })
        }
        .map_err(|_| auth_failed())?;
        self.pending = next;
        self.plain = Zeroizing::new(plain);
        self.pos = 0;
        Ok(true)
    }
}

impl<R: Read> Read for OpenReader<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        while self.pos == self.plain.len() {
            if !self.refill()? {
                return Ok(0);
            }
        }
        let n = (self.plain.len() - self.pos).min(out.len());
        out[..n].copy_from_slice(&self.plain[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}
