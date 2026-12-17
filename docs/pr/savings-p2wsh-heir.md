Savings with a beneficiary moves from Taproot to P2WSH, as the approved design note ([brent472/satkeep#46](https://github.com/brent472/satkeep/pull/46), `docs/savings-segwit-heir.md`) sets out, following master brief v3.43. The reason: Satochip cards with applet v0.12 sign ECDSA but not Schnorr, so they can be DEVICE only on a SegWit v0 script. Test networks only.

**This PR includes #46's commits** (merged in, so the docs' links to the note resolve). Merge #46 first, or merge this one and close #46.

## The shapes

| | No beneficiary | With a beneficiary |
| --- | --- | --- |
| **Descriptor** | `wsh(sortedmulti(2, PHONE, DEVICE, HELPER))`, unchanged | `wsh(or_d(multi(2, PHONE, DEVICE, HELPER), and_v(v:pkh(HEIR), older(N))))` (was `tr(…)`) |
| **Signatures** | ECDSA | ECDSA, on both paths |
| **2-of-3 witness** | empty, sig, sig, script (4 items) | the same (4 items) |
| **Heir witness** | n/a | sig, HEIR's key, 3 empties, script (6 items); sequence = N |
| **Input size** (regtest, N = 61,320) | 104 vB | 112.25 vB 2 of 3, 103.25 vB heir (Taproot: 116.75 and 83.75) |
| **Exit without Satkeep** | Core, Sparrow, Electrum, Nunchuk… | Liana v15.0 and Bitcoin Core (Sparrow's parser refuses it) |

- **The script** is the one rust-miniscript's compiler picks for "2 of 3, or else HEIR after N", and Liana's P2WSH shape: 138 bytes at N = 61,320, sane, non-malleable, a signature on every path (unit-tested).
- **No new trust in the helper:** the 2 of 3 is unchanged and HEIR alone still needs the full delay. Every forbidden-path test passes on the new shape, refused by Satkeep **and** by the node.
- **SegWit v0 amounts:** a P2WSH signature covers only its own coin's amount. `check_inputs` already demanded every P2WSH coin's whole previous transaction. That now protects payments, check-ins, moves and the heir's claim on the beneficiary shape too (note, Section 10). New CLI test: a payment with a beneficiary that hides a coin's previous transaction, or understates its amount, is refused.

## What changed

- **`satkeep-savings`:**
  - `SavingsPolicy::new` builds P2WSH for a wallet with a beneficiary.
  - The Taproot version stays, tested and unused, behind `new_taproot` / `with_heir_shape(…, HeirShape::Taproot)`. Plain Savings has no Taproot version (`Error::TaprootNeedsHeir`).
  - `migrate` checks a move against the shape the signer's own settings give. A move built to the Taproot wallet is refused when the settings say P2WSH (new test).
  - The tests of Savings with a beneficiary (`allowed_paths`, `forbidden_paths`, `migrate`, `checkin`) run in both shapes through `in_both_shapes!`. The harness's `forced` and `path_used` learn the P2WSH `or_d` witnesses. The BDK pin tests pass on P2WSH too: BDK alone still finalizes delayed spends wrongly, so Satkeep's own finalizer still matters.
- **`satkeep-cli`:**
  - A wallet folder made when Savings with a beneficiary was Taproot is refused with a message to make a new wallet (test networks only, so its coins aren't real). New test.
  - `ledger-register` no longer prints a Taproot internal key; it shows the heir delay instead.
- **`satkeep-restore`,** where the note found two places that assumed "P2WSH means no beneficiary":
  - **Routing:** `is_taproot` becomes `has_beneficiary`, read from the descriptor's own rules (a relative timelock), so a P2WSH wallet with a beneficiary goes to Liana, not Sparrow.
  - **The heir's route:** `alone_after` reads HEIR's path as the second branch of P2WSH's `or_d` (`and_v(v:pkh(HEIR), older(N))`), as well as old Taproot leaves. The tamper cases (HEIR only in the 2 of 3, HEIR sharing the delayed path, a time-based delay) run in both shapes.
  - **Bitcoin Core:** both shapes are P2WSH now, so only the newest wallet's descriptors are active (Core keeps one per address type). The older one is still imported and watched.
- **`satkeep-ledger`:** the Speculos tests' beneficiary wallet is P2WSH (renamed from `taproot`). The README says the Bitcoin app needs miniscript on SegWit, which it has had since 2.1.0. CI runs 2.4.6.
- **Exit drill:** section A checks the export is `wsh(or_d(…))` and that Sparrow's parser refuses it. The witness checks are now 4 items for 2 of 3 and 6 for the heir.
- **Signet demo script:** the `taproot` step is renamed `beneficiary`.
- **Docs:**
  - the library README's paths, formats, script and tests sections;
  - the Ledger, restore and CLI READMEs;
  - the root README, `milestone-1-status.md` and `backup-format.md`.
  - The October signet, Ledger and exit-drill runs were Taproot. They stay as history, marked for rerunning.
- **Not changed:** `satkeep-backup` (descriptors are opaque text), the fuzz targets (they build through `SavingsPolicy`, so they fuzz the new shape), and plain Savings.

## Checks

- **`cargo test --workspace`** with throwaway regtest nodes: 34 suites, 276 passed, 0 failed. 6 ignored: the Speculos tests (CI) and `default_delays`.
- **`default_delays`** (the real 61,320-block heir delay, on P2WSH), run with `--include-ignored`: passed. HEIR alone opens at exactly 61,320 confirmations, not one before (629 s on regtest).
- **`cargo clippy -D warnings`** (workspace and fuzz crate) and **`cargo deny check`** pass.
- **CI** runs the exit drill (Liana and Core on the new shape) and the Speculos tests (the Ledger registering and signing it).

## What Brent reruns by hand, after merging

Only the half with a beneficiary (the note's Section 9). Plain Savings didn't change, so its runs stand.
1. **The signet demo,** `move`, `beneficiary` and `heir`: rows 4–8, about three hours.
2. **The Ledger on signet,** steps 10–12: register the P2WSH wallet (4 keys, no `dummy`), a payment with Ledger + HELPER, the rest back with Ledger + PHONE.

The card's signet run for this shape is Part A, step 5, after the card PR.

## Security review

**None.** An independent reviewer (a separate agent, using the `/security-review` method and a separate false-positive pass) read the code diff (`origin/main...HEAD`, not counting the design note, which #46 reviewed). Nothing reached confidence 8. What it checked and dismissed:
- **Previous transactions on the new shape:** `check_inputs` decides from each coin's own script (`is_p2wsh`), not the policy, so it covers every Savings coin. It runs in `sign` (key file and Ledger), `broadcast`, `check_checkin` and `check_move`. Tests cover a missing, wrong or understated previous transaction with a beneficiary.
- **The move's shape** comes from the signer's own settings (`Config::move_target` → `wallet_with_heir`), never the PSBT, and the descriptors must match exactly.
- **The restore tool's heir route** (`alone_after`) accepts only a top-level `or_d` whose second branch is exactly `and_v(v:pk|pkh(HEIR),older(N))`, with HEIR's xpub, fingerprint and origin. It reports these as offering nothing: nested `or_d`, `or_i`/`or_c`, `sh(wsh())`, HEIR only in the 2 of 3, and HEIR sharing the branch. A time-based delay is refused. `or_d`'s first branch can always be dissatisfied without a signature, so it can't block the heir.
- **Routing by `has_beneficiary`:** a wrong route only picks the wrong app, which then refuses the wallet. The Sparrow file is public keys only.
- **No single key without a delay:** HEIR isn't in the `multi`, and its branch carries CSV. The node-level forbidden-path tests run in both shapes.
- **Output:** the new CLI messages and the contrib scripts print no key material.
- **The empty-signature dissatisfaction of `multi`** is covered by NULLFAIL, a relay rule (note, Section 1). A third party could change only witness data, never where coins go.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
