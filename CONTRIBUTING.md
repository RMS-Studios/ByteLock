<!--
  ByteLock - made by RMS Studios.
  Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
  SPDX-License-Identifier: GPL-3.0-or-later
  This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).
-->
# Contributing to ByteLock

Thanks for helping. ByteLock protects people's files, so changes are held to
a simple standard: they must never make an existing file unopenable, never
weaken the encryption, and never lose data. This guide covers setting up,
where things live, the rules for crypto and file-format changes, and what we
look for in a pull request.

## Setup

You need:

- **Rust** (stable): <https://rustup.rs>. On Windows, use the MSVC toolchain.
  On Linux nothing else is needed to build; to run the app you need a normal
  X11 or Wayland desktop.
- Git
- Python 3, only for `scripts/add-headers.py`

```powershell
git clone https://github.com/RMS-Studios/ByteLock.git
cd ByteLock
cargo build
cargo run -p bytelock-gui
```

On Windows, if `cargo` isn't found in a new terminal, add `~/.cargo/bin` to
`PATH`.

Set `BYTELOCK_NO_UPDATE_CHECK=1` while developing so the apps don't check
GitHub for updates.

### VS Code

Open the folder and accept the recommended extensions (rust-analyzer, C/C++
for debugging, Even Better TOML, GitHub Actions). The workspace includes:

- **Tasks** (Terminal → Run Task): build, release build, test, clippy, fmt
  check, run the GUI, run it with the update prompt showing, regenerate the
  icon, package a release, and `bytelock info` on a file you pick.
- **Debug configs** (Run and Debug): the GUI, the GUI with the update prompt,
  the GUI on the format 1 test file, and the CLI's `info`.

## Where things live

| You want to change... | Look in |
|---|---|
| Locking and unlocking (temp files, verify, extract, overwrite rules) | `crates/bytelock-core/src/lib.rs` |
| The file header, hidden metadata, encryption method versions | `crates/bytelock-core/src/header.rs` |
| Chunked encryption (XChaCha20-Poly1305 STREAM) | `crates/bytelock-core/src/stream.rs` |
| Names and sizes inside the encrypted contents, path safety, padding | `crates/bytelock-core/src/archive.rs` |
| Strength levels (Argon2id costs, padding, random names) | `crates/bytelock-core/src/level.rs` |
| Error messages | `crates/bytelock-core/src/error.rs` |
| Commit stamp, version and legal notice text | `crates/bytelock-core/build.rs`, `src/build_info.rs` |
| Update check | `crates/bytelock-core/src/update.rs` (the `update` feature) |
| Command line | `crates/bytelock/src/main.rs` |
| Desktop app | `crates/bytelock-gui/src/` |
| The icon | `assets/icon/bytelock.svg`, then `cargo run -p icongen -- --preview sheet.png` |
| Packaging and releases | `scripts/` (`package.ps1` for Windows, `package-linux.sh` for Linux), `packaging/linux/`, `.github/workflows/` |
| File name rules per OS | `archive.rs` (`check_name`, `windows_problem`) |

## Rules for crypto and the file format

These matter more than anything else here. A mistake in them can lock people
out of their own files.

1. **No home-made cryptography.** Use well-reviewed primitives from
   established crates (RustCrypto, blake3). No custom ciphers, no
   "extra scrambling" layers, no clever shortcuts.
2. **Never change how an existing encryption version works.** Version v1
   must decrypt v1 files the same way forever. To change the method (a new
   cipher, a different key derivation, a different chunk size), add a new
   version:
   - append it to `METHODS` in `header.rs` with the next number (v2, v3...),
   - set `CURRENT_METHOD` to it,
   - add its arm wherever the code matches on `header.method` (key
     derivation in `lib.rs`, and the stream if the cipher changes),
   - keep every older arm.
3. **Old files must keep opening.** `tests/fixtures/v1-min.blk` was made by
   the first build and must always unlock. When you add a new header format
   or encryption version, commit a small fixture made with it and a test that
   opens it, the same way.
4. **New metadata fields** go in the header's tag list. Use a tag without the
   high bit if older builds can safely ignore the field, and one with the high
   bit (critical) if they must refuse the file without it. Document the tag in
   the table at the top of `header.rs`.
5. **Never store the key**, a hash of it, or anything that lets someone check
   a guess faster than running Argon2id on it.
6. **Fail clearly, never crash.** Problems opening a file are errors that
   start with "can't decrypt:" and say why (wrong key, corrupted metadata,
   needs a newer ByteLock). Parsing code must not panic on any input; the
   garbage-header tests show the standard.
7. **Never write partial output or touch the user's files on failure.**
   Locking verifies before renaming and only deletes originals after that;
   unlocking only moves results into place after the last chunk
   authenticates. Keep it that way.

Changes to anything in this section get extra review. Please explain in the
pull request why the change is safe.

## Before you open a pull request

1. `cargo test` passes.
2. `cargo clippy --all-targets -- -D warnings` is clean.
   CI runs both on Windows and Linux; code that touches paths or files
   should work on both (see "File names on Windows and Linux" in the README).
3. `cargo fmt --all` has been run.
4. Every new file has the copyright header: run
   `python scripts/add-headers.py` (the `headers` test fails otherwise).
5. New behaviour comes with a test. The tests in
   `crates/bytelock-core/tests/` show the patterns: round trips, flipping
   bytes, truncating files, and checking that nothing is left on disk after
   a failure.
6. For app changes, include a screenshot. `bytelock-gui --screenshot out.png
   [--key K] [--fake-update] [--about] [files...]` renders the window and
   saves it.
7. Add a line under **Unreleased** in [CHANGELOG.md](CHANGELOG.md) if users
   would notice the change.

## Releases

Releases only happen when a maintainer starts one: on GitHub, **Actions →
Release → Run workflow** (choose the branch), or
`gh workflow run release.yml --ref master`. It tests, packages and publishes
that branch's latest commit as `ByteLock <short-hash> (<date>)`. Running it
again on a commit that already has a release does nothing, and pushing
commits never publishes anything.

The **Unreleased** section of the changelog becomes the release notes, along
with the commits since the previous release (`scripts/release-notes.ps1 -Out
notes.md` previews them). After the release, move those items under a
heading for it. `scripts/package.ps1` builds the package locally (output in
`target/dist`). Each release carries a `build.json` that the apps' update
check reads, so publishing a release is what tells users to update.

## Style

- Follow the style of the code around you; `cargo fmt` decides formatting.
- Comments explain *why*, especially around crypto and file handling: what
  could go wrong without this line.
- User-facing text is plain and honest. Don't overstate what ByteLock
  protects; the README's "What ByteLock doesn't do" section is the model.
- Keep pull requests focused on one thing. Write commit messages that say
  what changed and why.

## Reporting bugs

Open an issue with what you did, what you expected and what happened, your
ByteLock build (top right of the app, or `bytelock --version`), and
`bytelock info` for the file if one is involved. **Never post your key, and
don't attach a locked file whose contents you care about.**

Security problems: see [SECURITY.md](SECURITY.md) instead of opening an issue.

## License

ByteLock is made by RMS Studios and licensed under the
[GNU GPL v3 or later](LICENSE), with the additional terms in
[NOTICE](NOTICE). By contributing, you agree that your contribution is
licensed under the same terms and that you have the right to submit it. You
keep the copyright to your own changes, and you may add your name to the
copyright lines of the files you change. The existing RMS Studios headers
stay as they are.
