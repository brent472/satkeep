#!/usr/bin/env python3
"""Shows how many Swift tests ran, and fails unless every one ran and passed.

    check-tests-ran.py EXPECTED WHERE swift-test LOG
    check-tests-ran.py EXPECTED WHERE xcode SUMMARY

LOG is what `swift test` printed. SUMMARY is the JSON from
`xcresulttool get test-results summary`. If the counts can't be read, that's a
failure too.
"""

import json
import pathlib
import re
import sys


def from_swift_test(text):
    # The last line is the total, for every suite together.
    totals = re.findall(r"^\s*Executed (\d+) tests?, with (?:(\d+) tests? skipped and )?(\d+) failures?", text, flags=re.M)
    ran, skipped, failed = (int(n or 0) for n in totals[-1])
    return {"ran": ran, "passed": ran - skipped - failed, "failed": failed, "skipped": skipped}


def from_xcode(text):
    summary = json.loads(text)
    print(f"Xcode's result: {summary['result']}, on {summary['environmentDescription']}")
    return {
        "ran": summary["totalTestCount"],
        "passed": summary["passedTests"],
        "failed": summary["failedTests"],
        "skipped": summary["skippedTests"],
    }


def main():
    expected, where, kind, path = sys.argv[1:]
    expected = int(expected)
    read = {"swift-test": from_swift_test, "xcode": from_xcode}[kind]
    try:
        counts = read(pathlib.Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError, LookupError, TypeError) as error:
        sys.exit(f"::error::can't tell how many tests ran on {where}: {error!r}")
    print(f"On {where}: " + ", ".join(f"{count} {name}" for name, count in counts.items()) + f"; {expected} expected")
    if expected < 1 or counts != {"ran": expected, "passed": expected, "failed": 0, "skipped": 0}:
        sys.exit(f"::error::not every Swift test ran and passed on {where}")


if __name__ == "__main__":
    main()
