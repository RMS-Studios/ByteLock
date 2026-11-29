# Changelog

What changed between ByteLock releases. The release workflow copies the
"Unreleased" section into the notes of the next release; move it under a
dated heading afterwards.

## Unreleased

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

### Compatibility
- Format 1 files from the first build still open. New files use format 2,
  which the first build can't read.

## 146e19b (2026-11-28)

First version: lock files and folders with a key that is never stored;
Argon2id + XChaCha20-Poly1305, strength levels, hint, CLI and desktop app.
