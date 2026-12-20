#!/usr/bin/env python3
"""Packs the Swift package into the one file that gets published.

    pack.py    (run build.sh first; it publishes nothing)

It takes the files git has in swift/, the parts build.sh made, our licence
and everyone else's, and nothing else that happens to be in the folder.
"""

import gzip
import hashlib
import io
import pathlib
import subprocess
import sys
import tarfile
import tomllib

crate = pathlib.Path(__file__).resolve().parent
package = crate / "swift"

LIBRARY = "build/SatkeepMobileFFI.xcframework"
HEADERS = ["module.modulemap", "satkeep_mobileFFI.h"]
MADE = [
    "Sources/SatkeepMobile/Generated/satkeep_mobile.swift",
    "Sources/SatkeepMobile/Resources/savings-addresses.json",
    f"{LIBRARY}/Info.plist",
    *(
        f"{LIBRARY}/{target}/{file}"
        for target in ["ios-arm64", "ios-arm64-simulator", "macos-arm64"]
        for file in ["libsatkeep_mobile.a", *(f"Headers/{header}" for header in HEADERS)]
    ),
]


def contents():
    tracked = subprocess.run(["git", "ls-files", "-z"], cwd=package, check=True, capture_output=True, text=True)
    names = [name for name in tracked.stdout.split("\0") if name and name != ".gitignore"]
    files = {name: package / name for name in names + MADE}
    files["LICENSE"] = crate.parents[1] / "LICENSE"
    for name in ["THIRD-PARTY-NOTICES.txt", "RUST-LIBRARY-NOTICES.html"]:
        files[name] = package / "build" / name
    # Anything in the library that isn't listed: say so, don't leave it out.
    found = {path.relative_to(package).as_posix() for path in (package / LIBRARY).rglob("*") if not path.is_dir()}
    extra = sorted(found - set(files))
    missing = sorted(name for name, path in files.items() if not path.is_file() or path.is_symlink())
    if extra or missing:
        sys.exit(f"::error::can't pack: not expected {extra}, missing or not a plain file {missing}")
    return sorted(files.items())


def main():
    with open(crate / "Cargo.toml", "rb") as file:
        version = tomllib.load(file)["package"]["version"]
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w", format=tarfile.PAX_FORMAT) as archive:
        for name, path in contents():
            data = path.read_bytes()
            entry = tarfile.TarInfo(f"SatkeepMobile/{name}")
            entry.size = len(data)
            archive.addfile(entry, io.BytesIO(data))
            print(f"{len(data):>10}  {name}")
    compressed = gzip.compress(packed.getvalue(), mtime=0)
    output = package / "build" / f"satkeep-mobile-v{version}.tar.gz"
    output.write_bytes(compressed)
    print(f"{output.name}: {len(compressed)} bytes\nSHA-256 {hashlib.sha256(compressed).hexdigest()}")


if __name__ == "__main__":
    main()
