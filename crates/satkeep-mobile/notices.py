#!/usr/bin/env python3
"""Writes the licence notices that travel with the published library.

    notices.py FOLDER TARGET ...    (build.sh runs it)

FOLDER gets THIRD-PARTY-NOTICES.txt, with every outside crate in the library
for those targets, its licence and the licence files it came with, and
RUST-LIBRARY-NOTICES.html, Rust's own notice for its standard library. The
first file also has Satochip's notice for the code we ported from them. It
stops if it can't find a crate's text, so a new crate can't go out without.
"""

import json
import pathlib
import re
import shutil
import subprocess
import sys

crate = pathlib.Path(__file__).resolve().parent

# Crates that came without a licence file: the text, and where it's from.
# By exact version, so that a new one is looked up again.
BDK = ("bdk-MIT.txt", "LICENSE-MIT in github.com/bitcoindevkit/bdk, at the commit the crate was made from")
UNIFFI = ("uniffi-MPL-2.0.txt", "LICENSE in github.com/mozilla/uniffi-rs, at the commit the crate was made from")
MITNFA = ("MITNFA.txt", "SPDX's standard text: the crate, by Martin Habovstiak, names the licence but has no text of it")
WITHOUT_A_FILE = {
    "bdk_chain 0.23.4": BDK,
    "bdk_core 0.6.4": BDK,
    "hex_lit 0.1.1": MITNFA,
    "uniffi 0.33.0": UNIFFI,
    "uniffi_core 0.33.0": UNIFFI,
    "uniffi_pipeline 0.33.0": UNIFFI,
}

# Also in folders inside a crate, such as secp256k1-sys' own copy of libsecp256k1.
LICENCE_FILE = re.compile(r"((un)?licen[cs]e|copying|copyright|notice|authors|patents)([-_.].*)?", re.I)

# Our own files with code ported from Satochip's pysatochip. Each starts with
# the notice they asked for (satkeep-satochip's README and tests/licence.rs).
PORTED = ["channel.rs", "response.rs", "lib.rs"]

INTRO = """\
Licence notices for satkeep-mobile
==================================

Satkeep's own code is under the MIT licence, in the file LICENSE. Part of it,
which talks to the Satkeep card, was ported from Satochip's code:

{ported}

The MIT licence's words, in the file LICENSE, apply to that part too.

The library also contains the crates (Rust packages) listed here, each under
its own licence. None of them was changed. The texts are below the list.

Where a crate offers a choice ("OR"), all the texts it came with are here.
CC0-1.0 asks for no notice; those crates are listed all the same.

Each crate's source is at its address in the list. For UniFFI, which is under
the MPL-2.0, that's also where to get the source the licence speaks of. The
Swift file in Sources/SatkeepMobile/Generated was written by UniFFI's own
generator, from UniFFI's templates.

The library also contains Rust's standard library. Its notices are in
RUST-LIBRARY-NOTICES.html, as Rust ships them.
"""


def run(*command):
    return subprocess.run(command, cwd=crate, check=True, capture_output=True, text=True, encoding="utf-8").stdout


def ported_notice():
    """Satochip's notice, from the ported files themselves."""
    files = [crate.parent / "satkeep-satochip/src" / name for name in PORTED]
    found = {path.read_text(encoding="utf-8").splitlines()[0] for path in files}
    if len(found) != 1 or not (line := found.pop()).startswith("// Portions ported from pysatochip"):
        sys.exit("::error::the files ported from pysatochip don't all start with Satochip's notice")
    return line.removeprefix("// ")


def crates_in_the_library(targets):
    """The outside crates that are compiled in, by "name version"."""
    tree = ["cargo", "tree", "--locked", "-p", "satkeep-mobile", "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}"]
    lines = [line for target in targets for line in run(*tree, "--target", target).splitlines()]
    names = {" ".join(line.split()[:2]).replace(" v", " ") for line in lines}
    packages = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]
    found = {f"{p['name']} {p['version']}": p for p in packages}
    return {name: found[name] for name in sorted(names) if found[name]["source"]}


def texts(name, package):
    """This crate's licence texts, each with where it's from."""
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(path for path in folder.rglob("*") if path.is_file() and LICENCE_FILE.fullmatch(path.name))
    if files:
        return [(path.read_text(encoding="utf-8"), path.relative_to(folder).as_posix()) for path in files]
    if name in WITHOUT_A_FILE:
        file, source = WITHOUT_A_FILE[name]
        return [((crate / "licences" / file).read_text(encoding="utf-8"), source)]
    if package["license"] == "CC0-1.0":
        return []
    sys.exit(f"::error::{name} ({package['license']}) has no licence file: add its text to notices.py")


def main():
    folder, *targets = sys.argv[1:]
    folder = pathlib.Path(folder)
    crates = crates_in_the_library(targets)
    listed, notices = [], {}
    for name, package in crates.items():
        listed.append(f"{name}\n    {package['license']}\n    https://crates.io/crates/{name.replace(' ', '/')}")
        for text, source in texts(name, package):
            # The same words, however they're wrapped, are printed once.
            notices.setdefault(" ".join(text.split()), (text.strip("\n"), []))[1].append(f"{name}: {source}")
    sections = [f"{'-' * 78}\n" + "\n".join(users) + f"\n{'-' * 78}\n\n{text}\n" for text, users in notices.values()]
    page = "\n".join([INTRO.format(ported=ported_notice()), "\n\n".join(listed) + "\n", *sections])
    (folder / "THIRD-PARTY-NOTICES.txt").write_text(page, encoding="utf-8", newline="\n")
    rust = pathlib.Path(run("rustc", "--print", "sysroot").strip(), "share/doc/rust/COPYRIGHT-library.html")
    shutil.copyfile(rust, folder / "RUST-LIBRARY-NOTICES.html")
    print(f"Licence notices: {len(crates)} crates, {len(notices)} different texts, and Rust's own")


if __name__ == "__main__":
    main()
