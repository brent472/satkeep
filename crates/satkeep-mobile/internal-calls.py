#!/usr/bin/env python3
"""Makes the phone key's and the card's generated Swift internal to the package.

    internal-calls.py GENERATED_SWIFT

UniFFI makes everything it generates public, and has no setting for that.

- The phone key's calls take or give the locked key and the chip's answer `Z`,
  so only the package's own SatkeepPhoneKey may call them (private app repo,
  docs/app-phone-key.md, "`Z`, the one secret in Swift").
- The card's take its PIN, and the link carries every message to the card, so
  only the package may call them too (docs/app-card.md, "The list of calls").

The app's bridge never may. This changes `public` to `internal` on exactly
those declarations, and fails unless it found every one of them exactly once,
so a new UniFFI can't leave one public without anyone noticing. check-calls.py
then checks the result against calls.txt, and check-phone-key.py checks the
built package.
"""

import pathlib
import re
import sys

CALLS = ["checkPhoneKey", "lockedKeyHeader", "sealNewPhoneKey", "cardKey", "cardStatus"]
TYPES = [
    "LockedKeyHeader", "NewPhoneKey", "PhoneKeyInfo", "PhoneKeyRefusal",
    "CardAnswer", "CardKey", "CardLink", "CardLinkError", "CardRefusal", "CardStatus",
]
# The class UniFFI writes beside a protocol, for a link made in Rust. None is.
CLASSES = ["CardLinkImpl"]


def names():
    for name in TYPES:
        yield name
        yield f"FfiConverterType{name}"
        yield f"FfiConverterType{name}_lift"
        yield f"FfiConverterType{name}_lower"
    yield from CLASSES
    yield from CALLS


def make_internal(source):
    for name in names():
        # At the start of a line, maybe after attributes, with `public` and the
        # kind possibly on separate lines, as UniFFI writes enums.
        pattern = rf"^((?:@\w+ +)*)(?:public|open)(\s+)(struct|enum|func|protocol|class) +{name}\b"
        source, count = re.subn(pattern, rf"\1internal\2\3 {name}", source, flags=re.M)
        if count != 1:
            raise ValueError(f"expected one public declaration of {name}, found {count}")
    for name in CLASSES:
        source = clear_inside(source, name)
    return source


def closing_brace(source, start):
    """Where the first `{` after `start` closes. UniFFI's calls inside a class
    have braces at the start of a line, so the line alone doesn't say."""
    depth = 0
    for token in re.compile(r"/\*.*?\*/|//[^\n]*|\"(?:\\.|[^\"\\\n])*\"|[{}]", re.S).finditer(source, start):
        depth += {"{": 1, "}": -1}.get(token[0], 0)
        if token[0] == "}" and depth == 0:
            return token.start()
    raise ValueError("a brace that never closes")


def clear_inside(source, name):
    """Leaves nothing public, open or hidden from documentation in the class.
    UniFFI hides some of a class's members, and check-phone-key.py refuses
    anything hidden that it doesn't know."""
    start = source.index(f"\ninternal class {name}")
    end = closing_brace(source, start)
    body = re.sub(r"^#if swift\(>=5\.8\)\n +@_documentation\(visibility: private\)\n#endif\n", "", source[start:end], flags=re.M)
    body = re.sub(r"^((?: +|\t)*(?:required +)?)(?:public|open) +", r"\1", body, flags=re.M)
    if left := re.search(r"\b(?:public|open)\s+\w+|@_documentation", re.sub(r"//[^\n]*", "", body)):
        raise ValueError(f"{name} still has {left[0]!r} in it")
    return source[:start] + body + source[end:]


def main():
    path = pathlib.Path(sys.argv[1])
    try:
        changed = make_internal(path.read_text(encoding="utf-8"))
    except ValueError as error:
        print(f"::error::{error}")
        return 1
    path.write_text(changed, encoding="utf-8")
    print(f"made {len(list(names()))} generated declarations internal: the phone key's and the card's")
    return 0


if __name__ == "__main__":
    sys.exit(main())
