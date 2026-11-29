<!--
  ByteLock - made by RMS Studios.
  Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
  SPDX-License-Identifier: GPL-3.0-or-later
  This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).
-->
# Security Policy

ByteLock encrypts people's files, so security problems are the most
important bugs it can have.

## What counts

- Anything that lets someone read locked contents (file names included)
  without the key, or check key guesses faster than running Argon2id with the
  file's settings.
- Anything that lets someone change a locked file's contents or header
  without unlocking failing.
- Unlocking writing outside the chosen folder (path traversal), overwriting
  files without the overwrite option, or leaving decrypted data behind after
  a failure.
- Crashes, hangs or huge memory use caused by a crafted `.blk` file.
- Locking that loses data: originals deleted before the locked file was
  verified, or a locked file that can't be opened with the right key.
- Weak randomness for salts and nonces.

## Not vulnerabilities (by design)

- **The hint is readable without the key.** The header metadata is sealed
  under a key built into every copy of ByteLock so any build can show the
  hint. It keeps the hint out of text editors, not away from people who
  have ByteLock. See the README.
- A forgotten key can't be recovered. There is no back door.
- Weak keys can be guessed. ByteLock warns about them but lets you choose.
- "Delete the originals" is a normal delete, not a secure wipe, and the README
  says so.
- Attacks that need control of your computer while you type the key
  (keyloggers, malware).

## Reporting a vulnerability

Please **don't open a public issue**. Report it privately through GitHub:
the repository's **Security** tab → **Report a vulnerability**.

Include:

- the ByteLock build you tested (`bytelock --version`)
- steps to reproduce, and a crafted file that triggers it if you have one
  (never one holding real data)
- what happens, and what an attacker gains

We'll acknowledge the report, keep you posted while we fix it, and credit you
when the fix ships unless you'd rather we didn't.

## Supported versions

Fixes go into `master` and ship in the next release. There are no separate
release branches yet. The apps' update check tells users when a new build is
out.
