#!/usr/bin/env bash
# Tests the Swift package on the Mac, then on an iPhone simulator. Run
# build.sh first. Each place must run every test and pass it, so a run with no
# tests in it fails.
#
#   test-swift.sh [PACKAGE]
#
# PACKAGE is the package's folder: swift/ here, unless you give another, such
# as an unpacked copy of what pack.py made.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
package=$(cd "${1:-$here/swift}" && pwd)
cd "$here"

# How many tests swift/Tests has. Change it when you add or remove one.
tests=57

results=$(mktemp -d)
trap 'rm -rf "$results"' EXIT

swift test --package-path "$package" 2>&1 | tee "$results/mac.log"
./check-tests-ran.py "$tests" "the Mac" swift-test "$results/mac.log"

# The phone key's and the card's rules, on what the package actually offers:
# nothing public can carry the chip's answer Z or a card's PIN, and no software chip key outside the tests.
rm -rf "$package"/.build/*/symbolgraph
swift package --package-path "$package" dump-symbol-graph --include-spi-symbols > "$results/graph.log"
graphs=$(ls -d "$package"/.build/*/symbolgraph)
./check-phone-key.py "$graphs" "$package/Sources/SatkeepMobile"

# The newest iPhone this Xcode has.
iphone=$(xcrun simctl list devices available --json | python3 -c '
import json, sys
devices = json.load(sys.stdin)["devices"]
print(next(d["udid"] for os in sorted(devices, reverse=True) if "iOS" in os for d in devices[os] if d["name"].startswith("iPhone")))')
(cd "$package" && xcodebuild test -scheme SatkeepMobile -destination "id=$iphone,arch=arm64" \
  -resultBundlePath "$results/simulator.xcresult" -quiet)
xcrun xcresulttool get test-results summary --path "$results/simulator.xcresult" > "$results/simulator.json"
./check-tests-ran.py "$tests" "the iPhone simulator" xcode "$results/simulator.json"
