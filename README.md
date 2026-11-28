# ByteLock

Encrypt a file, several files, or a whole folder with a key you choose.
Only that key can unlock them again. Without it, the `.blk` file is just
noise.

ByteLock **never stores your key**: not the key, not a hash of it, not a
"check value". If you forget it, nobody can get the files back, ByteLock
included. That's why you can save an optional **hint** with each file.

There is a desktop app (`bytelock-gui`) and a command-line tool (`bytelock`).

## Desktop app

```
cargo run --release -p bytelock-gui
```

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
bytelock info <file.blk>        # hint, level and size, no key needed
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

The hint is stored **in plain text** at the start of the `.blk` file. Anyone
who has the file can read it with `bytelock info` or a text editor. Make it
something that only means something to you. ByteLock refuses a hint that
contains the key itself. The hint can't be changed without breaking the file:
it is authenticated along with everything else.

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

## File format (version 1)

```
"BYTELOCK" | version 1 | level | flags | kdf=Argon2id | mem_kib u32 | passes u32 | lanes u32
| salt 16 | nonce prefix 19 | hint_len u16 | hint (UTF-8)
| XChaCha20-Poly1305 STREAM (aead crate, BE32): 64 KiB chunks, 16-byte tag each,
  whole header as associated data
```

The decrypted contents are a list of entries: `0x01 path` for a folder,
`0x02 path size bytes` for a file, then `0x00` and zero padding. Paths are
relative, `/`-separated UTF-8. Unlocking rejects `..`, absolute paths, drive
letters and names Windows can't create.

The key is `Argon2id(NFC(passphrase), salt, mem, passes, lanes) -> 32 bytes`.
The Argon2 settings are stored in the header, so files keep opening even if
the levels' defaults change later. Headers asking for more than 4 GiB or 64
passes are refused.

## Building and testing

Needs Rust (stable). On Windows, `~/.cargo/bin` must be on `PATH`.

```
cargo build --release          # target/release/bytelock(.exe) and bytelock-gui(.exe)
cargo test --workspace
```

The tests cover round trips for single files, several files and folders
(nested, empty folders, empty files, chunk-boundary sizes, Unicode names),
wrong keys, every header byte and sample ciphertext bytes flipped,
truncation, appended data, swapped chunks, overwrite rules, deleting
originals, padding, malicious paths, cancelling, and the CLI end to end.

Layout: `crates/bytelock-core` (library: format, crypto, lock and unlock),
`crates/bytelock` (CLI), `crates/bytelock-gui` (egui desktop app).

## License

Apache-2.0
