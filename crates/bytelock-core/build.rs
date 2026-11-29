// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! Stamps the build with the git commit it was built from
//! (`BYTELOCK_COMMIT`, `BYTELOCK_COMMIT_TIME`), read by
//! `bytelock_core::build_info`. Every file ByteLock locks records it, and
//! the update check compares it with the latest release. CI can pass both
//! in the environment instead; builds outside a git checkout are stamped
//! "unknown".

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    println!("cargo:rerun-if-env-changed=BYTELOCK_COMMIT");
    println!("cargo:rerun-if-env-changed=BYTELOCK_COMMIT_TIME");
    let commit = std::env::var("BYTELOCK_COMMIT")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| git(&root, &["rev-parse", "HEAD"]))
        .unwrap_or_else(|| "unknown".into());
    let time = std::env::var("BYTELOCK_COMMIT_TIME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| git(&root, &["log", "-1", "--format=%ct", "HEAD"]))
        .unwrap_or_else(|| "0".into());
    println!("cargo:rustc-env=BYTELOCK_COMMIT={commit}");
    println!("cargo:rustc-env=BYTELOCK_COMMIT_TIME={time}");

    // Rebuild the stamp whenever HEAD moves: HEAD itself (branch switches),
    // the branch it points at (new commits), and packed refs.
    let git_dir = root.join(".git");
    if git_dir.is_dir() {
        let head = git_dir.join("HEAD");
        println!("cargo:rerun-if-changed={}", head.display());
        if let Ok(h) = std::fs::read_to_string(&head) {
            if let Some(r) = h.trim().strip_prefix("ref: ") {
                println!("cargo:rerun-if-changed={}", git_dir.join(r).display());
            }
        }
        println!(
            "cargo:rerun-if-changed={}",
            git_dir.join("packed-refs").display()
        );
    }
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}
