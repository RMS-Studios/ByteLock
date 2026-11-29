// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! ByteLock: encrypt files and folders with a passphrase.
//!
//! * The passphrase goes through Argon2id (cost set by the [`Level`]) to
//!   make a 256-bit key. Neither the passphrase nor the key, nor any hash
//!   of them, is stored.
//! * The contents (names, folders and data) are encrypted with
//!   XChaCha20-Poly1305 in 64 KiB authenticated chunks ([`stream`]).
//! * The header ([`header`]) holds the hint, the Argon2id settings, the
//!   encryption method and the commit of the build that made the file. It is
//!   sealed under a key built into every ByteLock, so any build can show the
//!   hint without your key, but it isn't readable as plain text. That key is
//!   not a secret: only the contents are protected by your key.
//!
//! Locking writes to a temporary file, decrypts it again to check it, and
//! only then gives it its real name. Unlocking decrypts into a temporary
//! folder and moves the results into place only after every chunk,
//! including the last, has authenticated.

pub mod archive;
pub mod build_info;
mod error;
pub mod header;
pub mod level;
mod progress;
pub mod stream;
#[cfg(feature = "update")]
pub mod update;

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use archive::{TAG_DIR, TAG_END, TAG_FILE};
use error::{from_io, IoContext};
pub use error::{Error, Result};
pub use header::{Header, MadeBy};
pub use level::{KdfParams, Level};
pub use progress::{Progress, Stage};
use stream::{OpenReader, SealWriter};

/// File extension of locked files.
pub const EXTENSION: &str = "blk";

#[derive(Clone, Debug)]
pub struct LockOptions {
    pub level: Level,
    /// Shown in plain text when unlocking. Anyone can read it.
    pub hint: String,
    /// Where to write the locked file: a file path, or an existing folder
    /// to put it in. Defaults to the folder of the first input.
    pub output: Option<PathBuf>,
    /// Replace the output file if it already exists.
    pub overwrite: bool,
    /// Delete the originals once the locked file has been verified.
    pub delete_originals: bool,
}

impl Default for LockOptions {
    fn default() -> Self {
        LockOptions {
            level: Level::Standard,
            hint: String::new(),
            output: None,
            overwrite: false,
            delete_originals: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LockReport {
    pub output: PathBuf,
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    /// Symbolic links and junctions inside folders, which are not followed.
    pub skipped: Vec<PathBuf>,
    pub originals_deleted: bool,
    /// Originals that couldn't be deleted (the locked file is fine).
    pub not_deleted: Vec<(PathBuf, String)>,
    /// Stored paths that won't unlock on Windows (names Linux or macOS allow
    /// but Windows doesn't, or names that differ only in case), each with
    /// the reason. The file still unlocks fine on Linux and macOS.
    pub not_portable: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct UnlockOptions {
    /// Folder to unlock into. Defaults to the locked file's folder.
    pub output_dir: Option<PathBuf>,
    /// Replace files or folders that already exist with the same names.
    pub overwrite: bool,
}

#[derive(Clone, Debug)]
pub struct UnlockReport {
    pub output_dir: PathBuf,
    /// The top-level files and folders that were created.
    pub created: Vec<PathBuf>,
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
}

/// What can be read from a locked file without the key.
#[derive(Clone, Debug)]
pub struct Info {
    pub header: Header,
    pub file_size: u64,
}

/// Reads a locked file's header: level, settings and hint.
pub fn info(path: &Path) -> Result<Info> {
    let mut f = File::open(path).ctx(|| format!("opening {}", path.display()))?;
    let file_size = f
        .metadata()
        .ctx(|| format!("reading {}", path.display()))?
        .len();
    let (header, _) = Header::read(&mut BufReader::new(&mut f))?;
    Ok(Info { header, file_size })
}

/// Turns a passphrase into the 256-bit key, with the cost the header asks
/// for. The passphrase is Unicode-normalized (NFC) first so the same key
/// typed on different systems gives the same bytes.
pub fn derive_key(passphrase: &str, header: &Header) -> Result<Zeroizing<[u8; 32]>> {
    // Method 1 is the only one so far. A future method gets its own arm
    // here (and in the stream), and this one stays for older files.
    match header.method {
        1 => {}
        _ => {
            return Err(Error::UnsupportedMethod {
                file: header.method,
                supported: header::max_method(),
                made_by: header.made_by.as_ref().map(|b| b.describe()),
            })
        }
    }
    let k = &header.kdf;
    let params = Params::new(k.mem_kib, k.iterations, k.lanes, Some(32))
        .map_err(|_| Error::BadHeader("key derivation settings out of range"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let normalized: Zeroizing<String> = Zeroizing::new(passphrase.nfc().collect());
    let mut key = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(normalized.as_bytes(), &header.salt, key.as_mut())
        .map_err(|e| Error::Invalid(format!("key derivation failed: {e}")))?;
    Ok(key)
}

/// A rough estimate of how guessable a key is, from zxcvbn.
#[derive(Clone, Debug)]
pub struct KeyStrength {
    /// 0 (very weak) to 4 (strong).
    pub score: u8,
    pub label: &'static str,
    /// log10 of the estimated number of guesses needed.
    pub guesses_log10: f64,
    pub warning: Option<String>,
}

pub fn key_strength(key: &str) -> KeyStrength {
    if key.is_empty() {
        return KeyStrength {
            score: 0,
            label: "empty",
            guesses_log10: 0.0,
            warning: None,
        };
    }
    let e = zxcvbn::zxcvbn(key, &[]);
    let score = u8::from(e.score());
    let label = ["very weak", "weak", "fair", "good", "strong"][score.min(4) as usize];
    let warning = e
        .feedback()
        .and_then(|f| f.warning())
        .map(|w| w.to_string());
    KeyStrength {
        score,
        label,
        guesses_log10: e.guesses_log10(),
        warning,
    }
}

/// Problems with a key and hint that should stop a lock.
pub fn check_key_and_hint(key: &str, hint: &str) -> Result<()> {
    if key.is_empty() {
        return Err(Error::Invalid("the key can't be empty".into()));
    }
    if hint.len() > header::MAX_HINT_BYTES {
        return Err(Error::Invalid(format!(
            "the hint is too long (at most {} bytes)",
            header::MAX_HINT_BYTES
        )));
    }
    if key.chars().count() >= 3 && hint.to_lowercase().contains(&key.to_lowercase()) {
        return Err(Error::Invalid(
            "the hint contains the key itself, and anyone can read the hint".into(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------- locking

struct Item {
    rel: String,
    src: PathBuf,
    size: Option<u64>, // None for folders
}

fn name_of(p: &Path) -> Result<String> {
    let name = p.file_name().ok_or_else(|| {
        Error::Invalid(format!(
            "{} has no name to store (pick a file or folder, not a drive)",
            p.display()
        ))
    })?;
    let name = name.to_str().ok_or_else(|| {
        Error::Invalid(format!(
            "{} has a name that isn't valid Unicode",
            p.display()
        ))
    })?;
    archive::check_name(name).map_err(|e| Error::Invalid(format!("{}: {e}", p.display())))?;
    Ok(name.to_string())
}

fn walk(dir: &Path, rel: &str, items: &mut Vec<Item>, skipped: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .ctx(|| format!("reading folder {}", dir.display()))?
        .collect::<io::Result<_>>()
        .ctx(|| format!("reading folder {}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let meta = fs::symlink_metadata(&path).ctx(|| format!("reading {}", path.display()))?;
        if meta.file_type().is_symlink() {
            skipped.push(path);
            continue;
        }
        let child = format!("{rel}/{}", name_of(&path)?);
        if child.len() > archive::MAX_PATH_BYTES {
            return Err(Error::Invalid(format!("{}: path too long", path.display())));
        }
        if meta.is_dir() {
            items.push(Item {
                rel: child.clone(),
                src: path.clone(),
                size: None,
            });
            walk(&path, &child, items, skipped)?;
        } else if meta.is_file() {
            items.push(Item {
                rel: child,
                src: path,
                size: Some(meta.len()),
            });
        } else {
            skipped.push(path);
        }
    }
    Ok(())
}

fn collect(inputs: &[PathBuf]) -> Result<(Vec<Item>, Vec<PathBuf>)> {
    if inputs.is_empty() {
        return Err(Error::Invalid("nothing to lock".into()));
    }
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    let mut tops = HashSet::new();
    for input in inputs {
        let meta = fs::metadata(input).ctx(|| format!("reading {}", input.display()))?;
        let name = name_of(input)?;
        let key = if archive::CASE_INSENSITIVE {
            name.to_lowercase()
        } else {
            name.clone()
        };
        if !tops.insert(key) {
            return Err(Error::Invalid(format!(
                "two of the chosen items are named {name:?}"
            )));
        }
        if meta.is_dir() {
            items.push(Item {
                rel: name.clone(),
                src: input.clone(),
                size: None,
            });
            walk(input, &name, &mut items, &mut skipped)?;
        } else if meta.is_file() {
            items.push(Item {
                rel: name,
                src: input.clone(),
                size: Some(meta.len()),
            });
        } else {
            return Err(Error::Invalid(format!(
                "{} is not a file or folder",
                input.display()
            )));
        }
    }
    Ok((items, skipped))
}

fn random_hex(bytes: usize) -> Result<String> {
    let mut b = vec![0u8; bytes];
    header::random(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn parent_or_dot(p: &Path) -> PathBuf {
    match p.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// Picks a name that doesn't exist yet: `x.blk`, `x (2).blk`, ...
fn free_name(dir: &Path, stem: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.{EXTENSION}"));
    let mut n = 2;
    while p.symlink_metadata().is_ok() {
        p = dir.join(format!("{stem} ({n}).{EXTENSION}"));
        n += 1;
    }
    p
}

fn output_path(inputs: &[PathBuf], opts: &LockOptions) -> Result<PathBuf> {
    let default_stem = || -> Result<String> {
        if opts.level.random_name() {
            random_hex(8)
        } else if inputs.len() == 1 {
            name_of(&inputs[0])
        } else {
            Ok("bundle".to_string())
        }
    };
    let out = match &opts.output {
        Some(p) if p.is_dir() => free_name(p, &default_stem()?),
        Some(p) => {
            if p.symlink_metadata().is_ok() && !opts.overwrite {
                return Err(Error::Exists(p.clone()));
            }
            p.clone()
        }
        None => free_name(&parent_or_dot(&inputs[0]), &default_stem()?),
    };
    if out.is_dir() {
        return Err(Error::Invalid(format!("{} is a folder", out.display())));
    }
    Ok(out)
}

/// Copies exactly `size` bytes of `src` into `w`, failing if the file is a
/// different size than when it was listed.
fn copy_file(src: &Path, size: u64, w: &mut impl Write, progress: Option<&Progress>) -> Result<()> {
    let mut f = File::open(src).ctx(|| format!("opening {}", src.display()))?;
    let mut buf = Zeroizing::new(vec![0u8; stream::CHUNK]);
    let mut left = size;
    while left > 0 {
        let want = (buf.len() as u64).min(left) as usize;
        let n = f
            .read(&mut buf[..want])
            .ctx(|| format!("reading {}", src.display()))?;
        if n == 0 {
            return Err(Error::Invalid(format!(
                "{} got smaller while it was being locked",
                src.display()
            )));
        }
        w.write_all(&buf[..n])
            .map_err(|e| from_io(e, || "writing the locked file".into()))?;
        left -= n as u64;
        progress::add(progress, n as u64);
    }
    if f.read(&mut buf[..1])
        .ctx(|| format!("reading {}", src.display()))?
        != 0
    {
        return Err(Error::Invalid(format!(
            "{} got bigger while it was being locked",
            src.display()
        )));
    }
    Ok(())
}

fn write_entry(w: &mut impl Write, tag: u8, path: &str, size: Option<u64>) -> io::Result<()> {
    w.write_all(&[tag])?;
    w.write_all(&(path.len() as u16).to_le_bytes())?;
    w.write_all(path.as_bytes())?;
    if let Some(s) = size {
        w.write_all(&s.to_le_bytes())?;
    }
    Ok(())
}

fn write_zeros(w: &mut impl Write, mut n: u64) -> io::Result<()> {
    let zeros = [0u8; 8192];
    while n > 0 {
        let k = n.min(zeros.len() as u64) as usize;
        w.write_all(&zeros[..k])?;
        n -= k as u64;
    }
    Ok(())
}

/// Counts bytes read into the progress meter.
struct Counting<'p, R> {
    inner: R,
    progress: Option<&'p Progress>,
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        progress::add(self.progress, n as u64);
        Ok(n)
    }
}

/// Seals `contents` as a locked file at `out`, then reopens it and checks
/// it decrypts to the same bytes.
fn seal_into(
    out: &Path,
    header: &Header,
    key: &[u8; 32],
    progress: Option<&Progress>,
    fill: impl FnOnce(&mut SealWriter<'_, BufWriter<File>>) -> Result<()>,
    expected_len: u64,
) -> Result<()> {
    let aad = header.to_bytes();
    let file = File::create_new(out).ctx(|| format!("creating {}", out.display()))?;
    let mut w = BufWriter::new(file);
    w.write_all(&aad).ctx(|| "writing the locked file".into())?;
    let mut sw = SealWriter::new(key, &header.nonce_prefix, aad.clone(), w, progress);
    fill(&mut sw)?;
    let (w, written_hash) = sw
        .finish()
        .map_err(|e| from_io(e, || "writing the locked file".into()))?;
    let file = w
        .into_inner()
        .map_err(|e| from_io(e.into_error(), || "writing the locked file".into()))?;
    file.sync_all().ctx(|| "saving the locked file".into())?;
    drop(file);

    // Read it back from disk the way unlocking would.
    let mut f = File::open(out).ctx(|| format!("reopening {}", out.display()))?;
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    progress::begin(progress, Stage::Verifying, total);
    let mut r = BufReader::new(Counting {
        inner: &mut f,
        progress,
    });
    let (_, raw) = Header::read(&mut r)?;
    let verify_failed = || {
        Error::Invalid(
            "the locked file didn't verify after writing (disk problem?); nothing was changed"
                .into(),
        )
    };
    if raw != aad {
        return Err(verify_failed());
    }
    let mut or = OpenReader::new(key, &header.nonce_prefix, raw, r, progress);
    let mut hasher = blake3::Hasher::new();
    let mut buf = Zeroizing::new(vec![0u8; stream::CHUNK]);
    let mut len = 0u64;
    loop {
        let n = match or.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                return match from_io(e, String::new) {
                    Error::Cancelled => Err(Error::Cancelled),
                    _ => Err(verify_failed()),
                }
            }
        };
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        len += n as u64;
    }
    if hasher.finalize() != written_hash || len != expected_len {
        return Err(verify_failed());
    }
    Ok(())
}

fn temp_next_to(out: &Path) -> Result<PathBuf> {
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(parent_or_dot(out).join(format!(".{name}.{}.tmp", random_hex(4)?)))
}

/// Encrypts `inputs` (files and/or folders) into one locked file.
pub fn lock(
    inputs: &[PathBuf],
    key: &str,
    opts: &LockOptions,
    progress: Option<&Progress>,
) -> Result<LockReport> {
    check_key_and_hint(key, &opts.hint)?;
    progress::begin(progress, Stage::Preparing, 0);
    let (items, skipped) = collect(inputs)?;
    let out = output_path(inputs, opts)?;

    if opts.delete_originals {
        let out_dir = parent_or_dot(&out)
            .canonicalize()
            .ctx(|| format!("finding {}", out.display()))?;
        for input in inputs {
            let input = input
                .canonicalize()
                .ctx(|| format!("finding {}", input.display()))?;
            if input.is_dir() && out_dir.starts_with(&input) {
                return Err(Error::Invalid(
                    "the locked file would be saved inside a folder that is about to be deleted; pick another place".into(),
                ));
            }
        }
    }

    let data_bytes: u64 = items.iter().filter_map(|i| i.size).sum();
    let content_len: u64 = items
        .iter()
        .map(|i| archive::entry_overhead(&i.rel, i.size.is_some()) + i.size.unwrap_or(0))
        .sum::<u64>()
        + 1;
    let target_len = match opts.level.pad_floor() {
        Some(floor) => archive::padded_len(content_len, floor),
        None => content_len,
    };

    let header = Header::new(opts.level, &opts.hint)?;
    progress::begin(progress, Stage::DerivingKey, 0);
    let k = derive_key(key, &header)?;
    progress::check(progress)?;

    let tmp = temp_next_to(&out)?;
    let res = seal_into(
        &tmp,
        &header,
        &k,
        progress,
        |w| {
            progress::begin(progress, Stage::Encrypting, data_bytes);
            let werr = |e| from_io(e, || "writing the locked file".into());
            for item in &items {
                match item.size {
                    None => write_entry(w, TAG_DIR, &item.rel, None).map_err(werr)?,
                    Some(size) => {
                        write_entry(w, TAG_FILE, &item.rel, Some(size)).map_err(werr)?;
                        copy_file(&item.src, size, w, progress)?;
                    }
                }
            }
            w.write_all(&[TAG_END]).map_err(werr)?;
            write_zeros(w, target_len - content_len).map_err(werr)?;
            Ok(())
        },
        target_len,
    );
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    progress::begin(progress, Stage::Finishing, 0);
    if !opts.overwrite && out.symlink_metadata().is_ok() {
        let _ = fs::remove_file(&tmp);
        return Err(Error::Exists(out));
    }
    if let Err(e) = fs::rename(&tmp, &out) {
        let _ = fs::remove_file(&tmp);
        return Err(e).ctx(|| format!("saving {}", out.display()));
    }

    let mut not_deleted = Vec::new();
    if opts.delete_originals {
        for item in items.iter().rev() {
            let r = if item.size.is_some() {
                fs::remove_file(&item.src)
            } else {
                fs::remove_dir(&item.src)
            };
            if let Err(e) = r {
                not_deleted.push((item.src.clone(), e.to_string()));
            }
        }
    }

    Ok(LockReport {
        output: out,
        files: items.iter().filter(|i| i.size.is_some()).count() as u64,
        folders: items.iter().filter(|i| i.size.is_none()).count() as u64,
        bytes: data_bytes,
        skipped,
        originals_deleted: opts.delete_originals,
        not_deleted,
        not_portable: not_portable(&items),
    })
}

/// Stored paths that Windows couldn't recreate, with the reason.
fn not_portable(items: &[Item]) -> Vec<(String, String)> {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for i in items {
        *seen.entry(i.rel.to_lowercase()).or_default() += 1;
    }
    items
        .iter()
        .filter_map(|i| {
            let why = i
                .rel
                .split('/')
                .find_map(|c| archive::windows_problem(c).map(|w| format!("{c:?} {w}")))
                .or_else(|| {
                    (seen[&i.rel.to_lowercase()] > 1)
                        .then(|| "another name differs only in case".to_string())
                })?;
            Some((i.rel.clone(), why))
        })
        .collect()
}

/// Seals raw contents bytes as a locked file. For tests that need
/// contents `lock` would never produce.
#[doc(hidden)]
pub fn seal_raw_contents(
    out: &Path,
    contents: &[u8],
    key: &str,
    level: Level,
    hint: &str,
) -> Result<()> {
    let header = Header::new(level, hint)?;
    let k = derive_key(key, &header)?;
    seal_into(
        out,
        &header,
        &k,
        None,
        |w| w.write_all(contents).map_err(|e| from_io(e, String::new)),
        contents.len() as u64,
    )
}

// -------------------------------------------------------------- unlocking

fn read_exact_or(r: &mut impl Read, buf: &mut [u8]) -> Result<()> {
    r.read_exact(buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::Invalid("the encrypted contents are incomplete".into())
        } else {
            from_io(e, || "decrypting".into())
        }
    })
}

#[derive(Default)]
struct Extracted {
    tops: Vec<String>,
    files: u64,
    folders: u64,
    bytes: u64,
}

fn extract(r: &mut impl Read, into: &Path) -> Result<Extracted> {
    let mut x = Extracted::default();
    let mut tops = HashSet::new();
    loop {
        let mut tag = [0u8; 1];
        read_exact_or(r, &mut tag)?;
        if tag[0] == TAG_END {
            break;
        }
        if tag[0] != TAG_DIR && tag[0] != TAG_FILE {
            return Err(Error::Invalid(
                "the encrypted contents are malformed".into(),
            ));
        }
        let mut len = [0u8; 2];
        read_exact_or(r, &mut len)?;
        let mut path = vec![0u8; u16::from_le_bytes(len) as usize];
        read_exact_or(r, &mut path)?;
        let path = String::from_utf8(path)
            .map_err(|_| Error::Invalid("a stored name isn't valid text".into()))?;
        let parts = archive::check_path(&path).map_err(|e| {
            Error::Invalid(format!(
                "can't decrypt on this system: the locked file contains an {e}"
            ))
        })?;
        if tops.insert(parts[0].to_lowercase()) {
            x.tops.push(parts[0].to_string());
        }
        let dest = parts.iter().fold(into.to_path_buf(), |p, c| p.join(c));
        if tag[0] == TAG_DIR {
            fs::create_dir_all(&dest).ctx(|| format!("creating {}", dest.display()))?;
            x.folders += 1;
            continue;
        }
        let mut size = [0u8; 8];
        read_exact_or(r, &mut size)?;
        let size = u64::from_le_bytes(size);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).ctx(|| format!("creating {}", parent.display()))?;
        }
        let mut f =
            BufWriter::new(File::create_new(&dest).ctx(|| format!("creating {}", dest.display()))?);
        let copied = io::copy(&mut r.take(size), &mut f)
            .map_err(|e| from_io(e, || format!("writing {}", dest.display())))?;
        if copied != size {
            return Err(Error::Invalid(
                "the encrypted contents are incomplete".into(),
            ));
        }
        f.into_inner()
            .map_err(|e| from_io(e.into_error(), || format!("writing {}", dest.display())))?
            .sync_all()
            .ctx(|| format!("writing {}", dest.display()))?;
        x.files += 1;
        x.bytes += size;
    }
    // Read through the padding to the end: the stream only reports EOF
    // once the final chunk has authenticated.
    let mut buf = Zeroizing::new(vec![0u8; stream::CHUNK]);
    loop {
        let n = r
            .read(&mut buf)
            .map_err(|e| from_io(e, || "decrypting".into()))?;
        if n == 0 {
            break;
        }
        if buf[..n].iter().any(|&b| b != 0) {
            return Err(Error::Invalid(
                "the encrypted contents are malformed".into(),
            ));
        }
    }
    Ok(x)
}

/// Moves the unlocked items from `tmp` into `out_dir`, all or nothing.
fn place(tmp: &Path, out_dir: &Path, tops: &[String], overwrite: bool) -> Result<Vec<PathBuf>> {
    let exists = |p: &Path| p.symlink_metadata().is_ok();
    if !overwrite {
        if let Some(t) = tops.iter().find(|t| exists(&out_dir.join(t))) {
            return Err(Error::Exists(out_dir.join(t)));
        }
    }
    let backup = out_dir.join(format!(".bytelock-old-{}", random_hex(4)?));
    let mut backed = Vec::new();
    let mut moved = Vec::new();
    let mut result = Ok(());
    for t in tops {
        let dest = out_dir.join(t);
        if exists(&dest) {
            if backed.is_empty() {
                if let Err(e) = fs::create_dir(&backup) {
                    result = Err(e).ctx(|| format!("creating {}", backup.display()));
                    break;
                }
            }
            if let Err(e) = fs::rename(&dest, backup.join(t)) {
                result = Err(e).ctx(|| format!("moving aside {}", dest.display()));
                break;
            }
            backed.push(t);
        }
        if let Err(e) = fs::rename(tmp.join(t), &dest) {
            result = Err(e).ctx(|| format!("creating {}", dest.display()));
            break;
        }
        moved.push(t);
    }
    if let Err(e) = result {
        // Put everything back the way it was.
        for t in moved {
            let _ = fs::rename(out_dir.join(t), tmp.join(t));
        }
        for t in &backed {
            let _ = fs::rename(backup.join(t), out_dir.join(t));
        }
        let _ = fs::remove_dir(&backup);
        return Err(e);
    }
    if !backed.is_empty() {
        let _ = fs::remove_dir_all(&backup);
    }
    Ok(tops.iter().map(|t| out_dir.join(t)).collect())
}

/// Decrypts a locked file. With the wrong key this fails with
/// [`Error::WrongKeyOrCorrupt`] and leaves no files behind.
pub fn unlock(
    locked: &Path,
    key: &str,
    opts: &UnlockOptions,
    progress: Option<&Progress>,
) -> Result<UnlockReport> {
    progress::begin(progress, Stage::Preparing, 0);
    let mut f = File::open(locked).ctx(|| format!("opening {}", locked.display()))?;
    let total = f
        .metadata()
        .ctx(|| format!("reading {}", locked.display()))?
        .len();
    let mut r = BufReader::new(Counting {
        inner: &mut f,
        progress: None,
    });
    let (header, aad) = Header::read(&mut r)?;

    let out_dir = match &opts.output_dir {
        Some(d) => {
            fs::create_dir_all(d).ctx(|| format!("creating {}", d.display()))?;
            d.clone()
        }
        None => parent_or_dot(locked),
    };

    progress::begin(progress, Stage::DerivingKey, 0);
    let k = derive_key(key, &header)?;
    progress::check(progress)?;

    progress::begin(
        progress,
        Stage::Decrypting,
        total.saturating_sub(aad.len() as u64),
    );
    r.get_mut().progress = progress;
    let mut or = OpenReader::new(&k, &header.nonce_prefix, aad, r, progress);

    // Check the key on the first chunk before creating anything on disk.
    let mut first = [0u8; 1];
    or.read_exact(&mut first)
        .map_err(|e| from_io(e, || "decrypting".into()))?;

    let tmp = out_dir.join(format!(".bytelock-{}", random_hex(4)?));
    fs::create_dir(&tmp).ctx(|| format!("creating {}", tmp.display()))?;
    let res = extract(&mut io::Cursor::new(first).chain(&mut or), &tmp).and_then(|x| {
        progress::begin(progress, Stage::Finishing, 0);
        let created = place(&tmp, &out_dir, &x.tops, opts.overwrite)?;
        Ok((x, created))
    });
    let _ = fs::remove_dir_all(&tmp);
    let (x, created) = res?;
    Ok(UnlockReport {
        output_dir: out_dir,
        created,
        files: x.files,
        folders: x.folders,
        bytes: x.bytes,
    })
}
