<!--
  ByteLock - made by RMS Studios.
  Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
  SPDX-License-Identifier: GPL-3.0-or-later
  This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).
-->
## What this changes

<!-- What and why. Link an issue if there is one. -->

## Before / after

<!-- For app changes: a screenshot (`bytelock-gui --screenshot out.png ...`). -->

## Checklist

See [CONTRIBUTING.md](../CONTRIBUTING.md), especially the rules for crypto and the file format.

- [ ] `cargo test` passes
- [ ] `cargo clippy --all-targets -- -D warnings` is clean and `cargo fmt --all` has been run
- [ ] New files have the copyright header (`python scripts/add-headers.py`)
- [ ] Format changes: old files still open (the v1 fixture test), new fields are documented in `header.rs`
- [ ] A new encryption method gets a new version number in `METHODS`; old methods stay
