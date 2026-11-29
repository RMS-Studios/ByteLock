// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

#![allow(clippy::cloned_ref_to_slice_refs)]

use std::fs;
use std::path::{Path, PathBuf};

use bytelock_core::{self as bl, archive, stream, Error, Level, LockOptions, UnlockOptions};

const KEY: &str = "correct horse battery staple";

fn opts(level: Level) -> LockOptions {
    LockOptions {
        level,
        ..Default::default()
    }
}

fn to(dir: &Path) -> UnlockOptions {
    UnlockOptions {
        output_dir: Some(dir.to_path_buf()),
        overwrite: false,
    }
}

/// Pseudo-random but repeatable bytes.
fn data(len: usize, seed: u8) -> Vec<u8> {
    let mut x = seed as u32 | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

/// Every file under `dir` as (relative path, bytes), plus folders as None.
fn snapshot(dir: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    fn go(base: &Path, dir: &Path, out: &mut Vec<(String, Option<Vec<u8>>)>) {
        let mut es: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        es.sort();
        for p in es {
            let rel = p
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if p.is_dir() {
                out.push((rel, None));
                go(base, &p, out);
            } else {
                out.push((rel, Some(fs::read(&p).unwrap())));
            }
        }
    }
    let mut v = Vec::new();
    go(dir, dir, &mut v);
    v
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    v.sort();
    v
}

#[test]
fn single_file_round_trip() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("notes.txt");
    let body = data(1000, 1);
    fs::write(&src, &body).unwrap();

    let r = bl::lock(&[src.clone()], KEY, &opts(Level::Min), None).unwrap();
    assert_eq!(r.output, t.path().join("notes.txt.blk"));
    assert_eq!(fs::read(&src).unwrap(), body, "original untouched");
    let locked = fs::read(&r.output).unwrap();
    assert!(
        !locked.windows(16).any(|w| w == &body[..16]),
        "plaintext visible in locked file"
    );
    assert!(
        !locked.windows(9).any(|w| w == b"notes.txt"),
        "name visible in locked file"
    );

    let out = t.path().join("out");
    let u = bl::unlock(&r.output, KEY, &to(&out), None).unwrap();
    assert_eq!(u.files, 1);
    assert_eq!(fs::read(out.join("notes.txt")).unwrap(), body);
    assert_eq!(
        entries(&out),
        vec![out.join("notes.txt")],
        "no temp files left"
    );
}

#[test]
fn several_files_and_sizes_round_trip() {
    let t = tempfile::tempdir().unwrap();
    let c = stream::CHUNK;
    let sizes = [0, 1, c - 1, c, c + 1, 3 * c, 3 * c + 17];
    let srcs: Vec<PathBuf> = sizes
        .iter()
        .enumerate()
        .map(|(i, &n)| {
            let p = t.path().join(format!("f{i}.bin"));
            fs::write(&p, data(n, i as u8)).unwrap();
            p
        })
        .collect();
    let r = bl::lock(&srcs, KEY, &opts(Level::Min), None).unwrap();
    assert_eq!(r.output, t.path().join("bundle.blk"));
    assert_eq!(r.files, sizes.len() as u64);

    let out = t.path().join("out");
    bl::unlock(&r.output, KEY, &to(&out), None).unwrap();
    for (i, &n) in sizes.iter().enumerate() {
        assert_eq!(
            fs::read(out.join(format!("f{i}.bin"))).unwrap(),
            data(n, i as u8),
            "file {i}"
        );
    }
}

fn make_tree(root: &Path) {
    fs::create_dir_all(root.join("Photos/2024/empty")).unwrap();
    fs::create_dir_all(root.join("Photos/raw")).unwrap();
    fs::write(root.join("Photos/a.jpg"), data(200_000, 3)).unwrap();
    fs::write(root.join("Photos/2024/b é.png"), data(5, 4)).unwrap();
    fs::write(root.join("Photos/raw/zero.bin"), b"").unwrap();
}

#[test]
fn folder_round_trip_keeps_structure_and_empty_folders() {
    let t = tempfile::tempdir().unwrap();
    let src_parent = t.path().join("src");
    make_tree(&src_parent);
    let before = snapshot(&src_parent);

    for level in [Level::Min, Level::High] {
        let r = bl::lock(
            &[src_parent.join("Photos")],
            KEY,
            &LockOptions {
                output: Some(t.path().to_path_buf()),
                ..opts(level)
            },
            None,
        )
        .unwrap();
        assert_eq!(r.folders, 4);
        assert_eq!(r.files, 3);
        let out = t.path().join(format!("out-{level}"));
        bl::unlock(&r.output, KEY, &to(&out), None).unwrap();
        assert_eq!(snapshot(&out), before, "level {level}");
        fs::remove_file(&r.output).unwrap();
    }
}

#[test]
fn wrong_key_fails_and_writes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("secret.txt");
    fs::write(&src, b"top secret").unwrap();
    let r = bl::lock(
        &[src],
        KEY,
        &LockOptions {
            hint: "the comic".into(),
            ..opts(Level::Min)
        },
        None,
    )
    .unwrap();
    assert_eq!(bl::info(&r.output).unwrap().header.hint, "the comic");

    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    for wrong in [
        "correct horse battery stapl",
        "Correct horse battery staple",
        "x",
    ] {
        let e = bl::unlock(&r.output, wrong, &to(&out), None).unwrap_err();
        assert!(matches!(e, Error::WrongKeyOrCorrupt), "{wrong}: {e}");
    }
    assert!(
        entries(&out).is_empty(),
        "wrong key left files: {:?}",
        entries(&out)
    );
}

#[test]
fn key_is_not_stored() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("a");
    fs::write(&src, b"hello").unwrap();
    let r = bl::lock(&[src], KEY, &opts(Level::Min), None).unwrap();
    let bytes = fs::read(&r.output).unwrap();
    assert!(!bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes()));
}

/// Flipping any single byte anywhere (header, hint, ciphertext, tags) must
/// make unlocking fail without creating files.
#[test]
fn any_corrupted_byte_is_detected() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("doc.txt");
    fs::write(&src, data(stream::CHUNK + 500, 9)).unwrap();
    let r = bl::lock(
        &[src],
        KEY,
        &LockOptions {
            hint: "hi".into(),
            ..opts(Level::Min)
        },
        None,
    )
    .unwrap();
    let good = fs::read(&r.output).unwrap();
    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();

    let header_len = bl::Header::read(&mut &good[..]).unwrap().1.len();
    let mut spots: Vec<usize> = (0..header_len).collect();
    spots.extend([
        header_len,
        header_len + 100,
        header_len + stream::CHUNK + 15,
        header_len + stream::CHUNK + 16,
        good.len() - 1,
    ]);
    for i in spots {
        let mut bad = good.clone();
        bad[i] ^= 0x01;
        let f = t.path().join("bad.blk");
        fs::write(&f, &bad).unwrap();
        assert!(
            bl::unlock(&f, KEY, &to(&out), None).is_err(),
            "byte {i} flip not detected"
        );
        assert!(entries(&out).is_empty(), "byte {i}: files left behind");
    }
}

#[test]
fn truncated_or_extended_files_are_rejected() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("big.bin");
    fs::write(&src, data(2 * stream::CHUNK + 100, 5)).unwrap();
    let r = bl::lock(&[src], KEY, &opts(Level::Min), None).unwrap();
    let good = fs::read(&r.output).unwrap();
    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    let header_len = bl::Header::read(&mut &good[..]).unwrap().1.len();
    let chunk = stream::CHUNK + stream::TAG;

    let mut cases: Vec<Vec<u8>> = vec![
        good[..good.len() - 1].to_vec(),
        good[..header_len + chunk].to_vec(), // cut exactly at a chunk boundary
        good[..header_len + 2 * chunk].to_vec(),
        good[..header_len].to_vec(),
        good[..10].to_vec(),
    ];
    let mut longer = good.clone();
    longer.extend_from_slice(&[0u8; 40]);
    cases.push(longer);
    let mut swapped = good.clone(); // swap the first two chunks
    let (a, b) = (header_len, header_len + chunk);
    let first = swapped[a..b].to_vec();
    swapped.copy_within(b..b + chunk, a);
    swapped[b..b + chunk].copy_from_slice(&first);
    cases.push(swapped);

    for (i, bad) in cases.iter().enumerate() {
        let f = t.path().join("bad.blk");
        fs::write(&f, bad).unwrap();
        assert!(
            bl::unlock(&f, KEY, &to(&out), None).is_err(),
            "case {i} accepted"
        );
        assert!(entries(&out).is_empty(), "case {i}: files left behind");
    }
}

#[test]
fn not_a_bytelock_file() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("x.blk");
    fs::write(&f, b"just some text file").unwrap();
    assert!(matches!(
        bl::unlock(&f, KEY, &UnlockOptions::default(), None),
        Err(Error::NotBytelock)
    ));
    fs::write(&f, b"").unwrap();
    assert!(matches!(bl::info(&f), Err(Error::NotBytelock)));
}

#[test]
fn existing_files_are_never_overwritten_by_default() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("a.txt");
    fs::write(&src, b"new").unwrap();
    let r = bl::lock(&[src.clone()], KEY, &opts(Level::Min), None).unwrap();

    // Locking again picks a fresh name instead of replacing a.txt.blk.
    let r2 = bl::lock(&[src.clone()], KEY, &opts(Level::Min), None).unwrap();
    assert_eq!(r2.output, t.path().join("a.txt (2).blk"));
    // An explicit output path that exists needs overwrite.
    let explicit = LockOptions {
        output: Some(r.output.clone()),
        ..opts(Level::Min)
    };
    assert!(matches!(
        bl::lock(&[src.clone()], KEY, &explicit, None),
        Err(Error::Exists(_))
    ));

    // Unlocking next to the original refuses to replace it...
    fs::write(&src, b"edited since").unwrap();
    let e = bl::unlock(&r.output, KEY, &UnlockOptions::default(), None).unwrap_err();
    assert!(matches!(e, Error::Exists(_)), "{e}");
    assert_eq!(fs::read(&src).unwrap(), b"edited since");
    // ...unless asked to.
    bl::unlock(
        &r.output,
        KEY,
        &UnlockOptions {
            output_dir: None,
            overwrite: true,
        },
        None,
    )
    .unwrap();
    assert_eq!(fs::read(&src).unwrap(), b"new");
    let names: Vec<_> = entries(t.path())
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        ["a.txt", "a.txt (2).blk", "a.txt.blk"],
        "leftover temp files"
    );
}

#[test]
fn overwrite_replaces_a_folder_whole() {
    let t = tempfile::tempdir().unwrap();
    make_tree(t.path());
    let photos = t.path().join("Photos");
    let before = snapshot(&photos);
    let r = bl::lock(&[photos.clone()], KEY, &opts(Level::Min), None).unwrap();
    fs::write(photos.join("added later.txt"), b"x").unwrap();
    bl::unlock(
        &r.output,
        KEY,
        &UnlockOptions {
            output_dir: None,
            overwrite: true,
        },
        None,
    )
    .unwrap();
    assert_eq!(snapshot(&photos), before);
}

#[test]
fn delete_originals_only_when_asked_and_after_success() {
    let t = tempfile::tempdir().unwrap();
    make_tree(t.path());
    let photos = t.path().join("Photos");
    let before = snapshot(&photos);
    let file = t.path().join("loose.txt");
    fs::write(&file, b"loose").unwrap();

    // A failure (bad hint) must not delete anything.
    let bad = LockOptions {
        hint: KEY.to_uppercase(),
        delete_originals: true,
        ..opts(Level::Min)
    };
    assert!(bl::lock(&[photos.clone(), file.clone()], KEY, &bad, None).is_err());
    assert!(photos.exists() && file.exists());

    let del = LockOptions {
        delete_originals: true,
        ..opts(Level::Min)
    };
    let r = bl::lock(&[photos.clone(), file.clone()], KEY, &del, None).unwrap();
    assert!(r.not_deleted.is_empty(), "{:?}", r.not_deleted);
    assert!(!photos.exists() && !file.exists());

    bl::unlock(&r.output, KEY, &UnlockOptions::default(), None).unwrap();
    assert_eq!(snapshot(&photos), before);
    assert_eq!(fs::read(&file).unwrap(), b"loose");
}

#[test]
fn refuses_to_save_inside_a_folder_it_will_delete() {
    let t = tempfile::tempdir().unwrap();
    make_tree(t.path());
    let photos = t.path().join("Photos");
    let o = LockOptions {
        output: Some(photos.join("raw")),
        delete_originals: true,
        ..opts(Level::Min)
    };
    assert!(bl::lock(&[photos.clone()], KEY, &o, None).is_err());
    assert!(photos.join("a.jpg").exists());
}

#[test]
fn high_levels_pad_size_and_hide_name() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("tiny.txt");
    let b = t.path().join("small.txt");
    fs::write(&a, b"1").unwrap();
    fs::write(&b, data(3000, 1)).unwrap();
    let la = bl::lock(&[a.clone()], KEY, &opts(Level::High), None).unwrap();
    let lb = bl::lock(&[b.clone()], KEY, &opts(Level::High), None).unwrap();
    for r in [&la, &lb] {
        let name = r.output.file_name().unwrap().to_string_lossy().into_owned();
        assert!(!name.contains("tiny") && !name.contains("small"), "{name}");
        assert!(name.ends_with(".blk"));
    }
    assert_eq!(
        fs::metadata(&la.output).unwrap().len(),
        fs::metadata(&lb.output).unwrap().len()
    );
    let ma = bl::lock(&[a], KEY, &opts(Level::Min), None).unwrap();
    assert!(
        fs::metadata(&ma.output).unwrap().len() < 400,
        "min level adds no padding beyond the fixed-size header"
    );
}

#[test]
fn padme_bounds() {
    assert_eq!(archive::padme(0), 0);
    assert_eq!(archive::padme(1), 1);
    for n in [
        2u64,
        3,
        100,
        1000,
        4097,
        65_537,
        1 << 20,
        123_456_789,
        u64::MAX / 3,
    ] {
        let p = archive::padme(n);
        assert!(p >= n);
        assert!((p - n) as f64 <= n as f64 * 0.125, "{n} -> {p}");
    }
}

fn raw_file_entry(path: &str) -> Vec<u8> {
    let mut c = vec![archive::TAG_FILE];
    c.extend_from_slice(&(path.len() as u16).to_le_bytes());
    c.extend_from_slice(path.as_bytes());
    c.extend_from_slice(&3u64.to_le_bytes());
    c.extend_from_slice(b"bad");
    c.push(archive::TAG_END);
    c
}

/// Contents that try to escape the output folder are refused on every
/// system, even though they authenticate (only someone with the key could
/// make such a file).
#[test]
fn malicious_paths_are_refused() {
    let t = tempfile::tempdir().unwrap();
    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    for path in [
        "../evil.txt",
        "a/../../evil.txt",
        "/abs.txt",
        "a//b",
        "./x",
        "a\nb",
        "",
    ] {
        let f = t.path().join("evil.blk");
        let _ = fs::remove_file(&f);
        bl::seal_raw_contents(&f, &raw_file_entry(path), KEY, Level::Min, "").unwrap();
        let e = bl::unlock(&f, KEY, &to(&out), None).unwrap_err();
        assert!(e.to_string().starts_with("can't decrypt"), "{path:?}: {e}");
        assert!(entries(&out).is_empty(), "{path:?} left files");
    }
    assert!(!t.path().join("evil.txt").exists());
}

/// Names that are fine on Linux and macOS but that Windows can't create (or
/// would read as a path, like `a\..\b`).
const WINDOWS_ONLY_BAD: [&str; 5] = [
    "C:\\evil.txt",
    "con.txt",
    "a\\..\\b",
    "what?.txt",
    "trailing.",
];

#[cfg(windows)]
#[test]
fn windows_refuses_names_it_cannot_create() {
    let t = tempfile::tempdir().unwrap();
    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    for path in WINDOWS_ONLY_BAD {
        let f = t.path().join("from-linux.blk");
        let _ = fs::remove_file(&f);
        bl::seal_raw_contents(&f, &raw_file_entry(path), KEY, Level::Min, "").unwrap();
        let e = bl::unlock(&f, KEY, &to(&out), None)
            .unwrap_err()
            .to_string();
        assert!(
            e.starts_with("can't decrypt on this system") && e.contains("Windows"),
            "{path:?}: {e}"
        );
        assert!(entries(&out).is_empty(), "{path:?} left files");
    }
    assert!(!t.path().join("evil.txt").exists());
}

/// On Linux and macOS those names are ordinary files and stay inside the
/// output folder.
#[cfg(not(windows))]
#[test]
fn unix_keeps_windows_only_names_inside_the_folder() {
    let t = tempfile::tempdir().unwrap();
    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    for path in WINDOWS_ONLY_BAD {
        let f = t.path().join("names.blk");
        let _ = fs::remove_file(&f);
        bl::seal_raw_contents(&f, &raw_file_entry(path), KEY, Level::Min, "").unwrap();
        bl::unlock(&f, KEY, &to(&out), None).unwrap();
        assert_eq!(
            entries(&out),
            vec![out.join(path)],
            "{path:?} must be one file inside out/"
        );
        fs::remove_file(out.join(path)).unwrap();
    }
    assert!(!t.path().join("evil.txt").exists());
}

/// Linux users can lock files with names Windows doesn't allow; ByteLock
/// says which ones won't unlock on Windows.
#[cfg(not(windows))]
#[test]
fn unix_locks_windows_unfriendly_names_and_says_so() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("notes");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("meeting 10:30.txt"), b"a").unwrap();
    fs::write(dir.join("Readme"), b"b").unwrap();
    fs::write(dir.join("README"), b"c").unwrap();
    fs::write(dir.join("fine.txt"), b"d").unwrap();
    let r = bl::lock(&[dir.clone()], KEY, &opts(Level::Min), None).unwrap();
    let flagged: Vec<&str> = r.not_portable.iter().map(|(p, _)| p.as_str()).collect();
    assert!(flagged.contains(&"notes/meeting 10:30.txt"), "{flagged:?}");
    assert!(
        flagged.contains(&"notes/Readme") && flagged.contains(&"notes/README"),
        "{flagged:?}"
    );
    assert!(!flagged.contains(&"notes/fine.txt"));

    let out = t.path().join("out");
    bl::unlock(&r.output, KEY, &to(&out), None).unwrap();
    assert_eq!(fs::read(out.join("notes/meeting 10:30.txt")).unwrap(), b"a");
    assert_eq!(fs::read(out.join("notes/Readme")).unwrap(), b"b");
    assert_eq!(fs::read(out.join("notes/README")).unwrap(), b"c");
}

#[test]
fn portable_names_are_not_flagged() {
    let t = tempfile::tempdir().unwrap();
    make_tree(t.path());
    let r = bl::lock(&[t.path().join("Photos")], KEY, &opts(Level::Min), None).unwrap();
    assert!(r.not_portable.is_empty(), "{:?}", r.not_portable);
}

#[test]
fn hint_rules() {
    assert!(bl::check_key_and_hint("", "").is_err());
    assert!(bl::check_key_and_hint("hunter22", "my key is HUNTER22").is_err());
    assert!(bl::check_key_and_hint("hunter22", "the dog's name and age").is_ok());
    assert!(bl::check_key_and_hint("k", &"x".repeat(2000)).is_err());
}

#[test]
fn unicode_keys_are_normalized() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("u.txt");
    fs::write(&src, b"u").unwrap();
    let composed = "caf\u{e9} au lait";
    let decomposed = "cafe\u{301} au lait";
    let r = bl::lock(&[src], composed, &opts(Level::Min), None).unwrap();
    bl::unlock(&r.output, decomposed, &to(&t.path().join("out")), None).unwrap();
}

#[test]
fn level_kdf_settings_are_stored_and_used() {
    for l in Level::ALL {
        let h = bl::Header::new(l, "h").unwrap();
        let (back, raw) = bl::Header::read(&mut &h.to_bytes()[..]).unwrap();
        assert_eq!(back, h);
        assert_eq!(raw, h.to_bytes());
        assert_eq!(back.kdf, l.kdf());
    }
}

#[test]
fn cancel_leaves_nothing() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("a.bin");
    fs::write(&src, data(10, 1)).unwrap();
    let p = bl::Progress::new();
    p.cancel();
    assert!(matches!(
        bl::lock(&[src], KEY, &opts(Level::Min), Some(&p)),
        Err(Error::Cancelled)
    ));
    assert_eq!(entries(t.path()).len(), 1);
}
