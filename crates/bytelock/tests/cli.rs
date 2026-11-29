// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

use std::fs;
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn bytelock(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bytelock"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn lock_info_unlock() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("stuff");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("sub/a.txt"), b"alpha").unwrap();
    let blk = t.path().join("stuff.blk");
    let (d, b) = (dir.to_str().unwrap(), blk.to_str().unwrap());

    let o = bytelock(
        &[
            "lock",
            d,
            "-l",
            "min",
            "--hint",
            "pet name",
            "-o",
            b,
            "--key-stdin",
        ],
        "a long key phrase here\n",
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    let o = bytelock(&["info", b], "");
    let info = String::from_utf8_lossy(&o.stdout);
    assert!(info.contains("pet name") && info.contains("min"), "{info}");

    let out = t.path().join("out");
    let o = bytelock(
        &["unlock", b, "-o", out.to_str().unwrap(), "--key-stdin"],
        "wrong key\n",
    );
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("wrong key"));
    assert!(!out.join("stuff").exists());

    let o = bytelock(
        &["unlock", b, "-o", out.to_str().unwrap(), "--key-stdin"],
        "a long key phrase here\r\n",
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(fs::read(out.join("stuff/sub/a.txt")).unwrap(), b"alpha");
}

#[test]
fn delete_originals_needs_confirmation() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("keep.txt");
    fs::write(&f, b"keep").unwrap();
    let o = bytelock(
        &[
            "lock",
            f.to_str().unwrap(),
            "-l",
            "min",
            "--delete-originals",
            "--key-stdin",
        ],
        "a long key phrase here\n",
    );
    assert!(!o.status.success());
    assert!(f.exists());
}
