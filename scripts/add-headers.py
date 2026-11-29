# ByteLock - made by RMS Studios.
# Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
# SPDX-License-Identifier: GPL-3.0-or-later
# This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).
"""Adds the ByteLock copyright header to every source and config file that
doesn't have it yet. Safe to run again: files that already have it are left
alone. The test crates/bytelock-core/tests/headers.rs checks the result.

    python scripts/add-headers.py
"""
import subprocess
from pathlib import Path

LINES = [
    "ByteLock - made by RMS Studios.",
    "Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>",
    "SPDX-License-Identifier: GPL-3.0-or-later",
    "This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).",
]
MARK = "made by RMS Studios"

# Comment style per extension (same table as tests/headers.rs).
STYLES = {
    ".rs": "//",
    ".json": "//",  # VS Code reads its .json files as JSON with comments
    ".toml": "#",
    ".yml": "#",
    ".yaml": "#",
    ".ps1": "#",
    ".py": "#",
    ".sh": "#",
    ".desktop": "#",
    ".gitignore": "#",
    ".svg": "xml",
    ".md": "xml",
}
SKIP = {"Cargo.lock", "LICENSE", "NOTICE"}


def header(style: str) -> str:
    if style == "xml":
        return "<!--\n" + "\n".join("  " + l for l in LINES) + "\n-->\n"
    return "".join(f"{style} {l}\n" for l in LINES)


def style_of(path: Path):
    if path.name in SKIP:
        return None
    if path.name in (".gitignore", ".editorconfig"):
        return "#"
    return STYLES.get(path.suffix.lower())


def add(path: Path, style: str) -> bool:
    text = path.read_text(encoding="utf-8")
    if MARK in "\n".join(text.splitlines()[:8]):
        return False
    h = header(style)
    if text.startswith("#!"):
        # Scripts: the shebang line has to stay first.
        end = text.index("\n") + 1
        text = text[:end] + h + "\n" + text[end:]
    elif text.startswith("---\n"):
        # Markdown with YAML front matter (issue templates): the front matter
        # has to stay first, so the header goes right after it.
        end = text.index("\n---\n", 4) + 5
        text = text[:end] + "\n" + h + text[end:]
    else:
        text = h + ("\n" if style != "xml" else "") + text
    path.write_text(text, encoding="utf-8", newline="\n")
    return True


def main():
    root = Path(__file__).resolve().parent.parent
    files = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard"],
        cwd=root, capture_output=True, text=True, check=True,
    ).stdout.split()
    changed = 0
    for f in sorted(set(files)):
        p = root / f
        style = style_of(p)
        if style and p.is_file() and add(p, style):
            print("added:", f)
            changed += 1
    print(f"{changed} file(s) updated")


if __name__ == "__main__":
    main()
