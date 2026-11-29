#!/bin/sh
# ByteLock - made by RMS Studios.
# Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
# SPDX-License-Identifier: GPL-3.0-or-later
# This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

# Installs ByteLock for the current user (no root needed):
#   bytelock, bytelock-gui  -> ~/.local/bin
#   app menu entry + icon   -> ~/.local/share
#
#   ./install.sh             install or update
#   ./install.sh --uninstall remove it again
set -eu

here=$(cd "$(dirname "$0")" && pwd)
bin="${XDG_BIN_HOME:-$HOME/.local/bin}"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
apps="$data/applications"
icons="$data/icons/hicolor/256x256/apps"

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$bin/bytelock" "$bin/bytelock-gui" "$apps/bytelock.desktop" "$icons/bytelock.png"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" || true
    echo "ByteLock removed. Your .blk files are untouched."
    exit 0
fi

mkdir -p "$bin" "$apps" "$icons"
install -m 755 "$here/bytelock" "$here/bytelock-gui" "$bin/"
install -m 644 "$here/bytelock.png" "$icons/bytelock.png"
# Point the menu entry at the installed binary, wherever $bin is.
sed "s|^Exec=.*|Exec=\"$bin/bytelock-gui\" %F|" "$here/bytelock.desktop" > "$apps/bytelock.desktop"
chmod 644 "$apps/bytelock.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" || true

echo "ByteLock installed:"
echo "  $bin/bytelock       (command line)"
echo "  $bin/bytelock-gui   (desktop app, also in your app menu)"
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "note: $bin isn't on your PATH; add it to run 'bytelock' from a terminal." ;;
esac
