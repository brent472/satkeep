#!/usr/bin/env bash
# The crates the iPhone app will use must not bring in a desktop device
# library, the node client, UniFFI's generator or a simulated card or device. Reads Cargo's own
# answer for each crate built on its own, with its default features and
# without its test dependencies; compiles nothing.
set -euo pipefail

crates=(satkeep-savings satkeep-satochip satkeep-mobile)
# Not for the phone: desktop device libraries, the node client, SQLite, and
# UniFFI's generator, which only runs at build time.
unwanted='^(pcsc|pcsc-sys|hidapi|async-hwi|rpassword|bitcoincore-rpc|bdk_bitcoind_rpc|rusqlite|libsqlite3-sys|uniffi_bindgen|basic-toml) '
simulated='simulated-(card|device)'

failed=0
for crate in "${crates[@]}"; do
  # Every target, so an iPhone-only or desktop-only dependency shows too.
  # One line per crate: "name vX.Y.Z (path) feature,feature".
  tree=$(cargo tree --locked -p "$crate" -e normal,build --target all --prefix none --no-dedupe -f '{p} {f}' | sort -u)
  # Guard against an empty or wrong answer passing as clean.
  grep -q "^$crate v" <<< "$tree" && grep -q '^bdk_wallet v' <<< "$tree" || { echo "::error::cargo tree gave no usable answer for $crate"; exit 1; }
  if found=$(grep -E "$unwanted|$simulated" <<< "$tree"); then
    echo "::error::$crate brings in what the phone must not have:"
    echo "$found"
    failed=1
  else
    echo "$crate: $(wc -l <<< "$tree") crates, none unwanted, nothing simulated"
  fi
done
exit "$failed"
