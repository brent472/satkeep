**Milestone 3, Part C, step 2: the first two pieces in this repo.** The desktop card-reader library becomes optional, and there's now a reference file the iPhone app's addresses can be checked against. No wallet rule changes, and nothing here is built for the iPhone yet.

## What changed

**1. `pcsc` is optional.**
- `satkeep-satochip` has a new feature, `card-reader`, off by default. `PcscReader` and `Card::connect` need it.
- `satkeep-cli` turns it on, so `card-key` and `sign --card` work as before.
- `Card::open`, the secure channel and every check before signing are in both builds. The app will bring its own `Transport`, over NFC, in step 4.

**2. The reference file,** `crates/satkeep-savings/reference/savings-addresses.json`, written by `tests/reference.rs`:
- **Wallets:** three sets of keys × both shapes × 40 addresses = 240, with each descriptor. On signet, with the placeholder heir delay (61,320 blocks).
- **Refused:** the five setups in the wallet rules note's phone check, each with its reason.
- **Public keys only.** They come from BIP39's published test phrases, which stay in the test.

**3. CI:**
- **The file must be exactly what `satkeep-savings` gives,** or the regtest job fails. It can't be rewritten in CI.
- **Bitcoin Core must derive all 240 addresses** from the file's descriptors, in the same job. This uses none of our code to derive them.
- **`check-phone-crates.sh`** fails if `satkeep-savings` or `satkeep-satochip`, built on its own, brings in a desktop device library, the node client, SQLite, or a simulated card or device. `satkeep-mobile` joins the list when it exists. It runs before the desktop libraries are installed, and so does a clippy run of those two crates.

## Please check

- **What the file doesn't prove.** If a Savings rule were wrong, the file would be wrong the same way, and Core would still agree with its descriptors. The spending tests check the rules; the file only shows that other code follows the same ones. So a change to the file needs a careful read. The crate's README says this.
- **Two minimum-delay checks.** `SavingsPolicy::new` alone accepts an heir delay of 1 block. The test therefore runs `HeirDelayRules::DEFAULT` as well, as `satkeep-mobile` will.
- **Networks.** The file has signet addresses, and the test node is on regtest, which writes addresses differently. So the test compares the scripts, not the text.

## Tests

- **`cargo test --workspace --all-features`** with throwaway regtest nodes: 315 passed, 6 ignored (the Speculos tests and the 61,320-block test). Five are new, in `satkeep-savings/tests/reference.rs`.
- `cargo build`, `cargo clippy -D warnings` (the workspace, the fuzz targets, and the two phone crates on their own) and `cargo deny check` pass.

**Broken on purpose, to see each check fail:**

| Change | Result |
|---|---|
| One address in the file swapped for another wallet's | Three tests fail, Core's among them |
| Two keys swapped in the beneficiary shape, in the code | The file no longer matches: fails |
| `card-reader` on by default | `check-phone-crates.sh` fails, naming `pcsc` |
| `simulated-card` or `simulated-device` on by default | `check-phone-crates.sh` fails, naming it |
| Writing the file with `CI` set | Refused |

**Not tested:** the crates haven't been compiled for iPhone; that's the next PR. I haven't run a real card either. The code that talks to the reader didn't change, only when it's included.

## Dependencies

None added, and `Cargo.lock` is unchanged.

## Security review

None. Findings looked for:
- The file and the logs hold no private key or phrase; a test checks the file, and a mismatch prints only a line number.
- The phrases in the test are BIP39's published ones, which `CLAUDE.md` allows.
- No check before signing depends on the new feature.
- The CI script takes no outside input, and the workflow's permissions are unchanged.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
