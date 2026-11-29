<!--
  ByteLock - made by RMS Studios.
  Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
  SPDX-License-Identifier: GPL-3.0-or-later
  This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).
-->
# Changelog

What changed between ByteLock releases. The release workflow copies the
"Unreleased" section into the notes of the next release; move it under a
dated heading afterwards.

## Unreleased

### Added
- Linux support. Releases include `ByteLock-<build>-linux-x64.tar.gz` (glibc
  2.35+) with an `install.sh` that adds ByteLock to `~/.local/bin` and the app
  menu. CI builds and tests everything on Linux and starts the desktop app
  under a virtual display.
- On Linux, ByteLock locks file names that Windows doesn't allow (`a:b.txt`,
  names differing only in case) and lists the ones that won't unlock on
  Windows. Windows refuses them with a clear "can't decrypt on this system"
  before writing anything.

## b46b358 (2026-11-29)

First published release.

### Added
- Header format 2: the hint and all other metadata are sealed instead of
  stored as plain text. Every ByteLock build can still read them without the
  key (the metadata key is built in and public), but they no longer show up
  in a text editor or hex dump, and damage to them is detected.
- Each file records its encryption method version (v1) and the commit of the
  build that made it. Later builds keep every older method, so files made
  with v1 keep opening after a v2 exists.
- Clear errors instead of failures: corrupted metadata, and files made with a
  newer encryption version ("uses v3, this ByteLock supports up to v2,
  update"), with a download button in the app.
- Update check: the app shows "Update available" (recommended, with Update
  and Ignore) when a newer build is released; the CLI prints a one-line note.
  `BYTELOCK_NO_UPDATE_CHECK=1` turns it off.
- Builds are stamped with their commit (`bytelock --version`, top right of
  the app).
- Icon (assets/icon, regenerate with `cargo run -p icongen`).
- CI (build, test, clippy, Windows artifact) and a manual release workflow.

### License
- ByteLock is now licensed under the GNU GPL v3 or later (was Apache-2.0),
  copyright RMS Studios. A NOTICE file adds GPL section 7 terms: keep the
  RMS Studios attribution, mark modified versions, no use of the names or
  icon for modified versions.
- Every source and config file starts with a copyright header; a test fails
  the build if one is missing. The app has an About window and
  `bytelock --version` shows the legal notice.

### Compatibility
- Format 1 files from the first build still open. New files use format 2,
  which the first build can't read.

## 146e19b (2026-11-28)

First version: lock files and folders with a key that is never stored;
Argon2id + XChaCha20-Poly1305, strength levels, hint, CLI and desktop app.
