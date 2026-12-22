#!/usr/bin/env python3
"""Fails if what satkeep-mobile offers differs from the agreed list, calls.txt.

    check-calls.py GENERATED_SWIFT [LIBRARY ...]

The list is agreed in the app's design note before any code. This reads the
Swift that UniFFI generated (every call, with what goes in and comes out) and,
for each built library, the functions UniFFI put in it, so a call can't be in
the library without being in the list.

UniFFI's own helpers, for memory, versions and its type conversions, are left
out: they carry nothing about a wallet. Anything else this doesn't recognise
is kept, so it shows up as a difference.
"""

import pathlib
import re
import sys


def closing_brace(source, inside):
    """Where the brace opened just before `inside` closes, in Swift with no
    comments. A class's calls have braces at the start of a line."""
    depth = 1
    for token in re.compile(r"\"(?:\\.|[^\"\\\n])*\"|[{}]").finditer(source, inside):
        depth += {"{": 1, "}": -1}.get(token[0], 0)
        if depth == 0:
            return token.start()
    raise ValueError("a brace that never closes")


def swift_calls(source):
    # Comments could hold anything; the declarations are what counts.
    source = re.sub(r"/\*.*?\*/", "", source, flags=re.S)
    source = re.sub(r"//[^\n]*", "", source)
    found = []
    # Top-level only: UniFFI writes those at the start of a line. Internal
    # ones are the phone key's and the card's, which internal-calls.py made
    # internal: they're listed with "internal" in front.
    pattern = r"^(?:@\w+(?:\([^)]*\))? +)*(public|open|internal)\s+(?:final\s+)?(\w+) +(\w+)([^{]*)\{"
    for match in re.finditer(pattern, source, flags=re.M):
        access, kind, name, rest = match.groups()
        internal = "internal " if access == "internal" else ""
        if name.startswith("FfiConverter") or name == "uniffiEnsureSatkeepMobileInitialized":
            continue
        # The matching closing brace is the next one at the start of a line.
        body = source[match.end() : source.index("\n}", match.end())]
        if kind == "func":
            rest = re.sub(r"\)\s*(throws)?\s*->\s*", lambda m: f") {m[1]} -> " if m[1] else ") -> ", rest)
            found.append(f"{internal}func {name}{' '.join(rest.split())}")
        elif kind == "struct":
            fields = re.findall(r"^ +public (?:var|let) (\w+: [^\n{=]+)$", body, flags=re.M)
            found.append(f"{internal}struct {name} {{ {', '.join(f.strip() for f in fields)} }}")
        elif kind == "enum":
            cases = re.findall(r"^    case (\w+(?:\([^)]*\))?)", body, flags=re.M)
            cases = [" ".join(c.split()).replace("( ", "(").replace(" )", ")") for c in cases]
            found.append(f"{internal}enum {name} {{ {', '.join(cases)} }}")
        elif kind in ("protocol", "class"):
            # What Swift can make and Rust calls. Its own calls count too.
            body = source[match.end() : closing_brace(source, match.end())]
            calls = re.findall(r"^ *(?:(?:public|open|internal|static|class) )*func (\w+[^\n{]*)", body, flags=re.M)
            calls = [" ".join(re.sub(r"\)\s*throws\s*->", ") throws ->", c).split()) for c in calls if not c.startswith("uniffi")]
            found.append(f"{internal}{kind} {name}{' '.join(rest.split())} {{ {', '.join(calls)} }}")
        else:
            found.append(f"{internal}{kind} {name}{' '.join(rest.split())}")
    return found


def library_calls(library):
    # Read straight from the file, where every symbol's name ends in a zero
    # byte. Apple's nm can't be used: Rust's own compiler_builtins is in there
    # as LLVM bitcode, and Xcode's LLVM is older than Rust's, so nm fails with
    # "Unknown attribute kind". A library this can't read has no names in it,
    # so both agreed calls are missing and the check fails.
    # _fn_ is UniFFI's name for anything it offers: functions, methods,
    # constructors. From any crate, not just this one.
    contents = pathlib.Path(library).read_bytes()
    names = set(re.findall(rb"(?<=\0)_?(uniffi_\w+?_fn_\w+)(?=\0)", contents))
    return [f"symbol {name.decode()}" for name in sorted(names)]


def main():
    swift, *libraries = sys.argv[1:]
    listed = pathlib.Path(__file__).with_name("calls.txt").read_text(encoding="utf-8").splitlines()
    listed_swift = [line for line in listed if not line.startswith("symbol ")]
    listed_symbols = [line for line in listed if line.startswith("symbol ")]
    checks = [(swift, listed_swift, swift_calls(pathlib.Path(swift).read_text(encoding="utf-8")))]
    checks += [(library, listed_symbols, library_calls(library)) for library in libraries]

    failed = False
    for where, expected, found in checks:
        if sorted(expected) == sorted(found):
            print(f"{where}: exactly the {len(expected)} agreed entries")
            continue
        failed = True
        print(f"::error::{where} differs from calls.txt")
        for line in sorted(set(found) - set(expected)):
            print(f"  not agreed: {line}")
        for line in sorted(set(expected) - set(found)):
            print(f"  missing:    {line}")
    sys.exit(failed)


if __name__ == "__main__":
    main()
