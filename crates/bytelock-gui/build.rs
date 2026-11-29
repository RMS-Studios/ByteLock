// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! Embeds the ByteLock icon in `bytelock-gui.exe` (Windows), so it shows in
//! Explorer, on the taskbar and in Alt+Tab. The icon is
//! assets/icon/bytelock.ico, generated from bytelock.svg by `cargo run -p icongen`.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = manifest
        .join("../../assets/icon/bytelock.ico")
        .canonicalize()
        .expect("assets/icon/bytelock.ico");
    let rc = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("bytelock-gui.rc");
    let ico = ico
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "\\\\");
    std::fs::write(&rc, format!("1 ICON \"{ico}\"\n")).unwrap();
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
    println!("cargo:rerun-if-changed=../../assets/icon/bytelock.ico");
}
