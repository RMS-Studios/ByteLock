<!--
  ByteLock - made by RMS Studios.
  Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
  SPDX-License-Identifier: GPL-3.0-or-later
  This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).
-->
<p align="center"><img src="assets/icon/bytelock-128.png" width="96" alt="ByteLock icon"></p>

# ByteLock

Encrypt a file, several files, or a whole folder with a key you choose.
Only that key can unlock them again. Without it, the `.blk` file is just
noise.

ByteLock **never stores your key**: not the key, not a hash of it, not a
"check value". If you forget it, nobody can get the files back, ByteLock
included. That's why you can save an optional **hint** with each file.

There is a desktop app (`bytelock-gui`) and a command-line tool (`bytelock`),
for **Windows and Linux**. Locked files work on both: a `.blk` made on Windows
opens on Linux and the other way round.

## Install

Download the latest build from the
[Releases page](https://github.com/RMS-Studios/ByteLock/releases/latest):

- **Windows x64:** `ByteLock-<build>-windows-x64.zip`. Unzip it anywhere and
  run `bytelock-gui.exe` (desktop app) or `bytelock.exe` (command line).
  Nothing to install.
- **Linux x64:** `ByteLock-<build>-linux-x64.tar.gz`. Unpack it and run
  `./bytelock-gui` or `./bytelock`, or run `./install.sh` to put both in
  `~/.local/bin` and add ByteLock to your app menu (`./install.sh --uninstall`
  removes it). Needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36
  and later) and a desktop with Vulkan or OpenGL, which any normal X11 or
  Wayland desktop has. The file pickers use your desktop's file chooser
  (the XDG portal); dropping files on the window works too.

Or build it yourself (any OS Rust supports; see
[Building and testing](#building-and-testing)):

```
cargo run --release -p bytelock-gui
```

## Desktop app

**Lock tab:** add files or folders (or drop them on the window), type the
key twice, add a hint if you like, pick a strength, then press **Lock**.
You get one `.blk` file. The originals are left alone unless you tick
*Delete the originals after locking*. ByteLock then asks you to confirm, and
deletes them only after the locked file has been written and checked.

**Unlock tab:** open a `.blk` file (or drop it on the window). The hint
shows straight away. Type the key and press **Unlock**.

## Command line

```
bytelock lock <files or folders...> [-l min|standard|high|max] [--hint TEXT] [-o OUT]
              [--overwrite] [--delete-originals] [--yes] [--key-stdin]
bytelock unlock <file.blk> [-o FOLDER] [--overwrite] [--key-stdin]
bytelock info <file.blk>        # hint, level, encryption version, which build made it; no key needed
bytelock levels                 # what the strength levels mean
```

The key is asked for at a hidden prompt (twice when locking). With
`--key-stdin` it is read from the first line of standard input instead, for
scripts. Don't put keys on the command line, where other programs and shell
history can see them.

## Strength levels, honestly

**Every level uses the same encryption**: XChaCha20-Poly1305 with a 256-bit
key. Nobody breaks that by attacking the cipher. The weak point of any
passphrase tool is the passphrase: an attacker with your `.blk` file just
tries keys over and over. The levels change two things:

1. **How slow each guess is.** The key goes through Argon2id, a deliberately
   slow, memory-hungry function, before it becomes the encryption key.
   Higher levels make each guess cost more time and memory, and that cost
   applies to you once per unlock and to an attacker on every guess.
2. **What the file's size and name give away.** At High and Max the encrypted
   contents are padded (Padmé: at most about 12% bigger, with a floor of
   4 KiB / 64 KiB), so the size reveals much less about the contents. The
   `.blk` file also gets a random name instead of `<original name>.blk`.

| Level    | Argon2id memory, passes | Lock or unlock time* | Cost per guess vs Min | Size padded, random name |
|----------|-------------------------|----------------------|-----------------------|--------------------------|
| min      | 19 MiB, 2               | ~0.1 s               | 1x                    | no                       |
| standard | 64 MiB, 3               | ~0.3 s               | ~5x                   | no                       |
| high     | 256 MiB, 4              | ~1 s                 | ~25x                  | yes                      |
| max      | 1 GiB, 4                | ~3.5 s               | ~100x                 | yes                      |

\* Key derivation only, measured on the development machine; yours will
differ. Max needs 1 GiB of free memory both to lock and to unlock.

**The key matters far more than the level.** Going from Min to Max multiplies
an attacker's work by about 100. Adding one random word to a passphrase
multiplies it by thousands. Four or five random words (`orange piano
moonlight tractor`) at Min are much safer than `password1` at Max. The app
shows a strength estimate (zxcvbn) as you type.

File and folder **names are always encrypted**, at every level. They're inside
the encrypted data, not in the header.

## The hint

The hint is **not protected by your key**. It lives in the file's header,
which is sealed under a key built into ByteLock so that every copy of
ByteLock can show the hint before you type anything. That keeps it out of
text editors and hex dumps, but anyone with ByteLock (or its source) can
read it. Make it something that only means something to you. ByteLock
refuses a hint that contains the key itself. The hint can't be changed
without breaking the file: it is authenticated along with everything else.

Files from the very first build (header format 1) store the hint as plain
text. They still open normally.

## Encryption versions and old files

Every file records which **encryption method version** it was made with
(currently **v1**: Argon2id key, XChaCha20-Poly1305 in 64 KiB chunks) and the
commit of the ByteLock build that made it. If a later ByteLock switches to a
v2, it keeps the v1 code, reads the version from each file and opens it with
the method it was made with. Old files never stop working.

If a file was made with a version this ByteLock doesn't have yet, it says so
instead of failing silently:

> can't decrypt: this file uses encryption v3, but this version of ByteLock
> only supports up to v2. Update ByteLock to open it

The app adds a button to the download page. A file whose header (metadata) is
damaged gives "can't decrypt: this file's metadata is corrupted". In both
cases nothing is decrypted or written.

## Updates

The app checks GitHub for a newer release when it starts. If there is one, it
shows **Update available** ("It's recommended to update") with **Update**,
which opens the release page, and **Ignore**, which hides it until the next
start. The CLI prints a one-line note after a command. Set
`BYTELOCK_NO_UPDATE_CHECK=1` to turn checks off. Builds made outside git
never check.

Releases come from the **Release** workflow (Actions tab -> Release -> Run
workflow). It attaches the Windows zip and a `build.json` that the update
check reads. While the repository is private, the check can't see releases,
because GitHub hides private downloads from anonymous requests.

## Safety guarantees

- **Wrong key:** unlocking stops with "wrong key, or the file has been damaged
  or changed", and no files are created. ByteLock can't tell a wrong key from
  a damaged file, because it stores nothing that would allow it.
- **Damaged or edited files:** every 64 KiB chunk has its own authentication
  tag, and the header is authenticated with every chunk. A flipped bit,
  a cut-off end, appended data, or reordered chunks are all detected.
- **No partial output:** unlocking decrypts into a hidden temporary folder.
  Results are moved into place only after the very last chunk has
  authenticated. If anything fails, the temporary folder is removed.
- **No silent overwrites:** unlocking refuses to replace existing files or
  folders unless you turn on overwrite. Locking picks a free name such as
  `notes.txt (2).blk` instead of replacing an existing `.blk`.
- **Locking is checked before it counts:** the `.blk` is written to a
  temporary file, flushed to disk, read back and fully decrypted. Only then
  is it renamed into place, and only then are the originals deleted, if you
  asked for that.

## File names on Windows and Linux

Linux allows file names that Windows doesn't: names containing
`\ : * ? " < > |`, names ending in a dot or space, device names like `CON`,
and two names in one folder that differ only in case (`Notes` and `notes`).

- **Locking on Linux** works with all of them. ByteLock lists the ones that
  won't unlock on Windows, so you know before you move the file.
- **Unlocking on Linux and macOS** recreates them exactly.
- **Unlocking on Windows** stops with "can't decrypt on this system" and names
  the file, before writing anything. Windows also refuses those names when
  locking.

Names that could escape the output folder (`..`, absolute paths, `/` inside
a name, control characters) are refused everywhere.

## What ByteLock doesn't do

- **Deleting originals isn't a secure wipe.** It's a normal delete. On SSDs and
  most modern file systems no tool can reliably shred a file, so recovery
  software may still find the old contents. If that matters, use full-disk
  encryption as well.
- It can't protect a key typed on a compromised computer (keyloggers,
  malware).
- At Min and Standard the `.blk` size is close to the originals' total size.
- Timestamps, permissions, symbolic links and junctions aren't stored. Links
  inside folders are skipped and listed.
- Decrypted data passes through memory. ByteLock wipes its own copies of the
  key and buffers when done, but can't control copies the OS or the GUI
  toolkit make.

## File format

New files use **header format 2**:

```
"BYTELOCK" | format 2 | meta nonce 24 | meta len u32 | sealed metadata
| contents: XChaCha20-Poly1305 STREAM (aead crate, BE32), 64 KiB chunks,
  16-byte tag each, whole header as associated data
```

The metadata is a list of `tag len value` fields: encryption method version,
Argon2id settings, salt, stream nonce, level, flags, hint, and the build that
made the file (commit and commit time). It's padded to at least 256 bytes so
short hints don't show in the size, then sealed with XChaCha20-Poly1305 under
a fixed key derived from a public string. Fields with the high tag bit set are
required: a build that doesn't know one asks for an update. Others are
skipped, so later builds can add information that older builds read past.
See `crates/bytelock-core/src/header.rs` for the byte-level layout.

Header format 1 (first build only) has the same fields in plain text and no
build stamp. ByteLock still reads it.

The decrypted contents are a list of entries: `0x01 path` for a folder,
`0x02 path size bytes` for a file, then `0x00` and zero padding. Paths are
relative, `/`-separated UTF-8. Unlocking rejects `..`, absolute paths, drive
letters and names Windows can't create.

The key is `Argon2id(NFC(passphrase), salt, mem, passes, lanes) -> 32 bytes`.
The Argon2 settings are stored in the header, so files keep opening even if
the levels' defaults change later. Headers asking for more than 4 GiB or 64
passes are refused.

## Building and testing

Needs Rust (stable). On Windows, `~/.cargo/bin` must be on `PATH`. On
Linux, building needs no extra system packages: ByteLock loads X11, Wayland,
fontconfig and the graphics drivers when it starts.

```
cargo build --release          # target/release/bytelock(.exe) and bytelock-gui(.exe)
cargo test
cargo run -p icongen           # re-render assets/icon from bytelock.svg
scripts/package.ps1            # Windows: the release zip and build.json, in target/dist
scripts/package-linux.sh       # Linux: the release tarball, in target/dist
```

CI (`.github/workflows/ci.yml`) runs clippy and the tests on Windows and
Linux for every push, builds both packages, starts the desktop app on Linux
under a virtual display and saves screenshots, and uploads everything as
artifacts.

The tests cover round trips for single files, several files and folders
(nested, empty folders, empty files, chunk-boundary sizes, Unicode names),
wrong keys, every header byte and sample ciphertext bytes flipped,
truncation, appended data, swapped chunks, overwrite rules, deleting
originals, padding, malicious paths, cancelling, header formats (a real
format 1 file from the first build, hidden metadata, newer encryption
versions, garbage headers that must not crash), and the CLI end to end.

Layout: `crates/bytelock-core` (library: format, crypto, lock and unlock),
`crates/bytelock` (CLI), `crates/bytelock-gui` (egui desktop app),
`tools/icongen` (icon renderer), `scripts` (packaging).

## Contributing

Pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) covers setup,
where things live, and the rules for crypto and file-format changes (the
short version: never break old files, never invent your own crypto).
Report security problems privately as described in [SECURITY.md](SECURITY.md).
Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

ByteLock is made by **RMS Studios**. Copyright (C) 2026 RMS Studios.

It's free software under the **GNU General Public License, version 3 or any
later version** (`GPL-3.0-or-later`, see [LICENSE](LICENSE)). You can use,
study, share and change it. If you share a modified version, it must stay
open source under the same license.

[NOTICE](NOTICE) adds three terms the GPL allows (section 7):

- **Keep the attribution.** The copyright header at the top of every source
  file, the NOTICE file, and the RMS Studios copyright in the About window and
  `bytelock --version` must stay in every copy and every modified version.
  You can add your own copyright lines next to ours.
- **Mark changes.** Modified versions must say they were changed and must not
  pass themselves off as the original ByteLock.
- **Names.** The license doesn't let anyone use the RMS Studios or ByteLock
  names or the icon to promote a modified version.

New source files need the header too: run `python scripts/add-headers.py`.
A test (`crates/bytelock-core/tests/headers.rs`) fails CI if any file is
missing it.
