The Satochip card can now sign as DEVICE for **Savings with a beneficiary**, as well as plain Savings: Milestone 3, Part A, step 3's last bullet. This PR uses the simulated card only; Brent's test card run (`2f2817b2`) is Part A, step 5, after the signet reruns. Test networks only.

Since brief 3.43 (#47), Savings with a beneficiary is P2WSH, `wsh(or_d(multi(2, PHONE, DEVICE, HELPER), and_v(v:pkh(HEIR), older(N))))`. That's the same ECDSA signing the test cards' applet (v0.12) already does for plain Savings, so the change is in the checks, not the signing. Nothing about the shape needed a design change.

## Code

- **`check_policy`** now accepts both P2WSH shapes. It still refuses mainnet, and it refuses anything that isn't P2WSH: the Taproot version (`new_taproot`) gets the new `NotP2wsh`, "needs Schnorr signing that the card doesn't have".
- **DEVICE only, in the 2 of 3.** DEVICE's key must be exactly one of the three keys of the 2 of 3 (`sortedmulti(2,…)`, or the `multi(2,…)` that `or_d` tries first), and appear nowhere else in the script (the new `DeviceNotInTwoOfThree`).
  - `SavingsPolicy` only builds wallets like that, so this check can't fail through the library's own constructors, and no test reaches it. It's there so the card never relies on that.
  - **A card holding the wallet's HEIR key** isn't DEVICE: `NotThisCard`, after its key is read and before any signing command. (`SavingsKeys` already refuses one key in two roles.)
- **Every per-coin check is unchanged:**
  - The coin's script, rebuilt from the wallet at DEVICE's index, must equal the coin's and the PSBT's witness script. With a beneficiary, that script includes HEIR's key hash and the delay.
  - `SIGHASH_ALL` only, BIP143 over the full witness script, ECDSA normalised to low `s`, each signature checked against DEVICE's key.
  - The PSBT is changed only if every coin is signed.
- **CLI:**
  - `satkeep sign --card` works on a wallet with a beneficiary, including check-ins. The move after `add-heir` is signed under the old wallet, as before.
  - The help for `sign --card` and `card-key`, `card-key`'s output and the code comment no longer say "without a beneficiary, for now".
- **No new dependencies.** `cargo deny check` passes.

## Tests (regtest, simulated card)

| | Test |
| --- | --- |
| **Works** | `the_card_and_phone_or_helper_spend_savings_with_a_beneficiary`: card + PHONE and card + HELPER each spend, through the 2 of 3, confirmed by the node (with a card that signs high-S) |
| | `the_card_signs_the_yearly_check_in`: card + PHONE; it still passes `check_checkin`, and the node confirms it |
| **Must fail** | `the_card_alone_cant_spend_savings_with_a_beneficiary_before_or_after_the_heir_delay`: one block before the delay and 5 after, through the 2 of 3 and through the heir path. Satkeep refuses each (`TooEarly` early on the heir path, otherwise `NotEnoughApprovals`), and the node refuses each built by hand (`non-BIP68-final` early on the heir path, otherwise the script fails). |
| | `a_card_holding_the_heirs_key_signs_nothing`: `NotThisCard`, PSBT unchanged, no signing command sent |
| | `the_taproot_version_is_refused_before_the_card_is_asked_anything` (was `a_wallet_with_a_beneficiary_is_refused_for_now`): `NotP2wsh`, PSBT unchanged, no command of any kind sent to the card |
| | `a_coin_whose_script_has_another_heir_or_another_delay_is_refused`: the same PHONE, DEVICE (the card) and HELPER with another HEIR, or another heir delay. Refused both for that wallet's coin and for this wallet's coin with that script put in (`NotThisWallet`), with no signing command sent. |
| | `a_wrong_pin_signs_nothing_for_savings_with_a_beneficiary` |
| **CLI** | `a_wallet_with_a_beneficiary_is_shown_for_approval_and_then_the_card_is_looked_for` (was `…_is_refused_before_looking_for_a_card`). It ends on an empty `--pin-stdin` line, which is refused before any PIN is sent, so it's safe to run with a real card on the reader. |

- **The plain-Savings tests are unchanged** and still pass.
- **The shared regtest harness** (`satkeep-savings/tests/common`):
  - `with_heir_added` and `with_stranger_as_heir` now keep an outside DEVICE key, such as the card's, instead of swapping in a fresh one. For wallets built from fresh keys, nothing changes.
  - New `with_device_key_in(shape, …)` and `with_heir_key(…)`.

## Docs

- **The card crate's README:** what the card signs (both shapes, DEVICE only), the checks before signing, the tests, and two new assumptions: the card is never HEIR, and check-ins and moves are signed like any payment.
- **`docs/savings-segwit-heir.md`, the Satochip row:** done, with what it's tested by.
- **The CLI README.**
- **Not written yet, as asked:** `docs/satochip-signet.md`.

## Checks

- **`cargo test --workspace --all-features`** with throwaway regtest nodes: 309 passed, 6 ignored (the Speculos tests and the 61,320-block test). The card crate has 17 simulated-card tests and 13 unit tests.
  - **One flaky test on `main`, not touched here:** `satkeep-backup`'s `a_typo_or_an_answer_to_another_request_fails_the_check` failed once and passed on six reruns. One of its "wrong" answers is `answer.replace('a', "g")`, which is the right answer whenever the random answer has no `a` in it. A separate fix.
- **`cargo clippy -D warnings`** passes, with and without the `simulated-card` feature. **`cargo deny check`** passes.

## Security review

**None.** An independent review of the diff (`origin/main...HEAD`, the `/security-review` method, with its own pass to disprove each candidate, keeping only confidence 8 or higher). It dismissed:
- **A card signature used on the heir path:** a SegWit v0 signature covers the whole witness script, so DEVICE's could stand in for HEIR only if they were the same key. `SavingsKeys` refuses that, and `check_policy` requires DEVICE to appear once. The card alone can't meet the 2 of 3.
- **A coin with another HEIR or delay, or a swapped witness script:** the script is rebuilt from the wallet at DEVICE's index and must equal both the coin's and the PSBT's.
- **A `bip32_derivation` entry pointing DEVICE at another slot:** it must carry DEVICE's fingerprint and path, name DEVICE's derived key, and the script is rebuilt at that index.
- **A sighash other than the one verified:** the card signs `p2wsh_signature_hash` over the wallet's own script with `SIGHASH_ALL`. Each signature is made low-s and checked against DEVICE's key.
- **Faked amounts (SegWit v0):** the CLI runs `check_inputs` (each coin's whole previous transaction) before the card is looked for. That covers payments, check-ins and moves, and is untouched here.
- **`check_policy`'s membership and count check:** `for_each_key` visits every key, `pkh(HEIR)`'s included. Only `sortedmulti(2,…)` or `or_d` led by `multi(2,…)`, each with three keys, passes. Everything else is `NotP2wsh`.
- **A card holding HEIR's key:** `NotThisCard` before any signing command. Only key reads, on test-network paths, reach it.
- **The CLI test and a real card:** the empty PIN fails `Pin::new` before `unlock`, so no PIN or signing command is sent.
- **The harness change:** for wallets with fresh keys `device_key()` is the same key as before, so no existing forbidden-path test changed.
- **PIN or key telemetry:** none added.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
