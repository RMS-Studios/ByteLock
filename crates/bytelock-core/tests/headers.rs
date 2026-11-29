// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

//! Every source and config file in the repository must start with the
//! ByteLock copyright header (NOTICE, GPL-3.0 section 7(b)). CI runs this,
//! so a file added without it, or with it removed, fails the build.
//! `python scripts/add-headers.py` adds it to new files.

use std::path::{Path, PathBuf};

const REQUIRED: [&str; 4] = [
    "ByteLock - made by RMS Studios.",
    "Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>",
    "SPDX-License-Identifier: GPL-3.0-or-later",
    "This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).",
];

/// Same table as scripts/add-headers.py.
fn needs_header(p: &Path) -> bool {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if matches!(name, "Cargo.lock" | "LICENSE" | "NOTICE") {
        return false;
    }
    if name == ".gitignore" || name == ".editorconfig" {
        return true;
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "rs" | "json" | "toml" | "yml" | "yaml" | "ps1" | "py" | "sh" | "desktop" | "svg" | "md"
    )
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(name.as_str(), "target" | ".git" | "node_modules") {
                walk(&p, out);
            }
        } else if needs_header(&p) {
            out.push(p);
        }
    }
}

#[test]
fn every_file_has_the_copyright_header() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root.join("NOTICE").exists() {
        return; // not in the repository (e.g. a packaged crate)
    }
    let mut files = Vec::new();
    walk(&root, &mut files);
    assert!(
        files.len() > 30,
        "found only {} files; is the walk broken?",
        files.len()
    );

    let missing: Vec<String> = files
        .iter()
        .filter(|p| {
            let text = std::fs::read_to_string(p).unwrap_or_default();
            let top: String = text.lines().take(12).collect::<Vec<_>>().join("\n");
            !REQUIRED.iter().all(|line| top.contains(line))
        })
        .map(|p| p.strip_prefix(&root).unwrap_or(p).display().to_string())
        .collect();
    assert!(
        missing.is_empty(),
        "these files are missing the ByteLock copyright header (run `python scripts/add-headers.py`):\n  {}",
        missing.join("\n  ")
    );
}

#[test]
fn license_and_notice_are_present() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root.join("NOTICE").exists() {
        return;
    }
    let license = std::fs::read_to_string(root.join("LICENSE")).unwrap();
    assert!(
        license.contains("GNU GENERAL PUBLIC LICENSE")
            && license.contains("Version 3, 29 June 2007")
    );
    let notice = std::fs::read_to_string(root.join("NOTICE")).unwrap();
    assert!(notice.contains("Copyright (C) 2026 RMS Studios"));
    assert!(notice.contains("section 7"));
}
