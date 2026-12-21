#!/usr/bin/env python3
"""Fails unless the phone library was compiled with the agreed settings.

    check-phone-profile.py TARGET... < LOG

LOG is what `cargo rustc --profile phone -v` printed while building the
library for each TARGET, with the crates below rebuilt (build.sh cleans them
first). The check reads the `rustc` command line cargo ran for each crate, so
it sees the settings that were really used, not what Cargo.toml seems to say.

- crypto-bigint and subtle state that their constant-time code assumes release
  settings, so each must be optimized, with overflow checks and debug
  assertions off (README.md, "Overflow checks and constant time").
- Our own crates keep overflow checks: a wrong sum must stop, not carry on.

A crate that wasn't compiled in LOG for a TARGET is a failure too: its settings
can't be checked. Before reading LOG, the check runs itself on made-up logs,
each breaking one rule, and fails if any of them passes.
"""

import shlex
import sys

# By the name rustc gets (`-` becomes `_`).
RELEASE_SETTINGS = ("crypto_bigint", "subtle")
OVERFLOW_CHECKED = ("satkeep_mobile", "satkeep_backup", "satkeep_savings")

ON = {"on", "yes", "y", "true"}
OFF = {"off", "no", "n", "false"}


def switch(value):
    if value in ON:
        return True
    if value in OFF:
        return False
    raise ValueError(f"not a yes or no: {value!r}")


def compiled(log):
    """(crate, target, settings) for each crate cargo ran rustc for."""
    for line in log.splitlines():
        if "Running `" not in line or "--crate-name" not in line:
            continue
        command = line.split("Running `", 1)[1].rsplit("`", 1)[0]
        words = shlex.split(command, posix=False)
        crate = words[words.index("--crate-name") + 1]
        # Build scripts and proc macros run on the build machine, not the phone.
        if crate.startswith("build_script_") or "--target" not in words:
            continue
        target = words[words.index("--target") + 1]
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
        yield crate, target, {
            "opt-level": opt_level,
            "debug-assertions": debug_assertions,
            "overflow-checks": overflow_checks,
        }


def problems(log, targets):
    found = {}
    for crate, target, settings in compiled(log):
        found.setdefault((crate, target), []).append(settings)
    out = []
    for target in targets:
        for crate in RELEASE_SETTINGS + OVERFLOW_CHECKED:
            if (crate, target) not in found:
                out.append(f"{crate} for {target}: not compiled in this build, so its settings can't be checked")
        for crate in RELEASE_SETTINGS:
            for settings in found.get((crate, target), []):
                if settings["opt-level"] == "0":
                    out.append(f"{crate} for {target}: not optimized (opt-level 0)")
                for name in ("overflow-checks", "debug-assertions"):
                    if settings[name]:
                        out.append(f"{crate} for {target}: {name} is on; its constant-time code assumes it's off")
        for crate in OVERFLOW_CHECKED:
            for settings in found.get((crate, target), []):
                if not settings["overflow-checks"]:
                    out.append(f"{crate} for {target}: overflow-checks is off; our own crates keep them")
    return out


# A made-up log, as cargo prints it, for the self-checks.
def made_up(target, crate, flags):
    return (
        f"     Running `CARGO=/x/cargo CARGO_CRATE_NAME={crate} rustc --crate-name {crate} --edition=2021 "
        f"/x/src/lib.rs --crate-type lib -C opt-level=3 {flags} --target {target} -L dependency=/x`"
    )


GOOD = {
    "crypto_bigint": "-C lto -C codegen-units=1",
    "subtle": "-C codegen-units=1",
    "satkeep_mobile": "-C overflow-checks=on",
    "satkeep_backup": "-C overflow-checks=on",
    "satkeep_savings": "-Coverflow-checks=on",
}


def log_with(target="aarch64-apple-ios", **changes):
    lines = ["   Compiling crypto-bigint v0.7.12", "     Running `rustc --crate-name build_script_build /x/build.rs -C overflow-checks=on`"]
    for crate, flags in {**GOOD, **changes}.items():
        if flags is not None:
            lines.append(made_up(target, crate, flags))
    return "\n".join(lines)


SELF_TESTS = [
    # (what it shows, log, targets, should it pass)
    ("the agreed settings pass", log_with(), ["aarch64-apple-ios"], True),
    ("every target is checked", log_with() + "\n" + log_with("aarch64-apple-ios-sim"), ["aarch64-apple-ios", "aarch64-apple-ios-sim"], True),
    ("crypto-bigint with overflow checks", log_with(crypto_bigint="-C overflow-checks=on"), ["aarch64-apple-ios"], False),
    ("crypto-bigint with them in rustc's short form", log_with(crypto_bigint="-Coverflow-checks=yes"), ["aarch64-apple-ios"], False),
    ("subtle with debug assertions (and so overflow checks)", log_with(subtle="-C debug-assertions=on"), ["aarch64-apple-ios"], False),
    ("crypto-bigint not optimized", log_with(crypto_bigint="-C opt-level=0"), ["aarch64-apple-ios"], False),
    ("crypto-bigint not compiled (an earlier build's copy)", log_with(crypto_bigint=None), ["aarch64-apple-ios"], False),
    ("subtle compiled only for another target", log_with() + "\n" + log_with("aarch64-apple-ios-sim", subtle=None), ["aarch64-apple-ios", "aarch64-apple-ios-sim"], False),
    ("two copies of crypto-bigint, one with overflow checks", log_with() + "\n" + made_up("aarch64-apple-ios", "crypto_bigint", "-C overflow-checks=on"), ["aarch64-apple-ios"], False),
    ("our crate without overflow checks", log_with(satkeep_mobile="-C codegen-units=1"), ["aarch64-apple-ios"], False),
    ("our crate with them turned off", log_with(satkeep_backup="-C overflow-checks=off"), ["aarch64-apple-ios"], False),
    ("our crate not compiled", log_with(satkeep_savings=None), ["aarch64-apple-ios"], False),
    ("an empty log", "", ["aarch64-apple-ios"], False),
]


def main():
    targets = sys.argv[1:]
    if not targets:
        print(__doc__)
        return 2
    wrong = [name for name, log, ts, should_pass in SELF_TESTS if (not problems(log, ts)) != should_pass]
    for name in wrong:
        print(f"::error::check-phone-profile.py's own check gave the wrong answer: {name}")
    if wrong:
        return 1
    print(f"check-phone-profile.py: its own {len(SELF_TESTS)} checks pass")

    found = problems(sys.stdin.read(), targets)
    for line in found:
        print(f"::error::{line}")
    if found:
        return 1
    print(
        f"Phone build, for {', '.join(targets)}: {' and '.join(RELEASE_SETTINGS)} optimized with overflow checks and "
        f"debug assertions off; {', '.join(OVERFLOW_CHECKED)} with overflow checks on"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
