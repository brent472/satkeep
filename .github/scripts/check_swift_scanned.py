#!/usr/bin/env python3
"""Fails unless CodeQL read every Swift file in a folder.

    check_swift_scanned.py DATABASE SOURCES

DATABASE is the finished CodeQL database for Swift; SOURCES is a folder,
relative to the repo's top (where this runs). CodeQL keeps a copy of every
file it read in the database's src.zip, under the file's full path. A scan
that read none of our Swift would otherwise pass with no alerts.
"""

import pathlib
import sys
import zipfile


def unscanned(database, sources):
    """The Swift files under SOURCES that aren't in DATABASE's src.zip."""
    wanted = sorted(p.as_posix() for p in pathlib.Path(sources).rglob("*.swift"))
    if not wanted:
        raise ValueError(f"no Swift files in {sources}")
    with zipfile.ZipFile(pathlib.Path(database, "src.zip")) as archive:
        read = archive.namelist()
    return wanted, [w for w in wanted if not any(name.endswith("/" + w) for name in read)]


def main(database, sources):
    try:
        wanted, missing = unscanned(database, sources)
    except (OSError, ValueError, zipfile.BadZipFile) as error:
        print(f"couldn't check the Swift scan: {error}", file=sys.stderr)
        return 1
    for path in missing:
        print(f"not scanned: {path}", file=sys.stderr)
    if missing:
        return 1
    print(f"all {len(wanted)} Swift files were scanned")
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1], sys.argv[2]))
