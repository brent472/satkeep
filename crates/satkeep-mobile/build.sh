#!/usr/bin/env bash
# Builds satkeep-mobile for the iPhone and puts the Swift package in swift/
# together. Needs a Mac with Xcode and Rust; CI runs it on every pull request.
# It publishes nothing.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

# The iPhone, its simulator, and the Mac, for `swift test`.
phone=aarch64-apple-ios
simulator=aarch64-apple-ios-sim
mac=aarch64-apple-darwin
# The lowest versions the package supports; the same as in swift/Package.swift.
export IPHONEOS_DEPLOYMENT_TARGET=16.4 MACOSX_DEPLOYMENT_TARGET=13.0

# The phone key's random bytes must come from the phone's own source.
# getrandom only uses another one if the build sets getrandom_backend, so
# refuse any build that does: docs/phone-key-lock.md, "Randomness". The
# crate's build.rs refuses it from anywhere Cargo reads it; this is a second,
# earlier check of the usual places.
if printf '%s\n' "${RUSTFLAGS:-}" "${CARGO_ENCODED_RUSTFLAGS:-}" | grep -q getrandom_backend ||
  grep -rqs getrandom_backend ../../.cargo "${CARGO_HOME:-$HOME/.cargo}/config" "${CARGO_HOME:-$HOME/.cargo}/config.toml"; then
  echo "getrandom_backend is set: the phone key must use the phone's own random source" >&2
  exit 1
fi

# The library says which commit it came from, so that has to be true.
if [ -n "$(git status --porcelain)" ]; then
  echo "commit your changes first: the library names the commit it was built from" >&2
  exit 1
fi
SATKEEP_COMMIT=$(git rev-parse HEAD)
export SATKEEP_COMMIT

target_dir=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
library() { echo "$target_dir/$1/phone/libsatkeep_mobile.a"; }

# The settings each crate was really compiled with, from the rustc commands
# cargo prints (-v): the RustCrypto crates and subtle with Cargo's release
# defaults, our crates and every other with overflow checks (README.md,
# "Overflow checks and constant time"). Each target's phone build starts from
# clean, so every crate's command is in the log. (`cargo clean --profile phone
# --target` leaves that folder's crates in place.)
build_log=$(mktemp)
metadata=$(mktemp)
trap 'rm -f "$build_log" "$metadata"' EXIT
cargo metadata --locked --format-version 1 >"$metadata"
for target in "$phone" "$simulator" "$mac"; do
  rm -rf "${target_dir:?}/$target/phone"
  # Without colour, so the log reads the same whatever CARGO_TERM_COLOR says.
  if ! cargo rustc -p satkeep-mobile --lib --crate-type staticlib --profile phone --target "$target" --locked -v --color never >>"$build_log" 2>&1; then
    tail -n 60 "$build_log" >&2
    exit 1
  fi
done
./check-phone-profile.py "$metadata" "$phone" "$simulator" "$mac" <"$build_log"

package=swift/Sources/SatkeepMobile
rm -rf swift/build "$package/Generated" "$package/Resources"
mkdir -p swift/build/headers "$package/Generated" "$package/Resources"

# From the built library itself, so the Swift matches what's in it.
cargo run -p satkeep-mobile-bindgen --locked -- generate --no-format --language swift --out-dir swift/build/generated "$(library "$mac")"
mv swift/build/generated/satkeep_mobile.swift "$package/Generated/"
# Only the package's own SatkeepPhoneKey may call the phone key's Rust calls.
./internal-phone-key.py "$package/Generated/satkeep_mobile.swift"
mv swift/build/generated/satkeep_mobileFFI.h swift/build/headers/
mv swift/build/generated/satkeep_mobileFFI.modulemap swift/build/headers/module.modulemap
rmdir swift/build/generated

./check-calls.py "$package/Generated/satkeep_mobile.swift" "$(library "$phone")" "$(library "$simulator")" "$(library "$mac")"

xcodebuild -create-xcframework \
  -library "$(library "$phone")" -headers swift/build/headers \
  -library "$(library "$simulator")" -headers swift/build/headers \
  -library "$(library "$mac")" -headers swift/build/headers \
  -output swift/build/SatkeepMobileFFI.xcframework

cp ../satkeep-savings/reference/savings-addresses.json "$package/Resources/"

# The licences of everything in the library, to travel with it.
./notices.py swift/build "$phone" "$simulator" "$mac"

# A static library isn't linked until an app uses it, so link the iPhone's
# here: anything missing shows now, and so does what it adds to the app.
xcrun --sdk iphoneos swiftc -O -emit-library -target "arm64-apple-ios$IPHONEOS_DEPLOYMENT_TARGET" \
  -module-name SatkeepMobile -I swift/build/headers -Xlinker -dead_strip \
  "$package/Generated/satkeep_mobile.swift" "$(library "$phone")" -o swift/build/linked.dylib
xcrun strip -x swift/build/linked.dylib
echo "Linked for the iPhone, from $SATKEEP_COMMIT:"
echo "  adds $(stat -f %z swift/build/linked.dylib) bytes to the app; the library file is $(stat -f %z "$(library "$phone")")"
rm swift/build/linked.dylib
