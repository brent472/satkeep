#!/usr/bin/env python3
"""Makes the phone key's generated Swift internal to the package.

    internal-phone-key.py GENERATED_SWIFT

UniFFI makes everything it generates public, and has no setting for that. The
phone key's calls take or give the locked key and the chip's answer `Z`, so
only the package's own SatkeepPhoneKey may call them: never the app's bridge
(private app repo, docs/app-phone-key.md, "`Z`, the one secret in Swift").

This changes `public` to `internal` on exactly those declarations, and fails
unless it found every one of them exactly once, so a new UniFFI can't leave
one public without anyone noticing. check-calls.py then checks the result
against calls.txt, and check-phone-key.py checks the built package.
"""

import pathlib
import re
import sys

CALLS = ["checkPhoneKey", "lockedKeyHeader", "sealNewPhoneKey"]
TYPES = ["LockedKeyHeader", "NewPhoneKey", "PhoneKeyInfo", "PhoneKeyRefusal"]


def names():
    for name in TYPES:
        yield name
        yield f"FfiConverterType{name}"
        yield f"FfiConverterType{name}_lift"
        yield f"FfiConverterType{name}_lower"
    yield from CALLS


def make_internal(source):
    for name in names():
        # At the start of a line, maybe after attributes, with `public` and the
        # kind possibly on separate lines, as UniFFI writes enums.
        pattern = rf"^((?:@\w+ +)*)public(\s+)(struct|enum|func) +{name}\b"
        source, count = re.subn(pattern, rf"\1internal\2\3 {name}", source, flags=re.M)
        if count != 1:
            raise ValueError(f"expected one public declaration of {name}, found {count}")
    return source


def main():
    path = pathlib.Path(sys.argv[1])
    try:
        changed = make_internal(path.read_text(encoding="utf-8"))
    except ValueError as error:
        print(f"::error::{error}")
        return 1
    path.write_text(changed, encoding="utf-8")
    print(f"made the phone key's {len(list(names()))} generated declarations internal")
    return 0


if __name__ == "__main__":
    sys.exit(main())
