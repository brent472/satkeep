#!/usr/bin/env python3
"""Fails if anything outside SatkeepPhoneKey could carry the chip's answer Z,
or if anything outside the tests could make the software chip key.

    check-phone-key.py SYMBOL_GRAPH_DIR SOURCES_DIR

SYMBOL_GRAPH_DIR holds what `swift package dump-symbol-graph` wrote for the
package; SOURCES_DIR is Sources/SatkeepMobile. The rules are the reviewer's
(private app repo, docs/app-phone-key.md, "`Z`, the one secret in Swift"):

- Everything public is agreed. Its top-level names are the public entries of
  calls.txt, UniFFI's conversions for those, and PACKAGE below. Anything else
  public fails, including the phone key's Rust calls, which
  internal-phone-key.py made internal.
- Nothing public, except UniFFI's conversions for the agreed types, takes or
  gives a type that holds bytes (BYTES below), or anything at all (Any, a
  generic).
- No source outside the tests makes a P-256 key in software
  (P256.KeyAgreement.PrivateKey() rather than SecureEnclave's).

The bridge in the app repo can see only what's public here. Text can carry
anything, so a String isn't caught: the rule that Z exists in one function,
and the tests that look for it in what's stored and returned, cover that.

The script checks itself on made-up symbol graphs first, each breaking one
rule, and fails if any of them passes.
"""

import json
import pathlib
import re
import sys

# The public types and calls the package itself adds, beside calls.txt's.
PACKAGE = {"SatkeepPhoneKey", "PhoneKeyState", "PhoneKeyPublicKeys", "PhoneKeyOutcome", "UnlockOutcome", "FaceIdStatus"}
# SatkeepPhoneKey's calls: the note's list, "The Swift package".
PHONE_KEY_CALLS = {
    "state()",
    "faceIdStatus()",
    "create(reason:)",
    "unlockSatkeep(reason:)",
    "publicKeys()",
    "forgetForTest()",
}
# UniFFI's own, which carries nothing.
UNIFFI = {"uniffiEnsureSatkeepMobileInitialized"}

# Types that hold bytes, or hold a key or a secret.
BYTES = {
    "Data", "NSData", "NSMutableData", "UInt8", "Int8", "CChar", "Array",
    "ContiguousBytes", "DataProtocol", "MutableDataProtocol",
    "UnsafeRawBufferPointer", "UnsafeMutableRawBufferPointer", "UnsafeRawPointer", "UnsafeMutableRawPointer",
    "UnsafePointer", "UnsafeMutablePointer", "UnsafeBufferPointer", "UnsafeMutableBufferPointer", "OpaquePointer",
    "SharedSecret", "SymmetricKey", "SecureBytes", "PrivateKey", "SecKey", "SecAccessControl", "LAContext",
    "RustBuffer", "ForeignBytes", "AnyObject", "AnyHashable", "NSObject",
}
# `[String]` and `[UInt8]` are written as text around a type, so the element
# type is what's checked. Array is there for `Array<UInt8>` written out.


def agreed_types(calls):
    public, internal = set(), set()
    for line in calls:
        match = re.match(r"(internal )?(?:struct|enum) (\w+)", line)
        if match:
            (internal if match[1] else public).add(match[2])
        match = re.match(r"(internal )?func (\w+)", line)
        if match:
            (internal if match[1] else public).add(match[2])
    return public, internal


def conversion_of(name):
    match = re.fullmatch(r"FfiConverterType(\w+?)(?:_lift|_lower)?", name)
    return match[1] if match else None


def carries(symbol):
    """What in the declaration could carry bytes, or None."""
    fragments = symbol.get("declarationFragments", [])
    for index, fragment in enumerate(fragments):
        kind, spelling = fragment.get("kind"), fragment.get("spelling", "")
        if kind == "typeIdentifier":
            if spelling in BYTES:
                return spelling
        elif kind == "keyword" and spelling in ("Any", "some", "any"):
            return spelling
        elif kind == "genericParameter":
            return f"generic {spelling}"
    if symbol.get("swiftGenerics", {}).get("parameters"):
        return "a generic parameter"
    return None


def problems(graphs, calls, sources):
    public_calls, internal_calls = agreed_types(calls)
    allowed = public_calls | PACKAGE | UNIFFI
    found = []
    symbols = [symbol for graph in graphs for symbol in graph.get("symbols", [])]
    public = [s for s in symbols if s.get("accessLevel") in ("public", "open")]
    if len(public) < 20:
        return [f"only {len(public)} public symbols: the symbol graph is missing or empty"]
    seen = set()
    for symbol in public:
        path = symbol.get("pathComponents", [])
        # A call's name comes with its labels, as in `libraryInfo()`.
        top = (path[0] if path else symbol.get("names", {}).get("title", "?")).split("(")[0]
        seen.add(top)
        where = ".".join(path) or top
        converted = conversion_of(top)
        if converted is not None:
            if converted not in public_calls:
                found.append(f"{where}: UniFFI's conversion for {converted}, which isn't public in calls.txt")
            continue
        if top in internal_calls:
            found.append(f"{where}: public, but calls.txt says internal")
            continue
        if top not in allowed:
            found.append(f"{where}: public, but not agreed")
            continue
        if top == "SatkeepPhoneKey" and len(path) > 1 and path[1] not in PHONE_KEY_CALLS:
            found.append(f"{where}: not one of SatkeepPhoneKey's agreed calls")
        what = carries(symbol)
        if what:
            found.append(f"{where}: public, and takes or gives {what}")
    for name in sorted(PACKAGE | {"SatkeepPhoneKey"}):
        if name not in seen:
            found.append(f"{name}: agreed, but not in the symbol graph")
    calls_seen = {s["pathComponents"][1] for s in public if s.get("pathComponents", [None])[0] == "SatkeepPhoneKey" and len(s["pathComponents"]) > 1}
    for call in sorted(PHONE_KEY_CALLS - calls_seen):
        found.append(f"SatkeepPhoneKey.{call}: agreed, but not in the symbol graph")
    for name, text in sources:
        for match in re.finditer(r"(?<![\w.])(SecureEnclave\.)?P256\.(KeyAgreement|Signing)\.PrivateKey\s*\(", text):
            if not match[1]:
                found.append(f"{name}: makes a P-256 key in software, which only the tests may")
    return found


# --- Made-up symbol graphs, each breaking one rule ---------------------------


def fragment(kind, spelling):
    return {"kind": kind, "spelling": spelling}


def symbol(path, *fragments, access="public", generics=None):
    result = {"pathComponents": path, "accessLevel": access, "names": {"title": path[-1]},
              "declarationFragments": list(fragments)}
    if generics:
        result["swiftGenerics"] = {"parameters": [{"name": "T"}]}
    return result


SELF_CALLS = [
    "func libraryInfo() -> LibraryInfo",
    "internal func checkPhoneKey(locked: Data, unlock: Data, expected: PhoneKeyInfo) throws -> PhoneKeyInfo",
    "struct LibraryInfo { version: String, commit: String }",
    "internal struct PhoneKeyInfo { fingerprint: String, savingsKey: String }",
]


def good_graph():
    text = lambda name: symbol([name])  # noqa: E731
    symbols = [text(name) for name in sorted(PACKAGE)]
    symbols += [symbol(["SatkeepPhoneKey", call], fragment("typeIdentifier", "PhoneKeyState")) for call in PHONE_KEY_CALLS]
    symbols += [symbol(["PhoneKeyPublicKeys", "savingsKey"], fragment("typeIdentifier", "String"))]
    symbols += [symbol(["LibraryInfo", "version"], fragment("typeIdentifier", "String")), text("libraryInfo()")]
    symbols += [symbol(["FfiConverterTypeLibraryInfo", "read(from:)"], fragment("typeIdentifier", "Data"))]
    symbols += [symbol(["FfiConverterTypeLibraryInfo_lift(_:)"], fragment("typeIdentifier", "RustBuffer"))]
    symbols += [symbol(["StoredPhoneKey", "locked"], fragment("typeIdentifier", "Data"), access="internal")]
    symbols += [text("uniffiEnsureSatkeepMobileInitialized()")] * 4
    return {"symbols": symbols}


def broken(*added, remove=None):
    graph = good_graph()
    if remove:
        graph["symbols"] = [s for s in graph["symbols"] if s["pathComponents"] != remove]
    graph["symbols"] += list(added)
    return [graph]


SELF_TESTS = {
    "a public Rust phone key call": broken(symbol(["checkPhoneKey(locked:unlock:expected:)"], fragment("typeIdentifier", "Data"))),
    "UniFFI's conversion for an internal type": broken(symbol(["FfiConverterTypePhoneKeyInfo_lift(_:)"])),
    "a public type nobody agreed": broken(symbol(["SoftwareChip"])),
    "an extension of Data": broken(symbol(["Data", "unlock"], fragment("typeIdentifier", "Data"))),
    "public keys with a Data field": broken(symbol(["PhoneKeyPublicKeys", "unlock"], fragment("typeIdentifier", "Data"))),
    "a [UInt8] result": broken(symbol(["SatkeepPhoneKey", "state()"], fragment("text", "["), fragment("typeIdentifier", "UInt8"), fragment("text", "]"))),
    "a shared secret": broken(symbol(["PhoneKeyOutcome", "secret"], fragment("typeIdentifier", "SharedSecret"))),
    "an Any": broken(symbol(["UnlockOutcome", "detail"], fragment("keyword", "Any"))),
    "a generic call": broken(symbol(["SatkeepPhoneKey", "create(reason:)"], generics=True)),
    "an extra call": broken(symbol(["SatkeepPhoneKey", "unlockForever()"])),
    "an agreed call missing": broken(remove=["SatkeepPhoneKey", "publicKeys()"]),
    "an empty graph": [{"symbols": []}],
}
SOFTWARE_KEY = ("Chip.swift", "let key = P256.KeyAgreement.PrivateKey()")
REAL_KEY = ("Chip.swift", "try SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: d)")


def self_test():
    failed = []
    if problems([good_graph()], SELF_CALLS, [REAL_KEY]):
        failed.append(f"the good graph fails: {problems([good_graph()], SELF_CALLS, [REAL_KEY])}")
    for name, graphs in SELF_TESTS.items():
        if not problems(graphs, SELF_CALLS, [REAL_KEY]):
            failed.append(f"passes with {name}")
    if not problems([good_graph()], SELF_CALLS, [SOFTWARE_KEY]):
        failed.append("passes with a software key in the sources")
    return failed


def main():
    failed = self_test()
    if failed:
        for line in failed:
            print(f"::error::check-phone-key.py's own check {line}")
        return 1
    print(f"check-phone-key.py: its own {len(SELF_TESTS) + 2} checks pass")

    graph_dir, sources_dir = map(pathlib.Path, sys.argv[1:3])
    files = sorted(graph_dir.glob("SatkeepMobile.symbols.json")) + sorted(graph_dir.glob("SatkeepMobile@*.symbols.json"))
    graphs = [json.loads(path.read_text(encoding="utf-8")) for path in files]
    calls = pathlib.Path(__file__).with_name("calls.txt").read_text(encoding="utf-8").splitlines()
    sources = [(str(path), path.read_text(encoding="utf-8")) for path in sorted(sources_dir.rglob("*.swift"))]
    found = problems(graphs, calls, sources)
    if found:
        print("::error::something public could carry Z, or a software key is outside the tests")
        for line in found:
            print(f"  {line}")
        return 1
    count = sum(1 for g in graphs for s in g.get("symbols", []) if s.get("accessLevel") in ("public", "open"))
    print(f"{graph_dir}: {count} public symbols, none can carry Z; no software key in {len(sources)} sources")
    return 0


if __name__ == "__main__":
    sys.exit(main())
