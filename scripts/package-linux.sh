#!/usr/bin/env bash
# ByteLock - made by RMS Studios.
# Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
# SPDX-License-Identifier: GPL-3.0-or-later
# This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

# Builds the Linux release package of ByteLock, named after the commit it was
# built from. The Linux counterpart of scripts/package.ps1.
#
#   scripts/package-linux.sh [out-dir]      (default target/dist; NO_BUILD=1 skips cargo)
#
# Produces, in out-dir:
#   ByteLock-<short>-linux-x64/          bytelock, bytelock-gui, install.sh, the .desktop entry, icon, docs
#   ByteLock-<short>-linux-x64.tar.gz    the same, packed
#
# Used by .github/workflows/release.yml (which builds on an older Ubuntu so the
# binaries run on older distributions too).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
export BYTELOCK_NO_UPDATE_CHECK=1

commit="${GITHUB_SHA:-$(git rev-parse HEAD)}"
short="${commit:0:7}"
commit_time="$(git log -1 --format=%ct "$commit")"
name="ByteLock-$short-linux-x64"
out="${1:-target/dist}"

if [ "${NO_BUILD:-}" != "1" ]; then
    BYTELOCK_COMMIT="$commit" BYTELOCK_COMMIT_TIME="$commit_time" \
        cargo build --release -p bytelock -p bytelock-gui
fi
stamp="$(target/release/bytelock -V)"
case "$stamp" in
    *"$commit"*) ;;
    *) echo "the built bytelock says '$stamp', not commit $commit; rebuild without NO_BUILD" >&2; exit 1 ;;
esac

dir="$out/$name"
rm -rf "$dir"
mkdir -p "$dir"
install -m 755 target/release/bytelock target/release/bytelock-gui packaging/linux/install.sh "$dir/"
install -m 644 packaging/linux/bytelock.desktop LICENSE NOTICE README.md "$dir/"
install -m 644 assets/icon/bytelock-256.png "$dir/bytelock.png"

tar -C "$out" -czf "$out/$name.tar.gz" "$name"
echo "packaged $name"
echo "  $out/$name.tar.gz"

if [ -n "${GITHUB_OUTPUT:-}" ]; then
    echo "tar=$out/$name.tar.gz" >> "$GITHUB_OUTPUT"
fi
