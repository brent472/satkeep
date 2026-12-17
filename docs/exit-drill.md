# Exit drill: leave Satkeep without Satkeep

Milestone 1, step 4. Can someone holding the Savings keys and the wallet descriptor get their bitcoin out using only independent, open-source software, if Satkeep disappears?

**Yes, on regtest, for both shapes of Savings:**

| Shape | Exits checked | Paths |
| --- | --- | --- |
| **With a beneficiary:** `wsh(or_d(multi(2, PHONE, DEVICE, HELPER), and_v(v:pkh(HEIR), older(N))))`, P2WSH since brief 3.43 (Taproot in the October runs below) | **Liana** v15.0, and **Bitcoin Core** 31.1 alone | Any 2 of 3 at any time; HEIR alone once its delay has passed, refused one block early; DEVICE alone never |
| **No beneficiary yet:** `wsh(sortedmulti(2, PHONE, DEVICE, HELPER))`, the standard P2WSH multisig format | **Bitcoin Core** 31.1 alone end to end; the export checked against **Sparrow**'s descriptor parser on every run, and imported and spent in the real **Sparrow** 2.5.5 on signet, by hand (2026-10-25) | Any 2 of 3 at any time; no single key ever |

- **Why two formats:** Liana refuses a policy with no timelocked path, while the standard P2WSH multisig format is read by Bitcoin Core, Sparrow, Electrum, Nunchuk and others. See [Why these formats](../crates/satkeep-savings/README.md#why-these-formats).
- **Savings with a beneficiary moved from Taproot to P2WSH** (brief 3.43, [`savings-segwit-heir.md`](savings-segwit-heir.md)), so Satochip cards that sign only ECDSA can be DEVICE. The drill now checks the P2WSH shape: Liana v15.0 takes P2WSH miniscript, and Sparrow's parser refuses it (checked on every run). The results below are from October 2026, on the Taproot shape; the drill's run on the P2WSH change is in its pull request.
- **The card-only path** (DEVICE alone after 9 months) was removed in brief 3.8, so it's no longer drilled, except to show DEVICE alone is refused.

## Result

From [run 40100414377](https://github.com/brent472/satkeep/actions/runs/40100414377) of the `Exit drill` workflow on 2026-10-24, after the rename to Satkeep, Ubuntu 24.04, with keys made from 12-word recovery phrases and a 20-block heir delay. All 17 checks passed, the same as [run 40025126932](https://github.com/brent472/satkeep/actions/runs/40025126932) on 2026-10-23 under the old name. (Earlier runs, [40004699830](https://github.com/brent472/satkeep/actions/runs/40004699830) and 39960059017 in the private archive, drilled the old single shape with the card-only path.)

**A. With a beneficiary (Taproot, in these October runs)**

| Check | Liana v15.0 | Bitcoin Core 31.1 alone |
| --- | --- | --- |
| Signs with each holder's recovery phrase | ✅ Liana's own signer (`HotSigner`) reads the phrase | ✅ from a `tprv` made from the phrase with Python's standard library; Core's key fingerprints match Satkeep's public keys |
| Imports the descriptor from `satkeep export` | ✅ | ✅ |
| Same addresses as Satkeep (first 5 receive and change) | ✅ | ✅ |
| 2 of 3 keys | ✅ PHONE + HELPER | ✅ PHONE + DEVICE |
| HEIR alone, one block early (19 of 20) | ✅ refused: *"Coin … is not recoverable with timelock '20'"* | ✅ the node refuses it: `non-BIP68-final` |
| HEIR alone at exactly 20 confirmations | ✅ | ✅ |
| DEVICE alone, past every delay (21 confirmations) | — | ✅ refused: Core can't complete the spend. There is no card-only path. |

**C. The restore tool (`satkeep-restore`)**, from [run 40127302040](https://github.com/brent472/satkeep/actions/runs/40127302040) on 2026-10-24, on a kit made by the test-only `make_test_kit` example with a simulated second key (standing in for the app):

| Check | Result |
| --- | --- |
| `satkeep-restore liana` unlocks the kit and gives the descriptor with a beneficiary | ✅ the same as `satkeep export` |
| A Liana on that output sees the same coins as Bitcoin Core | ✅ 4 coins |
| `satkeep-restore sparrow` writes Savings with no beneficiary in the form Sparrow imports | ✅ the same as `satkeep export`, and it passes the Sparrow-parser check below. That descriptor was also imported into the real Sparrow by hand, on signet (B below). |
| The heir's route (`satkeep-restore heir`, HEIR's words and the kit's plain setup, no second key) | ✅ says UNVERIFIED and offers only the wallet with HEIR |
| A Liana on the heir's route's output: HEIR alone one block early | ✅ refused: *"… is not recoverable with timelock '20'"* |
| …and HEIR alone at exactly 20 confirmations, signed by Liana's own signer | ✅ |

The coin the heir claims is made in the drill with 2 of 3, so its age starts in the drill; the claim itself uses only HEIR's key, through Liana.

**B. No beneficiary yet (P2WSH)**

| Check | Result |
| --- | --- |
| The export is `wsh(sortedmulti(2, …))`, with no timelock | ✅ |
| Sparrow could import it | ✅ The export matches the patterns Sparrow 2.5.5's descriptor parser uses (`drongo`'s [`OutputDescriptor.java`](https://github.com/sparrowwallet/drongo/blob/e1c26413e4973752c9d7d43e37e39b411f21b48c/src/main/java/com/sparrowwallet/drongo/OutputDescriptor.java#L28-L34), ported in `drill.py`): `wsh(sortedmulti(k, …))`, every key an xpub with a `[fingerprint/path]` origin and a `<0;1>/*` step, and a checksum. A format check, run by the drill; the next row is the real app. |
| Sparrow 2.5.5 itself, by hand, on signet (2026-10-25) | ✅ It imported `satkeep export`'s file as an output descriptor, showed the same first receive addresses as Satkeep and Bitcoin Core, and took PHONE's and DEVICE's 12 words at `m/87'/1'/0'` with their fingerprints and xpubs unchanged. It then signed a 2-of-3 payment back to Savings with those two keys alone: [`8622625d…851da`](https://mempool.space/signet/tx/8622625da9060835a29c62182ac95612b16c93a15620c6d2c7aa4324b50851da), block 327,928. Satkeep saw the result, and then spent a coin Sparrow had made. See [`signet-demo.md`](signet-demo.md), row S. |
| Bitcoin Core derives the same first 5 addresses as `satkeep address` | ✅ |
| PHONE, DEVICE or HELPER alone, with a 20-block sequence on a coin over 100 blocks old | ✅ each refused: Core can't complete the spend |
| 2 of 3 keys (PHONE + DEVICE), Bitcoin Core alone | ✅ |
| Liana | Not attempted. Liana v15.0 refuses any policy with no timelocked path: *"A Liana policy requires at least one recovery path."* ([`analysis.rs`](https://github.com/wizardsardine/liana/blob/v15.0/liana/src/descriptors/analysis.rs#L41)). An earlier run on this branch confirmed it refuses a Taproot 2-of-3 too. |

**Checking how each spend went through.** The script checks that every spend was mined, and which path it used:
- **2-of-3 spends, both shapes (P2WSH):** CHECKMULTISIG's empty item, two signatures and the script (4 items), and the input sequence carries no delay.
- **The heir spend (P2WSH):** HEIR's signature and key, three empty items that fail the 2 of 3 without failing the script, and the script (6 items), and the input sequence is exactly the delay.
- (In Taproot, until brief 3.43: 5 items for a 2-of-3 spend, 3 for the heir's.)

**Liana and the network agree to the block.** Liana refuses at 19 confirmations and spends at 20, the same as the node's own rule. It's neither stricter nor looser.

**No key material reached the log, and nothing was masked.** Both scans passed: the drill's output held nothing from any of the run's four phrases (at most 3 BIP39 words in a row), and the whole job log had no extended private key and at most 5 BIP39 words in a row (a phrase is 12).

## What "without Satkeep" means here

Satkeep runs only at the very start:
- `satkeep keygen` makes four fresh test keys, each saved as a 12-word recovery phrase.
- `satkeep create` and `satkeep export` produce the two descriptors: one wallet with a beneficiary and one with none, from the same keys.

After that, no Satkeep code runs. The holders' recovery materials are that descriptor and their recovery phrases:
- **Liana** (`lianad`, through its JSON-RPC interface; see [Talking to Liana](#talking-to-liana)) watches the wallet, builds every spend (`createspend` for 2-of-3, `createrecovery` for the delayed paths), adds the signatures (`updatespend`), finalizes and broadcasts (`broadcastspend`).
- **Liana's own signer** signs Liana's spends. Liana's JSON-RPC interface has no signing command, so [`contrib/exit-drill/satkeep_sign.rs`](../contrib/exit-drill/satkeep_sign.rs), a few lines around `liana::signer::HotSigner` (the signer the Liana app uses), reads each holder's phrase from their key file and signs. It's built from Liana's signed v15.0 source, inside Liana's tree, with Liana's own `Cargo.lock`.
- **Bitcoin Core alone** does the same spends a second time, with no Liana, and is the exit for the P2WSH shape:
  - a watch-only wallet with the public descriptor builds the spend (`walletcreatefundedpsbt`, with the delay as the input's sequence for the heir path)
  - the holders' wallets sign it. Core can't read a recovery phrase, so the script turns each phrase into a master key (`tprv`) with Python's standard library, following BIP39 and BIP32, separately from Satkeep's and Liana's code. It then checks Core sees the same key fingerprint as Satkeep's public key.
  - `finalizepsbt` and `sendrawtransaction` finish and send it

The Python script [`contrib/exit-drill/drill.py`](../contrib/exit-drill/drill.py) only runs these commands and checks their results. It has no wallet logic of its own.

### Talking to Liana

**The drill sends its requests to `lianad`'s JSON-RPC socket itself, not through `liana-cli`.**
- **Why:** `liana-cli` v15.0 has a read bug that makes it wait forever, now and then, for a reply that has already fully arrived. It hung about one drill run in six (5 of 30 copies in PR #16).
- **The bug,** in [`lianad/src/bin/cli.rs`](https://github.com/wizardsardine/liana/blob/v15.0/lianad/src/bin/cli.rs#L130-L163):
  - after a partial read, `trimmed()` shrinks the buffer to what has arrived;
  - if the next read fills that buffer exactly, the client grows it and reads again without trying to parse;
  - `lianad` sends no newline after a reply and keeps the connection open, so when those were the reply's last bytes, nothing more comes.
  - A draft report for Liana is in [`docs/pr/liana-cli-read-hang.md`](pr/liana-cli-read-hang.md). It hasn't been posted.
- **Result:** with this change, 20 of 20 copies passed, including 100 `getnewaddress` calls.
- **It's still Liana:** the drill uses Liana's own daemon and its documented JSON-RPC interface, exactly as `liana-cli` does, just with a reader that waits for a complete reply. The Liana app that people actually run doesn't use `liana-cli`.
- **How the drill talks to it:** one connection per call. It sends the request and a newline, then reads until what has arrived decodes as one complete JSON object with its id (`json.JSONDecoder.raw_decode`), within the 60-second timeout. An error from `lianad` fails the drill with Liana's own message.
- **The sync check is real now.**
  - The drill mines a block before starting Liana, so the node leaves initial block download.
  - It waits until Liana reports `sync` 1.0 and its block height reaches the node's tip.
  - Before, at block 0, the height check passed on its own (0 ≥ 0) while Liana's sync was still 0.

## How it's run

[`.github/workflows/exit-drill.yml`](../.github/workflows/exit-drill.yml) runs on its own:
- **every week** (Mondays, 06:17 UTC), **on every push to `main`**, and **by hand**: always the full drill;
- **on every pull request**, so its `drill` job always reports and can be a required check.

**On a pull request, the first step decides whether the full drill runs.**
- **How it decides:** from `git diff --no-renames --name-only` against the merge base with the PR's base branch, so a file moved out of a drill path still counts by its old path. It doesn't use the API's file list, which is capped.
- **What counts:** the full drill runs if anything changed under `crates/`, `contrib/exit-drill/`, `.github/exit-drill/` (the pinned keys), `.github/scripts/` (the Bitcoin Core download it uses) or `.cargo/` (Cargo settings), or in `Cargo.toml`, `Cargo.lock`, `rust-toolchain*` or the workflow itself.
- **Otherwise** the job passes in seconds, and its summary says "No drill paths changed: skipped". The scan-log job is skipped too, since nothing ran.
- **Concurrency:** a newer push to the same PR cancels that PR's drill still running. On main, a running drill is never cancelled, and the next one waits.
- **When in doubt, it runs:** if the merge base or the file list can't be found, or the list is empty, it runs the full drill.

It was manual-only at first, and broke unnoticed when the minimum heir delay and the refresh window were added (PRs #7 and #9); it was fixed in PR #12. GitHub emails the workflow's owner when a scheduled run fails, and turns off schedules in a repo with no activity for 60 days.

It can also be run by hand: Actions → *Exit drill* → *Run workflow*, or from a terminal:

```bash
gh workflow run exit-drill.yml
```

It runs on a GitHub-hosted Ubuntu machine with a fresh regtest node. Keys are generated inside the run and thrown away with the machine.

**Hangs fail fast:**
- **Each command** the drill runs (`bitcoin-cli`, `bitcoind`, Liana's signer, `satkeep`), and each request to `lianad`, gets 60 seconds. Then the drill fails with a message naming it, such as "lianad createspend didn't finish within 60 s".
- **The message never includes** the command's other arguments, its input or its output, any of which could hold key material.
- **The waits** for the node to start and for Liana to catch up have the same deadline, and fail when it passes ("bitcoind didn't answer within 60 s").
- **The workflow step** has a 15-minute backstop. A good run takes about 4 minutes.
- **`DRILL_COMMAND_TIMEOUT`** sets the timeout in seconds.
- **When the drill fails,** it prints what `lianad` and `bitcoind` were doing, while they still run:
  - the last 60 lines of each `lianad` log and of Bitcoin Core's `debug.log` (`bitcoind` runs with `-debug=rpc`, which logs RPC method names, never their parameters);
  - `lianad`'s `getinfo` and `bitcoin-cli getrpcinfo`;
  - whether each Core wallet is still scanning.
  - `lianad` is watch-only and holds no private keys, and the scan-log job checks this output too.

**Downloads, and how they're verified. Any mismatch fails the job.**

| What | From | Verified against |
| --- | --- | --- |
| Liana v15.0, `liana-15.0-x86_64-linux-gnu.tar.gz` | Liana's GitHub release | `liana-15.0-shasums.txt`, which must carry a valid signature from Edouard Paris's key (primary `5B63 F3B9 7699 C7EE F3B0 40B1 9B7F 629A 53E7 7B83`, signing subkey `4730 … DC8F`, committed as [`.github/exit-drill/liana-signing-key.asc`](../.github/exit-drill/liana-signing-key.asc)). The tarball's SHA256 must match that file **and** the value pinned in the workflow (`24c3b5e7…abe0`). The same key signs the `v15.0` git tag; `git verify-tag` passed on 2026-10-22. |
| Liana v15.0 source, for the signer | Liana's GitHub repository, tag `v15.0` | `git verify-tag` against the same pinned key (any subkey of primary `5B63…7B83`), in a keyring holding only that key, **and** the tag must point at the pinned commit `4684d5cb…fb38`. Built with `cargo build --locked`, so every crate matches Liana's `Cargo.lock`. Built with the runner's stable Rust, not Liana's pinned 1.88.0, which would also download Windows and macOS targets. |
| Bitcoin Core 31.1, `bitcoin-31.1-x86_64-linux-gnu.tar.gz` | bitcoincore.org | `SHA256SUMS`, which must carry at least 3 good signatures from the builder keys in `bitcoin-core/guix.sigs` (the run had 11) |

**Keeping keys out of the log.**
- **Nothing secret is ever printed, masked or not.** There's no `::add-mask::`: masking still writes the secret into the log stream, and GitHub's code scanning (CodeQL) rightly flags that as clear-text logging.
- Phrases never leave the key files: Liana's signer is given the file's path. The `tprv`s reach Bitcoin Core only on stdin (`bitcoin-cli -stdin`), never as command-line arguments.
- Any command that receives a key or phrase (key imports, Liana's signer, `satkeep keygen`) fails without repeating its output. Liana's own log is never printed.
- **Two scans fail the run if anything key-like gets out** ([`scan_log.py`](../contrib/exit-drill/scan_log.py)):
  - The drill's own output is checked against the run's actual phrases: no `tprv` or `xprv`, no 12 BIP39 words in a row, and no 3 words in a row from any holder's phrase.
  - A second job (`scan-log`) fetches the drill job's whole log once it has finished and checks it for `tprv`, `xprv` and 12 BIP39 words in a row.
  - Neither scan prints what it matched, only which check failed.

## The drill by hand (Linux or macOS)

The same steps the workflow runs, for a person with a Linux or macOS machine, a regtest `bitcoind`, Liana's release and `satkeep`. Windows users go through Liana's desktop app instead (see [findings](#findings)).

1. **Keys and descriptor.** These are the only Satkeep steps.
   ```bash
   satkeep keygen --name phone   # and device, helper, heir
   satkeep create --phone … --device … --helper … --heir … --heir-delay 20 --checkin-interval 10 --checkin-margin 5 --refresh-window 2 --min-heir-delay 20
   satkeep export                # wsh(or_d(…)), with a beneficiary, for Liana and Bitcoin Core
   satkeep --wallet-dir plain create --phone … --device … --helper …
   satkeep --wallet-dir plain export   # wsh(sortedmulti(2, …)), for Bitcoin Core, Sparrow and other multisig wallets
   ```
2. **Liana.** Write a `lianad.toml` with `main_descriptor` set to the export, `network = "regtest"` and the node's cookie, then start `lianad --conf lianad.toml`. Check that `liana-cli --conf lianad.toml listaddresses 0 5` matches `satkeep address`. (By hand, `liana-cli` is fine. If it ever sits without answering, that's the read bug in [Talking to Liana](#talking-to-liana): press Ctrl-C and run it again. A `getnewaddress` that hung has still taken its address, so ask again for the next one.)
3. **Signers.**
   - **Liana:** build [`satkeep_sign.rs`](../contrib/exit-drill/satkeep_sign.rs) as the workflow does (copy it to `liana/examples/` in Liana's v15.0 tree, then `cargo build --release --locked -p liana --example satkeep_sign`). Then `satkeep_sign phone.key < in.psbt > out.psbt` signs as PHONE. In the Liana desktop app, the phrase can be imported as a hot signer instead.
   - **Bitcoin Core:** one wallet per holder (`createwallet <name> blank=true`). Turn the holder's phrase into its master `tprv` (BIP39 seed with an empty passphrase, then BIP32 master key; `phrase_to_tprv` in [`drill.py`](../contrib/exit-drill/drill.py) does it with Python's standard library). Import the receive and change descriptors with that holder's `tpub…` replaced by `tprv…/87h/1h/<account>h`, passing the descriptor on stdin (`bitcoin-cli -stdin importdescriptors`).
4. **Fund.** Send to a Liana address (and to a `satkeep --wallet-dir plain address`), or on regtest mine a block to each and then 100 more.
5. **2 of 3.**
   ```bash
   liana-cli createspend '{"<address>": <sats>}' '[]' 2
   ```
   Then sign with `satkeep_sign phone.key`, then `satkeep_sign helper.key`. Then `liana-cli updatespend <psbt>` and `liana-cli broadcastspend <txid>`.
6. **HEIR alone.** Before the coin has 20 confirmations, `liana-cli createrecovery <address> 2 20 '["<txid>:<vout>"]'` refuses. At 20 it returns a PSBT: sign it with `satkeep_sign heir.key`, then `updatespend` and `broadcastspend`.
7. **Bitcoin Core alone, either shape.** Make a watch-only wallet (`disable_private_keys=true`) and import the public receive and change descriptors.
   - **Build:** `walletcreatefundedpsbt` with the coin as input. For the heir path, give that input `"sequence": <delay>`.
   - **Sign:** with the holders' wallets.
   - **Send:** `finalizepsbt`, then `sendrawtransaction`. Early, `testmempoolaccept` says `non-BIP68-final`.

## Findings

- **Liana needed our internal key built its way (fixed; Taproot only).**
  - Liana only treats a Taproot internal key as unspendable if its chain code hashes the tree's keys in tree order. We hashed them in role order, so Liana refused our descriptor: *"Descriptor is not compatible with a Liana spending policy."*
  - Fixed in PR #6 (in the private archive), which changed every Savings address. Tests now pin the key to Liana's own test vectors and code.
- **Liana needs a timelocked path.** It refuses plain 2 of 3 in any format (*"A Liana policy requires at least one recovery path"*). So Savings with no beneficiary uses the standard P2WSH multisig format instead, which more wallets read.
- **Same signer on two paths.** Liana counts a key as the xpub *plus* its derivation paths, and its own wallets use one xpub with `<0;1>` and `<2;3>`. Savings no longer has a key on two paths. Importing a wallet made *in* Liana would need `SavingsKeys::new` to allow the same xpub when the paths differ.
- **Liana's signer wants a BIP39 phrase (resolved).**
  - Liana's built-in signer only takes a BIP39 recovery phrase. Satkeep's first test keys were raw master keys, so in the first run Bitcoin Core signed for Liana.
  - Every Satkeep key now comes from a 12-word BIP39 phrase with no passphrase, the same as Liana's own hot wallets. Liana's `HotSigner` now signs every Liana spend in the drill, and Bitcoin Core signs from the same phrases. See the [derivation](../crates/satkeep-savings/README.md#recovery-phrases-and-derivation).
- **On Windows, `liana-cli` doesn't exist.**
  - Liana's JSON-RPC server and `liana-cli` are Unix-only by design: [`lianad/src/bin/cli.rs` line 1](https://github.com/wizardsardine/liana/blob/v15.0/lianad/src/bin/cli.rs#L1) is `#![cfg(not(target_os = "windows"))]`, and the RPC module is [`#[cfg(unix)]`](https://github.com/wizardsardine/liana/blob/v15.0/lianad/src/jsonrpc/mod.rs#L1-L4).
  - `lianad.exe` builds and runs on Windows, but nothing can send it commands. Liana's Windows release is the desktop app (`liana-15.0.exe`).
  - So **Windows users exit through the Liana desktop app.** That's why this drill runs on Linux.
- **Bitcoin Core alone is a second, independent exit.**
  - Core 31.1 imports both descriptors, derives the same addresses, builds, signs and finalizes every path's spend, including choosing the heir path once the sequence is set.
  - It takes more manual steps than Liana: the delay has to be set as the input's sequence by hand, and nothing stops a too-early spend except the node rejecting it.

### Sparrow: plain Savings yes, Savings with a beneficiary no

Sparrow 2.5.5's descriptor parser, `drongo` (at the commit Sparrow 2.5.5 uses), was read, not run:
- **Savings with no beneficiary** is a standard P2WSH multisig descriptor, the kind Sparrow imports as a multisig wallet. Its patterns for xpubs with key origins, `<0;1>` multipath and checksums ([`OutputDescriptor.java` lines 28–34](https://github.com/sparrowwallet/drongo/blob/e1c26413e4973752c9d7d43e37e39b411f21b48c/src/main/java/com/sparrowwallet/drongo/OutputDescriptor.java#L28-L34)) all match the export, and the drill checks that on every run.
- **Savings with a beneficiary** can't be imported, in either shape.
  - **P2WSH (since brief 3.43):** Sparrow's parser reads only `multi` or `sortedmulti` after `wsh(`, so `wsh(or_d(…))` doesn't parse as a wallet (checked against `drongo` master, commit `70c3bf79`, in [`savings-segwit-heir.md`](savings-segwit-heir.md), Section 5). The drill checks that its port of the parser refuses it.
  - **Taproot (before):** Sparrow refuses any Taproot descriptor with a script tree ([lines 534–537](https://github.com/sparrowwallet/drongo/blob/e1c26413e4973752c9d7d43e37e39b411f21b48c/src/main/java/com/sparrowwallet/drongo/OutputDescriptor.java#L534-L537)): *"Taproot descriptors with script path spends are not supported"*. Its wallet types are single-signature, plain multisig and silent payments ([`PolicyType.java`](https://github.com/sparrowwallet/drongo/blob/e1c26413e4973752c9d7d43e37e39b411f21b48c/src/main/java/com/sparrowwallet/drongo/policy/PolicyType.java#L8)), with no timelocked paths.
- **Done by hand, on signet (2026-10-25):** the real Sparrow 2.5.5 on Windows imported Savings with no beneficiary and spent 2 of 3 with no Satkeep code (table B). What its screens needed, now in the [exit guide](exit-guide.md), Step 4b:
  - **A start date.** Importing asks "Has existing transactions starting from" and won't create the wallet until a date is picked. On a pruned node, the date must be within the blocks the node keeps.
  - **12 words.** **Mnemonic Words (BIP39)** starts at 24 words; it has to be switched to **Use 12 Words**.
  - **The path.** After **Create Keystore**, Sparrow fills in the keystore's own path (`m/87'/1'/0'`), and **Import Keystore** keeps it. Its fingerprint and xpub stayed the same.
  - **A payment to Savings itself** shows as "Consolidate", with the network fee as its value.

## Not done yet (later steps)

- **A walk-through in the Liana desktop app,** on Windows and macOS, by hand:
  - import the descriptor
  - check addresses against `satkeep address`
  - do a 2-of-3 spend and a recovery spend, signing with an external signer or an imported PSBT

  This is the route Windows users have, and nobody has tried it yet.
- **The signet run** of this drill. The [signet demo](signet-demo.md) spends every allowed path on signet with Satkeep's own tool; leaving through Liana and Bitcoin Core on signet is still to do.
- **Hardware and app signers.** The drill signs with Liana's hot signer and with Bitcoin Core. Signing through the Liana desktop app, and through any hardware device Satkeep supports, is still to do.
- **Real delays.** The drill uses a 20-block heir delay. The 61,320-block placeholder is covered by Satkeep's own full-length test, not by Liana.
- **Electrum and Nunchuk by hand** for the P2WSH shape: importing the export into each app and spending 2 of 3. (Sparrow is done, on signet.)
