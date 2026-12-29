#!/usr/bin/env python3
"""Fails if anything outside SatkeepPhoneKey could carry the chip's answer Z,
if anything public could carry a card's PIN or its messages as numbers or bytes,
or if anything outside the tests could make the software chip key.

    check-phone-key.py mac|iphone SYMBOL_GRAPH_DIR SOURCES_DIR

SYMBOL_GRAPH_DIR holds the package's symbol graph for that platform (see
test-swift.sh): the iPhone's has the PIN field, which the Mac's can't.
SOURCES_DIR is Sources/SatkeepMobile. The rules are the reviewer's
(private app repo, docs/app-phone-key.md, "`Z`, the one secret in Swift"):

- Everything public is agreed. Its top-level names are the public entries of
  calls.txt, UniFFI's conversions for those, and PACKAGE below. Anything else
  public fails, including the phone key's and the card's Rust calls, which
  internal-calls.py made internal.
- Everything public, except UniFFI's conversions for the agreed types, takes
  and gives only the agreed types, text and yes/no (TYPES below). So bytes, a
  key, a shared secret and anything at all (Any, a generic) fail. So does a
  number, because Z crosses to Rust as four of them and a card's PIN as two:
  the few that are agreed
  are in AGREED_NUMBERS, each with its whole declaration.
- The PIN field, CardPinField, has only the agreed members, each declared exactly
  as agreed. They give one yes or no: not text, a count, or a list of them.
- Nothing in the package's own sources names the usual ways to log or print
  (LOGS).
- No source outside the tests makes a P-256 key in software: no
  P256.KeyAgreement or P256.Signing PrivateKey but SecureEnclave's.
- Nothing public hides from the symbol graph: no `@_spi`, no public name
  starting with `_`, and `@_documentation` only on UniFFI's own conversions,
  in the generated Swift.
- PhoneKeyPublicKeys has only its agreed fields, and the card's types only their
  agreed members of any kind.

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

# The public types and calls the package itself adds, beside calls.txt's:
# step 2's Savings rules check, then the phone key's, then the card's.
PACKAGE = {
    "checkSavingsRules", "SavingsRulesCheck", "SavingsRulesCheckError",
    "SatkeepPhoneKey", "PhoneKeyState", "PhoneKeyPublicKeys", "PhoneKeyOutcome", "UnlockOutcome", "FaceIdStatus",
    "CheckAgainOutcome",
    "SatkeepCard", "CardWords", "CardPublicKeys", "CardCheck", "CardFailure", "CardOutcome",
}
# What only the iPhone has.
IPHONE = {"CardPinField"}
# SatkeepPhoneKey's calls: the note's list, "The Swift package".
PHONE_KEY_CALLS = {
    "state()",
    "faceIdStatus()",
    "create(reason:)",
    "unlockSatkeep(reason:)",
    "publicKeys()",
    "forgetForTest()",
    "checkAgainForTest(reason:)",
}
# SatkeepCard's calls: docs/app-card.md, "The Swift package: SatkeepCard".
CARD_CALLS = {"available()", "addCard(words:)", "checkCardForTest(words:)", "showRefusedSheetForTest(words:)"}
CALLS = {"SatkeepPhoneKey": PHONE_KEY_CALLS, "SatkeepCard": CARD_CALLS}
# The PIN field's members, and the only types each may name.
PIN_FIELD = {
    "isReady": {"Bool"},
    "onReadyChange": {"Bool", "Void"},
    "needsClearing": {"Bool"},
    "onNeedsClearingChange": {"Bool", "Void"},
    "init()": set(),
    # UIKit's, which Swift makes every view have. It's marked unavailable.
    "init(coder:)": {"NSCoder"},
}
# How each of those that say something is declared, whole: by its types alone,
# a list of yes or no would pass, and its length could be how many dots.
PIN_FIELD_DECLARED = {
    "isReady": "var isReady: Bool { get }",
    "onReadyChange": "var onReadyChange: ((Bool) -> Void)?",
    "needsClearing": "var needsClearing: Bool { get }",
    "onNeedsClearingChange": "var onNeedsClearingChange: ((Bool) -> Void)?",
}
# UniFFI's own, which carries nothing.
UNIFFI = {"uniffiEnsureSatkeepMobileInitialized"}
# The only properties PhoneKeyPublicKeys may have.
PUBLIC_KEYS_FIELDS = {"fingerprint", "savingsKey"}
# The only members of any kind these may have, beside what Swift itself makes
# for Equatable, Error and enums that are text.
CARD_MEMBERS = {
    "CardPublicKeys": {"fingerprint", "savingsKey"},
    "CardCheck": {"version", "triesLeft"},
    "CardFailure": {"outcome", "triesLeft"},
    "CardWords": {"ready", "reading", "done", "failed", "init(ready:reading:done:failed:)"},
    "CardOutcome": {
        "pinShape", "notSatochip", "tooOld", "notSetUp", "noSeed", "secondFactor", "blocked", "oneTryLeft", "wrongPin",
        "moved", "ended", "badAnswer", "randomFailed", "other",
        "cancelled", "timedOut", "noNfc", "busy", "left", "failed",
    },
}
MADE_BY_SWIFT = {
    "==(_:_:)", "!=(_:_:)", "hash(into:)", "hashValue", "init(rawValue:)", "rawValue", "RawValue", "localizedDescription",
}
# The usual ways to log or print, by name, called or not. Also the ones that put
# a message in a crash report, and iOS's clipboard and settings.
LOGS = re.compile(
    r"\b(?:print|debugPrint|dump|NSLogv?|os_log|os_signpost|OSSignposter|Logger|OSLog|OSLogStore|syslog|vsyslog|puts|fputs"
    r"|fatalError|precondition|preconditionFailure|assert|assertionFailure|UIPasteboard|UserDefaults|CFShow|putchar"
    r"|fwrite|printf|fprintf|vprintf|vfprintf|dprintf|FileHandle|stdout|stderr|STDOUT_FILENO|STDERR_FILENO)\b"
    r"|\bimport\s+(?:\w+\s+)?(?:os|OSLog)\b")
# What UniFFI hides from documentation: its conversions, and their members.
HIDDEN_BY_UNIFFI = re.compile(r"(?:\w+ )*(?:struct|func|enum|protocol) (?:FfiConverter\w*|lift|lower|read|write)\b")

# What public declarations may use beside the agreed types. Hasher and Self are
# in what Swift makes for every Hashable and Equatable type.
TYPES = {"String", "Bool", "Self", "Hasher", "Error"}
# The public numbers, each only as this whole declaration: two counts from step
# 2's check, a delay in blocks, a card's PIN tries (in 8 bits, too small for a
# PIN), and the hash Swift makes for Hashable types.
AGREED_NUMBERS = {
    ("SavingsRulesCheck", "descriptorsMatched"): "let descriptorsMatched: Int",
    ("SavingsRulesCheck", "addressesMatched"): "let addressesMatched: Int",
    ("SavingsRulesCheck", "Refused", "heirDelay"): "let heirDelay: UInt16?",
    ("CardCheck", "triesLeft"): "let triesLeft: UInt8",
    ("CardFailure", "triesLeft"): "let triesLeft: UInt8?",
    ("savingsAddresses",): "func savingsAddresses(phone: String, device: String, helper: String, heir: String?, "
                           "heirDelay: UInt16?) throws -> SavingsAddresses",
}
HASH_VALUE = "var hashValue: Int { get }"


def agreed_types(calls):
    public, internal = set(), set()
    for line in calls:
        match = re.match(r"(internal )?(?:struct|enum|protocol|class) (\w+)", line)
        if match:
            (internal if match[1] else public).add(match[2])
        match = re.match(r"(internal )?func (\w+)", line)
        if match:
            (internal if match[1] else public).add(match[2])
    return public, internal


def conversion_of(name):
    match = re.fullmatch(r"FfiConverterType(\w+?)(?:_lift|_lower)?", name)
    return match[1] if match else None


def declaration(symbol):
    text = "".join(fragment.get("spelling", "") for fragment in symbol.get("declarationFragments", []))
    return " ".join(text.split())


def agreed_number(symbol):
    """Whether this is one of the agreed numbers, declared exactly as agreed."""
    names = tuple(part.split("(")[0] for part in symbol.get("pathComponents", []))
    if len(names) == 2 and names[1] == "hashValue":
        return declaration(symbol) == HASH_VALUE
    return names in AGREED_NUMBERS and declaration(symbol) == AGREED_NUMBERS[names]


def carries(symbol, types):
    """What in the declaration isn't one of `types`, or None."""
    if symbol.get("swiftGenerics", {}).get("parameters"):
        return "a generic parameter"
    if agreed_number(symbol):
        return None
    for fragment in symbol.get("declarationFragments", []):
        kind, spelling = fragment.get("kind"), fragment.get("spelling", "")
        if kind == "typeIdentifier":
            if spelling not in types:
                return spelling
        elif kind == "keyword" and spelling in ("Any", "some", "any"):
            return spelling
        elif kind == "genericParameter":
            return f"generic {spelling}"
    return None


def pin_field_problem(symbol):
    """What's wrong with one of the PIN field's symbols, or None."""
    path = symbol.get("pathComponents", [])
    types = {"UIView"} if len(path) == 1 else PIN_FIELD.get(path[1]) if len(path) == 2 else None
    if types is None:
        return "not one of the PIN field's agreed members"
    what = carries(symbol, types | {"MainActor"})
    if what:
        return f"takes or gives {what}: {declaration(symbol)}"
    agreed = PIN_FIELD_DECLARED.get(path[-1])
    # Where it runs, and that it can't be overridden, say nothing about the PIN.
    declared = re.sub(r"(?:@MainActor|@preconcurrency|\bfinal)\s+", "", declaration(symbol))
    if agreed and declared != agreed:
        return f"not declared as agreed ({agreed}): {declaration(symbol)}"
    return None


def problems(graphs, calls, sources, platform="mac"):
    public_calls, internal_calls = agreed_types(calls)
    package = PACKAGE | IPHONE if platform == "iphone" else PACKAGE
    allowed = public_calls | package | UNIFFI
    found = []
    symbols = [symbol for graph in graphs for symbol in graph.get("symbols", [])]
    public = [s for s in symbols if s.get("accessLevel") in ("public", "open")]
    if len(public) < 20:
        return [f"only {len(public)} public symbols: the symbol graph is missing or empty"]
    # The agreed types, and the types inside them: their own members are
    # checked here too.
    types = TYPES | public_calls | PACKAGE
    types |= {s["pathComponents"][-1] for s in public if len(s.get("pathComponents", [])) > 1
              and s.get("kind", {}).get("identifier") in ("swift.struct", "swift.enum", "swift.class")
              and s["pathComponents"][0] in public_calls | PACKAGE}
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
        if top == "CardPinField":
            what = pin_field_problem(symbol)
            if what:
                found.append(f"{where}: {what}")
            continue
        if top in CALLS and len(path) > 1 and path[1] not in CALLS[top]:
            found.append(f"{where}: not one of {top}'s agreed calls")
        if (top == "PhoneKeyPublicKeys" and len(path) == 2 and symbol.get("kind", {}).get("identifier") == "swift.property"
                and path[1] not in PUBLIC_KEYS_FIELDS):
            found.append(f"{where}: PhoneKeyPublicKeys has only {sorted(PUBLIC_KEYS_FIELDS)}")
        if top in CARD_MEMBERS and len(path) > 1 and path[1] not in CARD_MEMBERS[top] | MADE_BY_SWIFT:
            found.append(f"{where}: {top} has only {sorted(CARD_MEMBERS[top])}")
        what = carries(symbol, types)
        if what:
            found.append(f"{where}: public, and takes or gives {what}: {declaration(symbol)}")
    for name in sorted(package):
        if name not in seen:
            found.append(f"{name}: agreed, but not in the symbol graph")
    members = {tuple(s["pathComponents"][:2]) for s in public if len(s.get("pathComponents", [])) > 1}
    expected = CALLS | ({"CardPinField": {name for name in PIN_FIELD if "(" not in name}} if platform == "iphone" else {})
    for top, names in expected.items():
        for name in sorted(names):
            if (top, name) not in members:
                found.append(f"{top}.{name}: agreed, but not in the symbol graph")
    found += source_problems(sources)
    return found


def without_comments(text):
    """The code, with comments out, and text too unless it has code in it."""
    def kept(match):
        token = match[0]
        if token.startswith("/"):
            return " "
        return token if "\\(" in token else '""'
    return re.sub(r'/\*.*?\*/|//[^\n]*|""".*?"""|"(?:\\.|[^"\\\n])*"', kept, text, flags=re.S)


def source_problems(sources):
    found = []
    names = [pathlib.PurePath(name).name for name, _ in sources]
    if not {"PhoneKeyParts.swift", "CardParts.swift", "satkeep_mobile.swift"} <= set(names):
        return [f"the sources are missing or incomplete: {names}"]
    for name, text in sources:
        generated = pathlib.PurePath(name).name == "satkeep_mobile.swift"
        code = without_comments(text)
        for match in re.finditer(r"(SecureEnclave\s*\.\s*)?P256\s*\.\s*(KeyAgreement|Signing)\s*\.\s*PrivateKey\b", code):
            if not match[1]:
                found.append(f"{name}: names a P-256 private key in software, which only the tests may")
        # UniFFI's own Swift prints only its own mistakes, never what it carries.
        if not generated:
            for match in LOGS.finditer(code):
                found.append(f"{name}: logs or prints: {match[0]}")
        if "@_spi" in code:
            found.append(f"{name}: @_spi hides something public from the check")
        for match in re.finditer(r"\b(?:public|open)\s+(?:[\w()]+\s+)*?(?:func|var|let|struct|enum|class|protocol|typealias|case)\s+_", code):
            found.append(f"{name}: a public name starting with _: {match[0]}")
        for match in re.finditer(r"@_documentation\([^)]*\)\s*(?:#endif\s*)?([^\n{(:<]*)", code):
            if not generated or not HIDDEN_BY_UNIFFI.match(match[1].replace("@Sendable ", "").strip()):
                found.append(f"{name}: @_documentation hides {match[1].strip() or 'something'} from the check")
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


def number(before, spelling, after=""):
    return fragment("text", before), fragment("typeIdentifier", spelling), fragment("text", after)


SELF_CALLS = [
    "func libraryInfo() -> LibraryInfo",
    "internal func checkPhoneKey(locked: Data, unlock0: UInt64, unlock1: UInt64, unlock2: UInt64, unlock3: UInt64, expected: PhoneKeyInfo) throws -> PhoneKeyInfo",
    "struct LibraryInfo { version: String, commit: String }",
    "internal struct PhoneKeyInfo { fingerprint: String, savingsKey: String }",
    "internal func cardKey(link: CardLink, pin0: UInt64, pin1: UInt64) throws -> CardKey",
    "internal protocol CardLink: AnyObject, Sendable { send(command: Data) throws -> CardAnswer }",
]


def good_graph():
    text = lambda name: symbol([name])  # noqa: E731
    symbols = [text(name) for name in sorted(PACKAGE)]
    symbols += [symbol(["SatkeepPhoneKey", call], fragment("typeIdentifier", "PhoneKeyState")) for call in PHONE_KEY_CALLS]
    symbols += [symbol(["PhoneKeyPublicKeys", "savingsKey"], fragment("typeIdentifier", "String"))]
    symbols += [symbol(["SatkeepCard", call], fragment("typeIdentifier", "CardWords")) for call in CARD_CALLS]
    symbols += [symbol(["CardCheck", "triesLeft"], *number("let triesLeft: ", "UInt8"))]
    symbols += [symbol(["CardFailure", "triesLeft"], *number("let triesLeft: ", "UInt8", "?"))]
    symbols += [symbol(["LibraryInfo", "version"], fragment("typeIdentifier", "String")), text("libraryInfo()")]
    symbols += [symbol(["SavingsRulesCheck", "addressesMatched"], *number("let addressesMatched: ", "Int"))]
    symbols += [symbol(["SavingsRulesCheck", "Refused", "heirDelay"], *number("let heirDelay: ", "UInt16", "?"))]
    symbols += [dict(symbol(["SavingsRulesCheck", "Refused"]), kind={"identifier": "swift.struct"})]
    symbols += [symbol(["SavingsRulesCheck", "refusals"], fragment("text", "["), fragment("typeIdentifier", "Refused"), fragment("text", "]"))]
    symbols += [symbol(["PhoneKeyState", "hashValue"], *number("var hashValue: ", "Int", " { get }"))]
    symbols += [symbol(["FfiConverterTypeLibraryInfo", "read(from:)"], fragment("typeIdentifier", "Data"))]
    symbols += [symbol(["FfiConverterTypeLibraryInfo_lift(_:)"], fragment("typeIdentifier", "RustBuffer"))]
    symbols += [symbol(["StoredPhoneKey", "locked"], fragment("typeIdentifier", "Data"), access="internal")]
    symbols += [text("uniffiEnsureSatkeepMobileInitialized()")] * 4
    return {"symbols": symbols}


def said(name, before="Bool", after=" { get }", kind="Bool"):
    """One of the PIN field's yes-or-no members, as the compiler writes it."""
    start, end = before.split(kind, 1)
    return symbol(["CardPinField", name], fragment("attribute", "@"), fragment("typeIdentifier", "MainActor"),
                  fragment("text", f" var {name}: {start}"), fragment("typeIdentifier", kind), fragment("text", end + after))


def told(name, takes="(Bool)"):
    """One of the PIN field's calls that say it changed."""
    return said(name, f"({takes} -> Void)?", "")


def good_iphone_graph():
    graph = good_graph()
    main_actor = fragment("attribute", "@"), fragment("typeIdentifier", "MainActor")
    graph["symbols"] += [
        symbol(["CardPinField"], *main_actor, fragment("typeIdentifier", "UIView")),
        said("isReady"), told("onReadyChange"), said("needsClearing"), told("onNeedsClearingChange"),
        symbol(["CardPinField", "init()"]),
        symbol(["CardPinField", "init(coder:)"], fragment("typeIdentifier", "NSCoder")),
    ]
    return graph


def broken(*added, remove=None, graph=None):
    graph = graph or good_graph()
    if remove:
        graph["symbols"] = [s for s in graph["symbols"] if s["pathComponents"] != remove]
    graph["symbols"] += list(added)
    return [graph]


SELF_TESTS = {
    "a public Rust phone key call": broken(symbol(["checkPhoneKey(locked:unlock0:unlock1:unlock2:unlock3:expected:)"])),
    "a public Rust card call": broken(symbol(["cardKey(link:pin0:pin1:)"])),
    "a public card link": broken(symbol(["CardLink"])),
    "a public card link's call": broken(symbol(["CardLink", "send(command:)"], fragment("typeIdentifier", "Data"))),
    "a call that takes a 64-bit number": broken(symbol(["SatkeepPhoneKey", "create(reason:)"], fragment("typeIdentifier", "UInt64"))),
    "a list of 64-bit numbers": broken(symbol(["PhoneKeyOutcome", "parts"], fragment("text", "["), fragment("typeIdentifier", "UInt64"), fragment("text", "]"))),
    "a count nobody agreed": broken(symbol(["SavingsRulesCheck", "seconds"], *number("let seconds: ", "Int"))),
    "an agreed count as a wider number": broken(symbol(["SavingsRulesCheck", "addressesMatched"], *number("let addressesMatched: ", "UInt64"))),
    "an agreed count as a list": broken(symbol(["SavingsRulesCheck", "addressesMatched"], *number("let addressesMatched: [", "Int", "]"))),
    "a hash that isn't Swift's": broken(symbol(["PhoneKeyState", "hashValue"], *number("var hashValue: [", "Int", "] { get }"))),
    "a 64-bit number by its C name": broken(symbol(["PhoneKeyOutcome", "part"], fragment("typeIdentifier", "CUnsignedLongLong"))),
    "a number as an object": broken(symbol(["PhoneKeyOutcome", "part"], fragment("typeIdentifier", "NSNumber"))),
    "a type nobody has heard of": broken(symbol(["PhoneKeyOutcome", "part"], fragment("typeIdentifier", "Mystery"))),
    "UniFFI's conversion for an internal type": broken(symbol(["FfiConverterTypePhoneKeyInfo_lift(_:)"])),
    "a public type nobody agreed": broken(symbol(["SoftwareChip"])),
    "an extension of Data": broken(symbol(["Data", "unlock"], fragment("typeIdentifier", "Data"))),
    "public keys with a Data field": broken(symbol(["PhoneKeyPublicKeys", "unlock"], fragment("typeIdentifier", "Data"))),
    "a [UInt8] result": broken(symbol(["SatkeepPhoneKey", "state()"], fragment("text", "["), fragment("typeIdentifier", "UInt8"), fragment("text", "]"))),
    "a shared secret": broken(symbol(["PhoneKeyOutcome", "secret"], fragment("typeIdentifier", "SharedSecret"))),
    "an Any": broken(symbol(["UnlockOutcome", "detail"], fragment("keyword", "Any"))),
    "a generic call": broken(symbol(["SatkeepPhoneKey", "create(reason:)"], generics=True)),
    "the check again giving bytes": broken(symbol(["SatkeepPhoneKey", "checkAgainForTest(reason:)"], fragment("typeIdentifier", "Data"))),
    "the check again taking a 64-bit number": broken(symbol(["SatkeepPhoneKey", "checkAgainForTest(reason:)"], fragment("typeIdentifier", "String"), fragment("typeIdentifier", "UInt64"))),
    "a check again result that holds bytes": broken(symbol(["CheckAgainOutcome", "opened"], fragment("typeIdentifier", "Data"))),
    "an extra call": broken(symbol(["SatkeepPhoneKey", "unlockForever()"])),
    "a third public keys field": broken(dict(symbol(["PhoneKeyPublicKeys", "note"], fragment("typeIdentifier", "String")),
                                             kind={"identifier": "swift.property"})),
    "an agreed call missing": broken(remove=["SatkeepPhoneKey", "publicKeys()"]),
    "the check again missing": broken(remove=["SatkeepPhoneKey", "checkAgainForTest(reason:)"]),
    "an empty graph": [{"symbols": []}],
    "an extra card call": broken(symbol(["SatkeepCard", "sign(words:)"])),
    "a card call that takes the PIN as a number": broken(symbol(["SatkeepCard", "addCard(words:)"], fragment("typeIdentifier", "CardWords"), fragment("typeIdentifier", "UInt64"))),
    "a card call missing": broken(remove=["SatkeepCard", "addCard(words:)"]),
    "the refused sheet missing": broken(remove=["SatkeepCard", "showRefusedSheetForTest(words:)"]),
    "the refused sheet taking a number": broken(symbol(["SatkeepCard", "showRefusedSheetForTest(words:)"], fragment("typeIdentifier", "CardWords"), fragment("typeIdentifier", "UInt64"))),
    "card keys with the PIN beside them": broken(dict(symbol(["CardPublicKeys", "pin"], fragment("typeIdentifier", "String")),
                                                      kind={"identifier": "swift.property"})),
    "card keys with a call that gives text": broken(symbol(["CardPublicKeys", "pin()"], fragment("typeIdentifier", "String"))),
    "a card check with text kept beside it": broken(symbol(["CardCheck", "last"], fragment("typeIdentifier", "String"))),
    "a card outcome with text inside": broken(symbol(["CardOutcome", "typed(_:)"], fragment("typeIdentifier", "String"))),
    "tries left as a number that could hold a PIN": broken(symbol(["CardFailure", "triesLeft"], *number("let triesLeft: ", "Int", "?"))),
    "the PIN field on the Mac": broken(symbol(["CardPinField"])),
}
IPHONE_TESTS = {
    "a PIN field that gives its text": broken(symbol(["CardPinField", "text"], fragment("typeIdentifier", "String")), graph=good_iphone_graph()),
    "a PIN field that counts": broken(symbol(["CardPinField", "count"], fragment("typeIdentifier", "Int")), graph=good_iphone_graph()),
    "a PIN field that tells its text": broken(symbol(["CardPinField", "onReadyChange"], fragment("typeIdentifier", "String"), fragment("typeIdentifier", "Void")), graph=good_iphone_graph()),
    "a PIN field that tells how many": broken(symbol(["CardPinField", "onReadyChange"], fragment("typeIdentifier", "Int"), fragment("typeIdentifier", "Void")), graph=good_iphone_graph()),
    "a PIN field that says how many to delete": broken(symbol(["CardPinField", "needsClearing"], fragment("typeIdentifier", "Int")), graph=good_iphone_graph()),
    "a PIN field that says which key was refused": broken(symbol(["CardPinField", "onNeedsClearingChange"], fragment("typeIdentifier", "String"), fragment("typeIdentifier", "Void")), graph=good_iphone_graph()),
    "a list of yes or no": broken(said("needsClearing", "[Bool]"), graph=good_iphone_graph()),
    "a list of yes or no, told": broken(told("onNeedsClearingChange", "([Bool])"), graph=good_iphone_graph()),
    "two yes or no at once": broken(told("onReadyChange", "(Bool, Bool)"), graph=good_iphone_graph()),
    "a yes, a no or nothing": broken(said("isReady", "Bool?"), graph=good_iphone_graph()),
    "a yes or no the app can set": broken(said("needsClearing", after=" { get set }"), graph=good_iphone_graph()),
    "a third yes or no": broken(symbol(["CardPinField", "isEmpty"], fragment("typeIdentifier", "Bool")), graph=good_iphone_graph()),
    "a PIN field that doesn't say it needs clearing": broken(remove=["CardPinField", "needsClearing"], graph=good_iphone_graph()),
    "a PIN field that isn't a plain view": broken(symbol(["CardPinField"], fragment("typeIdentifier", "UITextField")), graph=good_iphone_graph()),
    "the inner text field in public": broken(symbol(["PinTextField"]), graph=good_iphone_graph()),
    "no PIN field": [good_graph()],
}
GENERATED = ("Generated/satkeep_mobile.swift", """
#if swift(>=5.8)
@_documentation(visibility: private)
#endif
public struct FfiConverterTypeLibraryInfo: FfiConverterRustBuffer {
#if swift(>=5.8)
    @_documentation(visibility: private)
#endif
    public static func lift(_ value: FfiType) throws -> SwiftType {
""")
REAL = [("PhoneKey/PhoneKeyParts.swift", "try SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: d)"),
        ("Card/CardParts.swift", "// print(command)\nlet blueprint = footprint(of: card)"), GENERATED]
SOURCE_TESTS = {
    "a software key": "let key = P256.KeyAgreement.PrivateKey()",
    "a software key, written out": "let key = CryptoKit.P256.KeyAgreement.PrivateKey()",
    "a software key, by its type": "let key: P256.Signing.PrivateKey = .init()",
    "an @_spi call": "@_spi(Bridge) public static func z() -> Data { z }",
    "a public _ call": "public static func _z() -> Data { z }",
    "a printed command": "print(command)",
    "a logged answer": "os_log(\"%@\", answer)",
    "a logger": "import OSLog",
    "a logger, by itself": "import struct os.Logger",
    "print, under another name": "let say = print",
    "print, after a web address": 'let u = "https://x"; print(command)',
    "print, inside text": 'let u = "\\(print(command))"',
    "the error stream": "FileHandle.standardError.write(command)",
    "a crash with a message": 'fatalError("\\(command)")',
    "the clipboard": "UIPasteboard.general.string = text",
    "the error stream, in C": "fwrite(bytes, 1, 4, stderr)",
    "a hidden public call": "@_documentation(visibility: private)\npublic func z() -> Data { z }",
}


def self_test():
    failed = []
    if problems([good_graph()], SELF_CALLS, REAL):
        failed.append(f"the good graph fails: {problems([good_graph()], SELF_CALLS, REAL)}")
    if problems([good_iphone_graph()], SELF_CALLS, REAL, "iphone"):
        failed.append(f"the good iPhone graph fails: {problems([good_iphone_graph()], SELF_CALLS, REAL, 'iphone')}")
    for name, graphs in IPHONE_TESTS.items():
        if not problems(graphs, SELF_CALLS, REAL, "iphone"):
            failed.append(f"passes with {name}")
    for name, graphs in SELF_TESTS.items():
        if not problems(graphs, SELF_CALLS, REAL):
            failed.append(f"passes with {name}")
    for name, text in SOURCE_TESTS.items():
        if not problems([good_graph()], SELF_CALLS, REAL + [("PhoneKey/Extra.swift", text)]):
            failed.append(f"passes with {name}")
    if not problems([good_graph()], SELF_CALLS, REAL[:2]):
        failed.append("passes with the generated Swift missing")
    return failed


def main():
    failed = self_test()
    if failed:
        for line in failed:
            print(f"::error::check-phone-key.py's own check {line}")
        return 1
    print(f"check-phone-key.py: its own {len(SELF_TESTS) + len(IPHONE_TESTS) + len(SOURCE_TESTS) + 3} checks pass")

    platform = sys.argv[1]
    if platform not in ("mac", "iphone"):
        sys.exit(__doc__)
    graph_dir, sources_dir = map(pathlib.Path, sys.argv[2:4])
    files = sorted(graph_dir.glob("SatkeepMobile.symbols.json")) + sorted(graph_dir.glob("SatkeepMobile@*.symbols.json"))
    graphs = [json.loads(path.read_text(encoding="utf-8")) for path in files]
    calls = pathlib.Path(__file__).with_name("calls.txt").read_text(encoding="utf-8").splitlines()
    sources = [(str(path), path.read_text(encoding="utf-8")) for path in sorted(sources_dir.rglob("*.swift"))]
    found = problems(graphs, calls, sources, platform)
    if found:
        print("::error::something public could carry Z or a PIN, a software key is outside the tests, or something logs")
        for line in found:
            print(f"  {line}")
        return 1
    count = sum(1 for g in graphs for s in g.get("symbols", []) if s.get("accessLevel") in ("public", "open"))
    print(f"{graph_dir}: {count} public symbols, none can carry Z or a PIN; no software key and no logging in {len(sources)} sources")
    return 0


if __name__ == "__main__":
    sys.exit(main())
