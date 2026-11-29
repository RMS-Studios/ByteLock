// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! Header formats: hidden metadata in format 2, build stamps, methods, and
//! files from older and newer builds.

use std::fs;
use std::path::Path;

use bytelock_core::{
    self as bl, build_info, header, Error, Header, Level, LockOptions, UnlockOptions,
};

const KEY: &str = "correct horse battery staple";

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Made by the first release (commit 146e19b, header format 1) with
/// `bytelock lock hello -l min --hint "v1 fixture hint"`, key "fixture key one".
#[test]
fn format_1_files_from_the_first_release_still_open() {
    let f = fixture("v1-min.blk");
    let info = bl::info(&f).unwrap();
    assert_eq!(info.header.format, 1);
    assert_eq!(info.header.method, 1);
    assert_eq!(info.header.hint, "v1 fixture hint");
    assert_eq!(info.header.made_by, None);
    assert!(!info.header.older_method());

    let t = tempfile::tempdir().unwrap();
    assert!(matches!(
        bl::unlock(
            &f,
            "wrong",
            &UnlockOptions {
                output_dir: Some(t.path().into()),
                overwrite: false
            },
            None
        ),
        Err(Error::WrongKeyOrCorrupt)
    ));
    bl::unlock(
        &f,
        "fixture key one",
        &UnlockOptions {
            output_dir: Some(t.path().into()),
            overwrite: false,
        },
        None,
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(t.path().join("hello/greeting.txt")).unwrap(),
        "Hello from ByteLock format 1.\n"
    );
    assert_eq!(
        fs::read_to_string(t.path().join("hello/sub/n.txt")).unwrap(),
        "nested\n"
    );
}

#[test]
fn new_files_hide_their_metadata_and_record_the_build() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("plans.txt");
    fs::write(&src, b"x").unwrap();
    let hint = "the blue notebook, second page";
    let r = bl::lock(
        &[src],
        KEY,
        &LockOptions {
            hint: hint.into(),
            level: Level::Min,
            ..Default::default()
        },
        None,
    )
    .unwrap();

    let bytes = fs::read(&r.output).unwrap();
    assert_eq!(&bytes[..9], b"BYTELOCK\x02");
    for needle in [hint.as_bytes(), b"blue", build_info::COMMIT.as_bytes()] {
        assert!(
            !bytes.windows(needle.len()).any(|w| w == needle),
            "{:?} readable in the file",
            String::from_utf8_lossy(needle)
        );
    }

    // ...but any build can read it back without the key.
    let h = bl::info(&r.output).unwrap().header;
    assert_eq!(h.format, header::FORMAT);
    assert_eq!(h.method, header::CURRENT_METHOD);
    assert_eq!(h.hint, hint);
    assert_eq!(h.level, Level::Min);
    let made_by = h.made_by.unwrap();
    assert_eq!(made_by.commit, build_info::COMMIT);
    assert_eq!(made_by.commit_time, build_info::commit_time());
}

#[test]
fn metadata_size_does_not_reveal_hint_length() {
    let a = Header::new(Level::Min, "a").unwrap().to_bytes();
    let b = Header::new(Level::Min, "a somewhat longer hint here")
        .unwrap()
        .to_bytes();
    assert_eq!(a.len(), b.len());
}

#[test]
fn header_round_trips_and_keeps_unknown_informational_fields() {
    let mut h = Header::new(Level::High, "hint").unwrap();
    h.unknown_fields
        .push((0x30, b"added by a later build".to_vec()));
    let bytes = h.to_bytes();
    let (back, raw) = Header::read(&mut &bytes[..]).unwrap();
    assert_eq!(raw, bytes);
    assert_eq!(back, h);
    assert_eq!(back.to_bytes(), bytes);
}

fn file_with(h: &Header, dir: &Path) -> std::path::PathBuf {
    let f = dir.join("from-the-future.blk");
    let mut bytes = h.to_bytes();
    bytes.extend_from_slice(&[0u8; 64]);
    fs::write(&f, bytes).unwrap();
    f
}

#[test]
fn newer_encryption_version_says_what_this_build_supports() {
    let t = tempfile::tempdir().unwrap();
    let mut h = Header::new(Level::Min, "still readable?").unwrap();
    h.method = header::max_method() + 2;
    h.made_by = Some(header::MadeBy {
        commit: "f00dfacecafe0000000000000000000000000000".into(),
        commit_time: 1_900_000_000,
    });
    let f = file_with(&h, t.path());
    for e in [
        bl::unlock(&f, KEY, &UnlockOptions::default(), None).unwrap_err(),
        bl::info(&f).unwrap_err(),
    ] {
        match &e {
            Error::UnsupportedMethod {
                file,
                supported,
                made_by,
            } => {
                assert_eq!(*file, header::max_method() + 2);
                assert_eq!(*supported, header::max_method());
                assert!(made_by.as_deref().is_some_and(|b| b.starts_with("f00dfac")));
            }
            other => panic!("expected UnsupportedMethod, got {other:?}"),
        }
        let msg = e.to_string();
        let (v_file, v_max) = (
            format!("v{}", header::max_method() + 2),
            format!("up to v{}", header::max_method()),
        );
        assert!(
            msg.starts_with("can't decrypt") && msg.contains(&v_file) && msg.contains(&v_max),
            "{msg}"
        );
        assert!(msg.contains("Update ByteLock"), "{msg}");
    }
}

#[test]
fn newer_required_fields_ask_for_an_update() {
    let t = tempfile::tempdir().unwrap();
    let mut h = Header::new(Level::Min, "h").unwrap();
    h.unknown_fields.push((0x9a, vec![1, 2, 3])); // critical tag
    let f = file_with(&h, t.path());
    let e = bl::unlock(&f, KEY, &UnlockOptions::default(), None).unwrap_err();
    assert!(matches!(e, Error::NeedsNewer { .. }), "{e:?}");
    assert!(e.to_string().contains("Update ByteLock"));
}

/// Damaged or garbage headers of every length come back as errors that say
/// why, never a panic.
#[test]
fn garbage_headers_never_panic() {
    let good = Header::new(Level::Min, "hint").unwrap().to_bytes();
    let mut x = 0x2545_f491u32;
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    // Every truncation of a real header.
    for n in 0..good.len() {
        assert!(
            Header::read(&mut &good[..n]).is_err(),
            "truncated to {n} accepted"
        );
    }
    // Every single-byte flip.
    for i in 0..good.len() {
        let mut b = good.clone();
        b[i] ^= 0x40;
        if let Err(e) = Header::read(&mut &b[..]) {
            assert!(e.to_string().starts_with("can't decrypt"), "{e}");
        }
    }
    // Random bytes after a valid magic and either format number.
    for _ in 0..2000 {
        let mut b = b"BYTELOCK".to_vec();
        b.push(1 + (rnd() % 2) as u8);
        let len = (rnd() % 400) as usize;
        b.extend((0..len).map(|_| rnd() as u8));
        let _ = Header::read(&mut &b[..]);
    }
}

#[test]
fn corrupted_metadata_says_so() {
    let mut b = Header::new(Level::Min, "h").unwrap().to_bytes();
    let last = b.len() - 1;
    b[last] ^= 1;
    let e = Header::read(&mut &b[..]).unwrap_err();
    assert!(matches!(e, Error::BadHeader(_)));
    assert!(
        e.to_string()
            .starts_with("can't decrypt: this file's metadata is corrupted"),
        "{e}"
    );
}

#[test]
fn unknown_format_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("v9.blk");
    fs::write(&f, b"BYTELOCK\x09rest").unwrap();
    assert!(matches!(bl::info(&f), Err(Error::UnsupportedVersion(9))));
}

#[test]
fn damaged_metadata_is_reported_and_nothing_is_written() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("a");
    fs::write(&src, b"a").unwrap();
    let r = bl::lock(
        &[src],
        KEY,
        &LockOptions {
            level: Level::Min,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let mut bytes = fs::read(&r.output).unwrap();
    bytes[9 + 24 + 4 + 5] ^= 0x10; // inside the sealed metadata
    let f = t.path().join("bad.blk");
    fs::write(&f, &bytes).unwrap();
    assert!(matches!(bl::info(&f), Err(Error::BadHeader(_))));
    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    assert!(bl::unlock(
        &f,
        KEY,
        &UnlockOptions {
            output_dir: Some(out.clone()),
            overwrite: false
        },
        None
    )
    .is_err());
    assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
}

#[test]
fn every_known_method_is_listed() {
    assert!(header::method(header::CURRENT_METHOD).is_some());
    assert_eq!(
        header::METHODS.first().unwrap().id,
        1,
        "method 1 must stay for format 1 files"
    );
}
