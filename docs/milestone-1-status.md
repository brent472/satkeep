# Milestone 1: where it stands

Status on 29 October 2026, after the signet run, the Sparrow import and the Ledger test on signet. The milestone itself is [`milestone-1.md`](milestone-1.md). This page says, for each item, whether it's **done** or **left**, then lists the open decisions. Test networks only throughout.

## The milestone's items

### Build

| # | Item | Status | Where |
| --- | --- | --- | --- |
| 1 | **The Savings policy in miniscript, both shapes:** plain 2 of 3 (`wsh(sortedmulti(2,PHONE,DEVICE,HELPER))`), and Taproot with HEIR after the heir delay (P2WSH since brief 3.43: `docs/savings-segwit-heir.md`) | **Done** | `satkeep-savings` (#6) |
| 1a | The heir delay is configurable, with a configurable minimum | **Done** | #6, #7 |
| 1b | Adding a beneficiary moves Savings in one payment, and each signer checks the move against its own settings | **Done** | #7 |
| 1c | The device-only path is gone (brief 3.8) | **Done** | #6 |
| 2 | **The command-line tool** (`satkeep`, BDK and rust-miniscript): create, receive, build, sign with any 2 keys, broadcast | **Done** | `satkeep-cli` |
| 2a | Keys come from 12-word BIP39 phrases, never on the command line | **Done** | #3 |
| 3 | **Check-in** with a beneficiary, which must run sooner than the heir delay | **Done** | `checkin` (#6) |
| 3a | **The payment rule:** payments and refills also spend the coins due for a check-in | **Done** | #9 |
| 4 | **Leave without Satkeep:** export, import into Liana or Sparrow, spend with no Satkeep code | **Done** for Liana and Bitcoin Core (regtest) and Sparrow (signet, by hand) | See below |

**Leaving without Satkeep, in detail:**
- **Done:**
  - **Liana and Bitcoin Core:** the exit drill imports both shapes and spends every path on regtest, on every PR that touches what it runs and every week ([`exit-drill.md`](exit-drill.md)). It's a required check.
  - **Sparrow, by reading its code:** Sparrow's descriptor parser accepts the plain shape, and the drill checks the export against a port of it on every run.
  - **Sparrow, in the real app, by hand,** on 25 October: Sparrow 2.5.5 on Windows imported Savings with no beneficiary on signet, matched Satkeep's addresses, took PHONE's and DEVICE's 12 words, and signed a 2-of-3 payment with no Satkeep code ([`exit-drill.md`](exit-drill.md), table B; [`signet-demo.md`](signet-demo.md), row S). The exit guide's Step 4b now follows Sparrow's real screens.
  - **The restore tool:** `satkeep-restore` unlocks the exit kit with the second key, and hands Savings to Liana, Sparrow or Bitcoin Core (#22–#24, #26).
- **Left:**
  - **The Liana desktop app, by hand.** Windows has no `liana-cli`, so on Windows the way out is Liana's desktop app, and nobody has tried it yet. It's also a manual check. I can write its steps once you want to do it.
  - **Leaving through Liana and Bitcoin Core on signet.** The drill does it on regtest only (`exit-drill.md`, "Not done yet").

### Tests

| Item | Status |
| --- | --- |
| Each allowed path spends, in both shapes, and the heir after the delay | **Done** on regtest |
| Each forbidden case fails: one key alone at any age, the heir too early, any single key with no beneficiary | **Done** on regtest |
| The check-in starts the heir delay over; Savings with no beneficiary has no check-in | **Done** on regtest |
| The full-length heir delay (61,320 blocks), skipped by a plain `cargo test` and not run in CI | **Passed** on 24 October, on this PC (`the_default_heir_delay_opens_at_exactly_61320_confirmations`, about 12 minutes) |
| One demo on signet | **Done** again on 25 October with the renamed `satkeep`, blocks 327,923–327,965: every allowed path in both shapes, HEIR alone refused until the heir delay, plus the Sparrow payment ([`signet-demo.md`](signet-demo.md)). The first run, on 23–24 October, was before the rename. Savings with a beneficiary was run again in its P2WSH shape (brief 3.43) on 17 December, blocks 335,668–335,686. |

### Done when

| Box | Status |
| --- | --- |
| All tests pass on regtest | **Ticked.** All of them pass in CI on every PR. The full-length test, which CI doesn't run, was run locally on 2026-10-24 and passed (see Tests). |
| Signet demo transaction for each allowed path | **Ticked.** Run again with `satkeep` on 25 October. The with-a-beneficiary paths were run again in P2WSH on 17 December. |
| Exit through Liana or Sparrow works with no Satkeep code | **Ticked:** Liana on regtest (the drill), and Sparrow in the real app on signet (25 October). |
| README has a diagram of the spending paths | **Ticked** (#10) |
| One experienced Bitcoin developer has reviewed the policy | **Left.** It needs a reviewer (decision 1). |

### Done along the way

These weren't in the milestone's list, but were needed for it:
- **The security baseline:** cargo-deny, fuzzing (six targets now), CI on every PR, and a security review before each PR (#2).
- **The phone key backup:** research, the format, and the exit kit (#4, #14). The prototype uses a simulated security device.
- **The restore tool,** steps 1–5 of [`restore-tool.md`](restore-tool.md), section 9:
  - the plan (#8);
  - the format (#14);
  - unlock and export (#22);
  - the heir's route (#23);
  - the easy routes (#24);
  - the old-phone second key (#26).
- **RustCrypto on one current generation, Rust 1.87,** and wiping inside the libraries (#25, #27).
- **The draft exit guide** for family and helpers ([`exit-guide.md`](exit-guide.md)).
- **A Ledger as DEVICE, step 1:** a Ledger running Bitcoin Test approves Savings payments (#31). It's tested against Ledger's emulator in CI, and passed with a real Nano X on signet on 29 October, and again in the P2WSH shape on 18 December (below).

## Open decisions

1. **An outside Bitcoin reviewer.**
   - **What they'd review:** the policy and every placeholder:
     - the heir delay, 61,320 blocks;
     - its minimum, 26,280;
     - the check-in interval and margin, 52,560 and 8,760;
     - the payment rule's window, 8,760;
     - the test derivation path `m/87'/1'/0'`;
     - 12 words with no passphrase.
   - **Needs you:** to choose who. It's the milestone's last box.
2. **An outside cryptographer** for the backup format ([`backup-format.md`](backup-format.md), section 7), before launch. Needs you: to choose who, and when.
   - **Also the phone key's lock in the app** (added 20 December 2026, at the app reviewer's request). The app locks the phone key to the iPhone's secure chip with the second phone's construction (`backup-format.md`, 3.4). That's a new use of it: the phone key is opened at every use, not once at a restore. The design note is private for now. The public write-up of the lock, its steps and its byte layout, comes to this repo with the step's code in `satkeep-mobile`. With it goes one question: whether to lock the key again after every use, so the chip's answer works only once. The app's reviewer said not now: it would mean a Keychain write at every payment, and it doesn't help against malware already on the phone.
   - **Also the card in the app** (added 22 December 2026): the PIN's way through the phone, from iOS's field to Rust as two numbers; and checking that a card is genuine, which is needed before real bitcoin and isn't built. The calls are in [`satkeep-mobile`'s README](../crates/satkeep-mobile/README.md).
3. **Trezor support** (restore plan step 6, D6). It needs your OK to download the Trezor emulator (`trezor-user-env`, on GitHub's runners only) and for any new dependency.
4. **The restore tool's releases:** where people download it, and the signing key they check it against. The exit guide marks this *to be decided*.
5. **The everyday pocket's descriptor** (brief 3.11). The kit format leaves room for it, but its exact form comes with the pocket's design.
6. **Comes with the app, noted so it isn't lost:**
   - how the second phone reads the unlock request (scanned or typed);
   - a check that iPhones and Android phones give the same shared value for the old-phone unlock (`backup-format.md`, section 7);
   - the helper-assisted claim's wait (placeholder 3 months);
   - the recovery contact's unlock, which the format reserves but nothing builds yet.
7. **A small GitHub setting:** the `Ledger (Speculos)` check (#31) isn't in the "Protect main" ruleset's required checks. All six fuzz targets, the drill and CodeQL are. Adding it is in the repository's Settings, under Rules; it skips in seconds when nothing it uses changed.

## The signet run and the Sparrow import: done

You did both on 25 October, on your Windows PC, with the step lists this page had (they're in the git history).

- **The signet run:** every allowed path in both shapes, with the renamed `satkeep`, signed by fresh test keys; HEIR alone refused through 10 confirmations, then spent at the heir delay. All 11 transaction IDs are in [`signet-demo.md`](signet-demo.md).
- **The faucet's extra coins:** it sent about 0.06 signet BTC, so 0.06 went back to its address before the move (row R there). Only about 55,000 sats went to the unspendable address.
- **The Sparrow import:** passed (above). It showed where the written steps differed from Sparrow's screens; the exit guide's Step 4b now follows the real ones:
  - Sparrow was already installed, per user, in `%LOCALAPPDATA%\Sparrow`; it was updated from 2.4.2 to 2.5.5.
  - The first start on signet shows welcome screens, and **Configure Server** at their end opens the Server settings. Sparrow found Bitcoin Core's data folder itself.
  - Importing needs a start date before **Create Wallet** works.
  - **Mnemonic Words (BIP39)** starts at 24 words; Satkeep's keys need **Use 12 Words**.
  - The words go in with **Create Keystore**, then **Import Keystore**, with the path already filled in. There's no "Show Derivation..." step unless the path changes.

## The Ledger on signet: done

You ran [`ledger-signet.md`](ledger-signet.md) on 29 October, on `main`, with a real Ledger Nano X and Bitcoin Test 2.5.1. Every step worked as written; the results are in [`ledger-signet.md`](ledger-signet.md#results). You ran the with-a-beneficiary steps again in the P2WSH shape (brief 3.43) on 18 December, and they passed. October's Taproot steps below are history.

- **Without a beneficiary:** the Ledger showed and gave its key, and registered the wallet. The Ledger plus PHONE paid ([`40a16019…3b619`](https://mempool.space/signet/tx/40a1601992561bfcda9554502490cdd6d2a05ce37aea775a30cabccf57f3b619)), and the Ledger alone was refused.
- **Adding a beneficiary:** the Ledger approved the move ([`1daacb8c…35ef9`](https://mempool.space/signet/tx/1daacb8c129c1f859c8be9e394c32df8ea92c95f5200e6cdf5f70cfe50935ef9)) and registered the new wallet. The Ledger plus HELPER paid from it ([`bb9820c4…32a9b`](https://mempool.space/signet/tx/bb9820c41962315c23dc8e0501c7627c69ca5dda1c60b0e8399c1ea371332a9b)).
- **The rest went back to the faucet** ([`0f8368fc…f145e`](https://mempool.space/signet/tx/0f8368fc347fcce1a137623df170174d049b6fc0af4a949cadd5b467873f145e)).
- **One change to the steps:** pasted commands twice ran together onto one line in PowerShell, so the guide now says to paste one command at a time, on an empty prompt.
