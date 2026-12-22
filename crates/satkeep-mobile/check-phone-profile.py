#!/usr/bin/env python3
"""Fails unless the phone library was compiled with the agreed settings.

    check-phone-profile.py METADATA TARGET... < LOG

LOG is what `cargo rustc --profile phone -v` printed while building the
library from clean for each TARGET (build.sh cleans first). METADATA is
`cargo metadata --format-version 1` for the workspace: it says which package
each compiled source file belongs to, and who makes it. The check reads the
`rustc` command cargo ran for each crate, so it sees the settings that were
really used, not what Cargo.toml seems to say.

The rule (README.md, "Overflow checks and constant time"):
- Every RustCrypto crate in the library, plus subtle, is built with Cargo's
  release defaults, as its authors build and test it: optimized, with overflow
  checks and debug assertions off. They're listed in RELEASE_DEFAULTS below,
  and in the `phone` profile in the workspace's Cargo.toml.
- Our own crates and every other crate keep overflow checks.

It fails if a crate breaks the rule, if a RustCrypto crate is compiled that
isn't on the list, if a crate on the list or one of ours wasn't compiled for a
TARGET (its settings can't be checked, or the list is out of date), or if a
compiled file belongs to no package it knows. Colour codes in LOG are ignored.
Before reading LOG, it runs itself on made-up logs, each breaking one rule, and
fails if any of them passes.
"""

import json
import os
import re
import shlex
import sys

# By package name, as in Cargo.toml. Each is compiled for the phone.
RELEASE_DEFAULTS = (
    "aead",
    "aes",
    "base16ct",
    "block-buffer",
    "block-padding",
    "cbc",
    "chacha20",
    "chacha20poly1305",
    "cipher",
    "cmov",
    "const-oid",
    "cpubits",
    "cpufeatures",
    "crypto-bigint",
    "crypto-common",
    "ctutils",
    "der",
    "digest",
    "elliptic-curve",
    "hkdf",
    "hmac",
    "hybrid-array",
    "inout",
    "p256",
    "poly1305",
    "primefield",
    "primeorder",
    "sec1",
    "sha2",
    "subtle",
    "universal-hash",
    "wnaf",
    "zeroize",
)
OURS = ("satkeep-mobile", "satkeep-savings", "satkeep-backup", "satkeep-satochip")

ON = {"on", "yes", "y", "true"}
OFF = {"off", "no", "n", "false"}


def switch(value):
    if value in ON:
        return True
    if value in OFF:
        return False
    raise ValueError(f"not a yes or no: {value!r}")


def normal(path):
    return path.strip("'\"").replace("\\", "/").lower()


def packages(metadata):
    """Each package's folder, with its name and whether RustCrypto makes it."""
    out = []
    for package in metadata["packages"]:
        repository = package.get("repository") or ""
        rustcrypto = bool(re.search(r"github\.com/rustcrypto/", repository, re.I)) or any(
            "rustcrypto" in author.lower() for author in package.get("authors") or []
        )
        folder = normal(os.path.dirname(normal(package["manifest_path"]))) + "/"
        out.append((folder, package["name"], rustcrypto))
    # The deepest folder first, so a package inside another's folder is found.
    return sorted(out, key=lambda p: -len(p[0]))


# Terminal colour codes, which cargo adds when CARGO_TERM_COLOR=always.
COLOUR = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")


def compiled(log):
    """(crate, source file, target, settings) for each crate cargo ran rustc for."""
    for line in COLOUR.sub("", log).splitlines():
        if "Running `" not in line or "--crate-name" not in line:
            continue
        command = line.split("Running `", 1)[1].rsplit("`", 1)[0]
        words = shlex.split(command, posix=False)
        crate = words[words.index("--crate-name") + 1]
        # Build scripts and proc macros run on the build machine, not the phone.
        if crate.startswith("build_script_") or "--target" not in words:
            continue
        target = words[words.index("--target") + 1]
        source = next((w for w in words if normal(w).endswith(".rs")), None)
        codegen = {}
        for i, word in enumerate(words):
            if word == "-C" and i + 1 < len(words):
                option = words[i + 1]
            elif word.startswith("-C") and len(word) > 2:
                option = word[2:]
            else:
                continue
            name, _, value = option.partition("=")
            codegen[name] = value
        # rustc's defaults: debug assertions follow opt-level 0, and overflow
        # checks follow debug assertions.
        opt_level = codegen.get("opt-level", "0")
        debug_assertions = switch(codegen["debug-assertions"]) if "debug-assertions" in codegen else opt_level == "0"
        overflow_checks = switch(codegen["overflow-checks"]) if "overflow-checks" in codegen else debug_assertions
        yield crate, source, target, {
            "opt-level": opt_level,
            "debug-assertions": debug_assertions,
            "overflow-checks": overflow_checks,
        }


def absolute(source, root):
    """cargo gives our own crates' files relative to the workspace."""
    source = normal(source)
    if source.startswith("/") or re.match(r"[a-z]:/", source):
        return source
    return normal(root).rstrip("/") + "/" + source


def problems(log, metadata, targets):
    known = packages(metadata)
    root = metadata.get("workspace_root", "")
    seen = set()
    out = []
    for crate, source, target, settings in compiled(log):
        match = next((p for p in known if source and absolute(source, root).startswith(p[0])), None)
        if match is None:
            out.append(f"{crate} for {target}: {source} is in no package cargo metadata knows")
            continue
        _, name, rustcrypto = match
        seen.add((name, target))
        if name in RELEASE_DEFAULTS:
            if settings["opt-level"] == "0":
                out.append(f"{name} for {target}: not optimized (opt-level 0)")
            for option in ("overflow-checks", "debug-assertions"):
                if settings[option]:
                    out.append(f"{name} for {target}: {option} is on; it must have Cargo's release defaults")
        elif rustcrypto:
            out.append(f"{name} for {target}: a RustCrypto crate that isn't in RELEASE_DEFAULTS or the phone profile")
        elif not settings["overflow-checks"]:
            out.append(f"{name} for {target}: overflow-checks is off; only the listed crates may turn it off")
    for target in targets:
        for name in RELEASE_DEFAULTS + OURS:
            if (name, target) not in seen:
                out.append(
                    f"{name} for {target}: not compiled in this build, so its settings can't be checked "
                    "(build from clean, or take it off the list if the library no longer uses it)"
                )
    return out


# Made-up metadata and logs, as cargo prints them, for the self-checks.
def source_of(name):
    if name in OURS:
        return f"crates/{name}/src/lib.rs"
    return f"/reg/{name}-1.0.0/src/lib.rs"


def made_up_package(name, repository=None, authors=()):
    folder = f"/repo/crates/{name}" if name in OURS else f"/reg/{name}-1.0.0"
    return {"name": name, "manifest_path": f"{folder}/Cargo.toml", "repository": repository, "authors": list(authors)}


def made_up_metadata(extra=()):
    packages = [
        made_up_package(name, "https://github.com/RustCrypto/x", ["RustCrypto Developers"])
        for name in RELEASE_DEFAULTS
        if name != "subtle"
    ]
    packages.append(made_up_package("subtle", "https://github.com/dalek-cryptography/subtle", ["Isis Lovecruft"]))
    packages += [made_up_package(name) for name in OURS]
    packages.append(made_up_package("bitcoin", "https://github.com/rust-bitcoin/rust-bitcoin", ["Andrew Poelstra"]))
    return {"packages": packages + list(extra), "workspace_root": "/repo"}


def made_up(target, name, flags, source=None):
    crate = name.replace("-", "_")
    return (
        f"     Running `/x/rustc --crate-name {crate} --edition=2021 '{source or source_of(name)}' "
        f"--crate-type lib -C opt-level=3 {flags} --target {target} -L 'dependency=/x'`"
    )


def log_with(target="aarch64-apple-ios", extra=(), **changes):
    lines = [
        "   Compiling crypto-bigint v0.7.12",
        "     Running `/x/rustc --crate-name build_script_build /reg/x/build.rs -C overflow-checks=on`",
    ]
    flags = {name: ("-C overflow-checks=on" if name in OURS else "-C codegen-units=1") for name in RELEASE_DEFAULTS + OURS}
    flags["bitcoin"] = "-C overflow-checks=on"
    for name, change in changes.items():
        flags[name.replace("_", "-")] = change
    for name, f in flags.items():
        if f is not None:
            lines.append(made_up(target, name, f))
    lines += [made_up(target, *e) for e in extra]
    return "\n".join(lines)


def coloured(log):
    """As cargo prints it with CARGO_TERM_COLOR=always."""
    return re.sub(r"^(\s*)(Running|Compiling)", "\\1\x1b[1m\x1b[32m\\2\x1b[0m", log, flags=re.M)


IOS = ["aarch64-apple-ios"]
BOTH = ["aarch64-apple-ios", "aarch64-apple-ios-sim"]
NEW_RUSTCRYPTO = made_up_package("blake9", "https://github.com/RustCrypto/hashes")
NEW_BY_AUTHOR = made_up_package("pbkdf9", None, ["The RustCrypto Project Developers"])
WINDOWS = {"name": "winpkg", "manifest_path": "C:\\Reg\\WinPkg-1.0.0\\Cargo.toml", "repository": None, "authors": []}

SELF_TESTS = [
    # (what it shows, log, metadata, targets, should it pass)
    ("the agreed settings pass", log_with(), made_up_metadata(), IOS, True),
    ("every target is checked", log_with() + "\n" + log_with(BOTH[1]), made_up_metadata(), BOTH, True),
    ("a log in colour passes", coloured(log_with()), made_up_metadata(), IOS, True),
    ("a log in colour is still read: crypto-bigint with overflow checks",
     coloured(log_with(crypto_bigint="-C overflow-checks=on")), made_up_metadata(), IOS, False),
    ("Windows paths match, whatever their case and slashes",
     log_with(extra=[("winpkg", "-C overflow-checks=on", "c:/reg/winpkg-1.0.0/src/lib.rs")]), made_up_metadata([WINDOWS]), IOS, True),
    ("crypto-bigint with overflow checks", log_with(crypto_bigint="-C overflow-checks=on"), made_up_metadata(), IOS, False),
    ("p256 with them in rustc's short form", log_with(p256="-Coverflow-checks=yes"), made_up_metadata(), IOS, False),
    ("ctutils with debug assertions (and so overflow checks)", log_with(ctutils="-C debug-assertions=on"), made_up_metadata(), IOS, False),
    ("chacha20poly1305 with debug assertions, overflow checks off",
     log_with(chacha20poly1305="-C debug-assertions=on -C overflow-checks=off"), made_up_metadata(), IOS, False),
    ("primefield not optimized", log_with(primefield="-C opt-level=0"), made_up_metadata(), IOS, False),
    ("subtle not compiled (an earlier build's copy)", log_with(subtle=None), made_up_metadata(), IOS, False),
    ("hkdf compiled only for another target", log_with() + "\n" + log_with(BOTH[1], hkdf=None), made_up_metadata(), BOTH, False),
    ("two copies of crypto-bigint, one with overflow checks",
     log_with(extra=[("crypto-bigint", "-C overflow-checks=on")]), made_up_metadata(), IOS, False),
    ("a new RustCrypto crate, not on the list", log_with(extra=[("blake9", "-C overflow-checks=on")]), made_up_metadata([NEW_RUSTCRYPTO]), IOS, False),
    ("a new one, not on the list, with overflow checks off", log_with(extra=[("blake9", "")]), made_up_metadata([NEW_RUSTCRYPTO]), IOS, False),
    ("a new one known only by its authors", log_with(extra=[("pbkdf9", "-C overflow-checks=on")]), made_up_metadata([NEW_BY_AUTHOR]), IOS, False),
    ("another crate without overflow checks", log_with(bitcoin="-C codegen-units=1"), made_up_metadata(), IOS, False),
    ("our crate without overflow checks", log_with(satkeep_mobile="-C codegen-units=1"), made_up_metadata(), IOS, False),
    ("our crate with them turned off", log_with(satkeep_backup="-C overflow-checks=off"), made_up_metadata(), IOS, False),
    ("our crate not compiled", log_with(satkeep_savings=None), made_up_metadata(), IOS, False),
    ("a file in no known package", log_with(extra=[("mystery", "-C overflow-checks=on", "/elsewhere/mystery/src/lib.rs")]), made_up_metadata(), IOS, False),
    ("an empty log", "", made_up_metadata(), IOS, False),
]


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    metadata_file, targets = sys.argv[1], sys.argv[2:]
    wrong = [name for name, log, metadata, ts, should_pass in SELF_TESTS if (not problems(log, metadata, ts)) != should_pass]
    for name in wrong:
        print(f"::error::check-phone-profile.py's own check gave the wrong answer: {name}")
    if wrong:
        return 1
    print(f"check-phone-profile.py: its own {len(SELF_TESTS)} checks pass")

    with open(metadata_file, encoding="utf-8") as f:
        metadata = json.load(f)
    found = problems(sys.stdin.read(), metadata, targets)
    for line in found:
        print(f"::error::{line}")
    if found:
        return 1
    print(
        f"Phone build, for {', '.join(targets)}: {len(RELEASE_DEFAULTS)} crates (the RustCrypto ones and subtle) with "
        "Cargo's release defaults, optimized with no overflow checks or debug assertions; ours and every other crate "
        "with overflow checks; no RustCrypto crate off the list"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
