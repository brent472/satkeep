# Savings with a beneficiary in SegWit (P2WSH): design note

**Status: a proposal, for Brent's approval. No code changes until it's approved.** Milestone 3, Part A, step 3 (`docs/milestone-3.md` in the private repo), following brief 3.43 (16 December 2026). Test networks only. The heir delay and the other timelocks stay placeholders until the outside review.

**Why:** Brent's Satochip cards run applet v0.12. They sign ECDSA but not Schnorr, and Satochip says its shop cards are locked, so an owner can't upgrade them (`crates/satkeep-satochip`, on the card PRs). So Savings with a beneficiary moves from Taproot to P2WSH, which every signer Satkeep uses can sign with ECDSA. The 2 of 3, the heir path, the delay, the check-in and the move when a beneficiary is added all stay as they are.

## 1. The script

```text
wsh(or_d(multi(2, PHONE/<0;1>/*, DEVICE/<0;1>/*, HELPER/<0;1>/*),
         and_v(v:pkh(HEIR/<0;1>/*), older(61320))))
```

As Bitcoin Script, at each address (this is the real output of rust-miniscript for one test address, with the keys shortened):

```text
2 <PHONE> <DEVICE> <HELPER> 3 CHECKMULTISIG
IFDUP NOTIF
    DUP HASH160 <HASH160(HEIR)> EQUALVERIFY CHECKSIGVERIFY
    <61320> CHECKSEQUENCEVERIFY
ENDIF
```

| Who approves | Result |
| --- | --- |
| Any 2 of PHONE, DEVICE, HELPER | Spends at any time |
| HEIR alone | Spends once the coin has waited the heir delay (`older`, BIP 68/112, blocks only) |
| PHONE, DEVICE or HELPER alone | Never, at any age |
| HEIR with one other key, before the delay | Never: 2 of 3 needs two of PHONE, DEVICE and HELPER, and HEIR's path needs the delay |

It's built with rust-miniscript, from a descriptor string, the way `SavingsPolicy::new` builds both shapes today. No script is written by hand.

### Why each fragment

- **`wsh(…)`:** P2WSH, SegWit v0. Signed with ECDSA, which the Satochip v0.12 cards, the Ledger and the key files all do. Like plain Savings, the output shows only a 32-byte script hash until it's spent.
- **`or_d(X, Z)`:** "X, or else Z". The script runs the 2-of-3 check first. If it fails, `IFDUP NOTIF` falls through to the heir check. The everyday path, 2 of 3, needs nothing extra in its witness. `or_i` would add a selector byte to every spend, and `andor` suits a path that's expected to be used, which the heir path isn't.
- **`multi(2, PHONE, DEVICE, HELPER)`:** the same 2 of 3 as plain Savings, with `CHECKMULTISIG`.
  - **Not `sortedmulti`:** that's only allowed as a whole descriptor (`wsh(sortedmulti(…))`), not inside a larger miniscript, in rust-miniscript and in Bitcoin Core. So the keys go in a fixed order, PHONE, DEVICE, HELPER, which the descriptor itself records.
  - Every tool that imports the descriptor uses that order, so the addresses match everywhere.
- **`and_v(v:pkh(HEIR), older(N))`:** HEIR's signature and the delay, both required.
  - **`pkh`, not `pk`:** the script holds HEIR's key hash (20 bytes), not the key (33 bytes). That makes every 2-of-3 spend 2.5 vB smaller and shows HEIR's key only if HEIR ever claims. The heir spend pays 33 bytes more for the key, rarely, once.
  - **`v:`** makes the signature check a `CHECKSIGVERIFY`, so `older` comes last and leaves the result on the stack.
  - **`older(N)`:** a relative delay counted in blocks from when each coin confirmed. N is 61,320 today, a placeholder, capped at 65,535. The check-in, which spends every coin through 2 of 3, restarts it.

**rust-miniscript's own compiler picks the same script.** Compiling the policy `or(99@thresh(2,pk(P),pk(D),pk(H)),1@and(pk(R),older(61320)))` for P2WSH gives exactly `or_d(multi(2,P,D,H),and_v(v:pkh(R),older(61320)))`. It gives the same at odds of 9 to 1. Only at even odds does it switch to `andor(pk(R),older(61320),multi(2,P,D,H))`, which favours the heir path. (Checked with miniscript 12.3.7, the version in the workspace, with its `compiler` feature, in a scratch project.)

**It's also Liana's P2WSH shape:** a primary `multi` path `or_d`'d with a timelocked recovery path. Liana v15.0's own tests use `wsh(or_d(multi(3,…),and_v(v:pk(…),older(26352))))`.

### Sane, non-malleable, standard

Checked with rust-miniscript 12.3.7 on fresh test keys at heir delays of 10, 61,320 and 65,535:

| Check | Result |
| --- | --- |
| `sanity_check()` (descriptor and miniscript) | ✅ passes |
| Type | `B`, non-malleable, safe (every satisfaction needs a signature) |
| `is_non_malleable()` / `requires_sig()` | ✅ / ✅ |
| `within_resource_limits()` | ✅ |
| `has_mixed_timelocks()` / `has_repeated_keys()` | no / no |
| Witness script size | 135 bytes at delay 10; **138 bytes at 61,320** and at 65,535 (the delay takes a 3-byte push) |
| Largest witness to satisfy (`max_weight_to_satisfy`) | 283 WU at delay 10, 286 at 61,320 (allowing 73-byte signatures) |
| **Standard:** Bitcoin Core accepts it | ✅ `testmempoolaccept`, then mined, on regtest, for 2 of 3 and for HEIR alone (Section 3) |

**Why the heir path can't be bent into something else.** HEIR's witness gives `CHECKMULTISIG` empty signatures, so it fails without failing the script, and the heir check runs. Nodes refuse to relay a version with non-empty wrong signatures there (`NULLFAIL`, a standardness rule, not consensus). A miner could still mine such a version, but it changes only the witness (the wtxid): never the txid, the outputs, or where the coins go. In miniscript's terms the script is non-malleable: a third party can't turn a valid witness into another one that relays.

It stays well inside P2WSH's standardness limits: a 138-byte script against 3,600, at most 6 witness items against 100, and signatures under 80 bytes.

## 2. Plain Savings stays `wsh(sortedmulti(2, …))`

Yes, unchanged. It's what the brief says (3.43, Section 03: "Without a beneficiary it is plain 2 of 3"), and the reasons in `satkeep-savings`'s README still hold:
- the standard multisig format, which Bitcoin Core, Sparrow, Electrum, Nunchuk and others import;
- Liana refuses a policy with no timelocked path, so giving plain Savings the new shape without a beneficiary isn't possible.

Both shapes are now P2WSH. Adding a beneficiary is still a new wallet and one 2-of-3 payment moving everything to it (`migrate`). Before a coin is spent, the two shapes look the same on-chain: a P2WSH output.

## 3. Measured sizes

Real spends on a throwaway regtest node, with keys made from fresh 12-word phrases, signed by Satkeep's own signers (`HolderKey::sign`), finalized by `spend::finalize`, accepted by `testmempoolaccept` and mined. Each transaction has 1 input. "Input" is that input's weight: 41 bytes outside the witness, ×4, plus its witness, in virtual bytes. ECDSA signatures here are 70–71 bytes with the sighash byte (low-R, as BDK grinds them).

The run used a 10-block heir delay, so the delay is a 1-byte push. **At 61,320 blocks the P2WSH witness script is 3 bytes longer** (138, not 135), which adds 0.75 vB to every spend with a beneficiary. The Taproot heir leaf is 2 bytes longer (+0.5 vB to its heir spend only). The "at 61,320" column adds those.

| Shape and path | Witness items (bytes) | Input, measured | Input at 61,320 | Whole transaction, measured: 1 output / 2 outputs |
| --- | --- | --- | --- | --- |
| **Plain Savings,** `wsh(sortedmulti)`, 2 of 3 | 0, 71, 71, 105 (script) | 104.0 vB | 104.0 vB | 158 / 201 vB |
| **P2WSH with a beneficiary (proposed),** 2 of 3 | 0, 71, 71, 135 (script) | 111.5 vB | **112.25 vB** | 165 / 208 vB |
| **P2WSH with a beneficiary (proposed),** HEIR alone | 71 (sig), 33 (HEIR's key), 0, 0, 0, 135 (script) | 102.5 vB | **103.25 vB** | 156 vB |
| **Taproot with a beneficiary (today),** 2 of 3 | 64, 0, 64, 104 (leaf), 65 (control block) | 116.75 vB | 116.75 vB | 171 / 214 vB |
| **Taproot with a beneficiary (today),** HEIR alone | 64, 36 (leaf), 65 (control block) | 83.25 vB | 83.75 vB | 137 vB |

- **Everyday spends get smaller:** a 2-of-3 input with a beneficiary is about 4.5 vB (4%) smaller in P2WSH than in Taproot. `multi_a`'s three x-only keys, its three signature slots and a 65-byte control block outweigh `CHECKMULTISIG`'s overhead and two ECDSA signatures.
- **The heir's one claim gets bigger,** by about 19.5 vB (23%) an input, mostly the extra key and the multisig's empty items. It happens once, if ever.
- **Against plain Savings,** a beneficiary adds 8.25 vB an input (the heir check in the script).
- **The Taproot numbers match the Ledger's signet run** (`docs/ledger-signet.md`): 171 and 214 vB for the same Taproot spends, 158 and 201 vB for plain Savings.
- **Signatures vary by a byte.** A signer that doesn't grind low-R (the Satochip card, after Satkeep makes its `s` low) gives 71–72-byte signatures half the time, about +0.25 vB each. Fee estimates should use the 286-WU worst case, which BDK's coin selection already does through miniscript.
- **Every output is the same size:** P2WSH and P2TR outputs are both 34 bytes (43 with the amount).

## 4. What each spend shows on-chain

| | Before it's spent | A 2-of-3 spend shows | The heir's spend shows |
| --- | --- | --- | --- |
| **Plain Savings** | A P2WSH output: a script hash, no key | The three keys at that address, and two signatures. Anyone can tell which two keys signed by checking the signatures. | n/a |
| **P2WSH with a beneficiary (proposed)** | The same as plain Savings: a script hash, no key | The whole script: the three keys, two signatures, **HEIR's key hash and the heir delay.** So every Savings payment shows that this wallet has a timelocked single-key path and how long it waits. This is the cost brief 3.43 accepts (Section 13). | The same script, HEIR's key and signature, three empty items, and an input sequence equal to the delay. Anyone can see the heir path was used. |
| **Taproot with a beneficiary (today)** | A tweaked public key (the reason for brief 3.42's quantum note) | The 2-of-3 leaf's three keys and two signatures, plus a control block that shows there's one other leaf, but not what it is | The heir leaf: HEIR's key, the delay, the signature |

**Other things to note:**
- Each address derives its own keys, so HEIR's key hash is different at every address. The same HEIR isn't visible across payments, unless the payments are linked some other way, such as being spent together.
- With a beneficiary, the script shape is recognisable as "2 of 3 plus a delayed single key". That's the same as any Liana P2WSH wallet with this policy.

## 5. Which independent tools can import and spend it

| Tool | Imports and spends it? | How we know |
| --- | --- | --- |
| **Liana** v15.0 | **Expected yes:** both paths | Liana lifts a P2WSH miniscript to its spending policy (`liana/src/descriptors/analysis.rs`, `from_multipath_descriptor`, at the v15.0 tag's commit `4684d5cb`). It needs one primary path that is a key or multisig, here 2 of 3, and at least one timelocked recovery path, here HEIR after `older(N)`. Its tests use this shape (`mod.rs`, `wsh(or_d(multi(3,…),and_v(v:pk(…),older(26352))))`). Not yet run with Satkeep's export: the exit drill does that in the code PR. |
| **Bitcoin Core** 31.1, alone | **Expected yes:** both paths | Core's descriptor wallets read and sign miniscript inside `wsh()`. The exit drill already pins 31.1 and checks it end to end; it will check this shape. |
| **Sparrow** 2.5.x | **No** | Sparrow's descriptor parser (`drongo`'s `OutputDescriptor.java`, current master, `70c3bf79`, 15 December 2026) accepts only a key or `multi`/`sortedmulti` right after `wsh(`. `or_d(…)` is refused as an unsupported key expression. Sparrow stays the route for **plain** Savings only, as today. |
| Electrum, Nunchuk | Not checked | |

So the exit kit's routes stay as the milestone describes: **Liana** for Savings with a beneficiary, **Sparrow** for plain Savings, and **Bitcoin Core** for experts, for both.

### What the exit drill will check (`contrib/exit-drill`, section A)

The same checks as today's Taproot section, on the P2WSH shape, with Liana v15.0 and Bitcoin Core 31.1 alone. Each signs with the holders' 12 words:
1. Each tool imports the descriptor from `satkeep export`.
2. Each derives the same first 5 receive and change addresses as Satkeep.
3. 2 of 3 spends: PHONE + HELPER in Liana, PHONE + DEVICE in Core.
4. HEIR alone one block early is refused: by Liana ("not recoverable with timelock"), and by the node (`non-BIP68-final`) in Core.
5. HEIR alone at exactly the delay spends, in each tool.
6. DEVICE alone past every delay is refused.
7. The restore tool's Liana and heir routes work on the P2WSH descriptor (section C).
8. **The witness check changes** to match P2WSH:
   - a 2-of-3 spend has 4 items: the empty item, 2 signatures, the script;
   - the heir spend has 6 items: the signature, HEIR's key, 3 empty items, the script, with the input sequence equal to the delay;
   - both match the measurements above.
9. **New:** the drill's Sparrow-parser check runs on the beneficiary descriptor too, and **must refuse it**. That pins the reason the route is Liana.

## 6. Each signer

| Signer | What changes | Tested by |
| --- | --- | --- |
| **Key files** (`HolderKey::sign`, 12-word phrases) | **Nothing in the code.** It already signs ECDSA for any input that carries a witness script (`SignerContext::Segwitv0`), and Schnorr only otherwise. Only its doc comment changes. | The regtest suites: `allowed_paths`, `forbidden_paths`, `migrate`, `checkin`, `payment_rule` and `inputs`, run on the new shape |
| **Ledger** (Bitcoin app, CI: Speculos with app 2.4.6) | **Nothing in Satkeep's code.** `satkeep-ledger` passes the whole descriptor to async-hwi, which turns it into a wallet policy (`@0/**` …) for any shape. The Ledger shows the policy at registration: the heir path and delay, and 4 keys, not 5 (no Taproot `dummy` key). Miniscript in P2WSH is supported by every app version Satkeep can use. **Registrations made for a Taproot wallet don't carry over:** a new wallet needs registering again (`satkeep ledger-register`), as with any new wallet. | `satkeep-ledger/tests/speculos.rs` in CI, on the P2WSH shape: registration, 2 of 3 with the Ledger as DEVICE, the move, the check-in, and the Ledger alone refused |
| **Satochip card** (`satkeep-satochip`) | **Done (Part A, step 3's last bullet): the crate's checks widened,** and nothing else changed. `check_policy` accepts both P2WSH shapes and refuses anything else (the Taproot version: `NotP2wsh`). DEVICE's key must be exactly one of the three keys of the 2 of 3 and appear nowhere else in the script (`DeviceNotInTwoOfThree`), so the card is never HEIR. Every input's witness script is still checked against the wallet's own at that index, which now includes HEIR's key hash and the delay. Signing is the same BIP143 sighash over the full witness script, ECDSA, with `s` made low. | The simulated card's regtest tests on the beneficiary shape: the card plus PHONE or HELPER, and the check-in; refused: the card alone before and after the heir delay, a card holding HEIR's key, the Taproot version (nothing sent to the card), a coin with another HEIR or delay, a wrong PIN. On signet, Brent's test card (Part A, step 5): done on 19 December 2026, [`satochip-signet.md`](satochip-signet.md) |

## 7. Where the Taproot version lives from now on

**In `satkeep-savings`, tested, and never used by the CLI.**
- **One constructor per shape.** `SavingsPolicy::new` builds plain Savings or the P2WSH beneficiary shape. Taproot gets its own explicit constructor, for example `SavingsPolicy::new_taproot(keys, delays, network)`.
  - `unspendable_internal_key`, `NUMS_POINT` and the Liana internal-key vectors stay with it.
  - Nothing in the CLI, the restore tool or the backup calls it.
- **Tested in the library's regtest suites.** The allowed-paths, forbidden-paths, move and check-in tests take the beneficiary shape as a parameter and run for both P2WSH and Taproot. So the Taproot version keeps working, ready to go back if the outside review prefers it (brief 3.42–3.43).
- **Not in the CLI, the Speculos tests, the exit drill or the signet demo.** Those test what Satkeep ships, which is P2WSH. The Ledger and the drill already proved the Taproot shape (October 2026, `docs/ledger-signet.md`, `docs/exit-drill.md`), and those records stay as history.
- **Old Taproot wallet folders:** the CLI refuses to open them, with a message to make a new wallet. It's the same treatment as wallets with the removed card-only path. They exist only on regtest and signet. The signet demo's and the Ledger run's Taproot wallets were emptied at the end of their runs.

## 8. Every test and doc that changes

### Code (the code PR, after this note is approved)

| Where | Change |
| --- | --- |
| `satkeep-savings/src/policy.rs` | The beneficiary shape becomes the P2WSH descriptor, and Taproot moves to `new_taproot`. Doc comments. The `lift` message drops "Taproot". |
| `satkeep-savings/src/spend.rs`, `holder.rs` | Doc comments only: "leaf" becomes "path", and Taproot's amount commitment no longer applies to the beneficiary shape. `check_inputs` already demands each P2WSH coin's whole previous transaction, which now covers heir spends, check-ins and moves too. |
| `satkeep-savings/src/migrate.rs` | Nothing in the logic: it rebuilds the target with `SavingsPolicy::new`, which now gives P2WSH |
| `satkeep-savings/tests/common/mod.rs` | `forced`, `path_used` and `leaf_of` learn the P2WSH `or_d` witnesses, for both paths. Today they treat "has a beneficiary" as Taproot. |
| `satkeep-cli` | `ledger-register`'s Taproot internal-key line goes; old Taproot wallet folders are refused with a clear message |
| `satkeep-restore` | **Two places assume P2WSH means "no beneficiary", and both must change:** <ul><li>`is_taproot` (`lib.rs`), used by `routes`, `sparrow` and `liana`, would send a P2WSH wallet with a beneficiary to Sparrow, which can't read it. It becomes "has a timelocked path".</li><li>`alone_after` (`keys.rs`) finds HEIR's path only in a Taproot leaf, so the heir's route would offer nothing. It learns the P2WSH `or_d(…, and_v(v:pkh(HEIR), older(N)))`.</li></ul> |
| `satkeep-backup` | Nothing: descriptors are opaque text. The `tr(…)` examples in its tests can stay. |
| `contrib/exit-drill/drill.py` | Section A's witness counts (Section 5, step 8), its docstrings, and the new Sparrow-refuses check |
| `contrib/signet-demo/demo.ps1` | The `taproot` step is renamed `beneficiary`. Nothing else: it drives the CLI. |
| Fuzz targets | Nothing: `psbt.rs` builds the beneficiary wallet through `SavingsPolicy`, so it fuzzes the new shape on its own |

### Tests

| Test | Change |
| --- | --- |
| `satkeep-savings` unit tests (`policy.rs`) | The shape tests assert `wsh(or_d(…))` for a wallet with a beneficiary, and keep their Taproot versions through `new_taproot`. The 16-combination `can_spend` check runs on all three shapes. |
| `satkeep-savings` regtest tests (`allowed_paths`, `forbidden_paths`, `migrate`, `checkin`, `payment_rule`, `inputs`, `export`, `default_delays`) | Run on P2WSH. The path-proving ones (`allowed_paths`, `forbidden_paths`, `migrate`, `checkin`) also run on Taproot. Every forbidden case is still refused by Satkeep **and** by the node. |
| BDK pin tests (`forbidden_paths.rs`) | Rerun on P2WSH, to confirm BDK alone still finalizes a delayed spend wrongly there, so Satkeep's own finalizer still matters |
| `satkeep-cli` tests | `approve.rs`'s Taproot case uses `bip32_derivation`, the P2WSH field. "Leaf" wording elsewhere. |
| `satkeep-ledger/tests/speculos.rs` | The beneficiary wallet is P2WSH (renamed from `taproot`) |
| `satkeep-restore/tests/restore.rs` | The shapes are `wsh` and `wsh`. The tamper cases are rebuilt on P2WSH. The routing tests check that a P2WSH wallet with a beneficiary goes to Liana, not Sparrow. |
| Exit drill | Section 5 |

### Docs

- **`satkeep-savings/README.md`:**
  - Spending paths, its diagram, the two descriptors and "Why two formats" (now "two P2WSH shapes");
  - Script type and keys: Taproot and NUMS move under "The Taproot version (unused)";
  - the BDK finding's wording; and the tests table.
- **`satkeep-ledger/README.md`:** the internal-key note goes, and "both shapes need Taproot miniscript" is reworded.
- `satkeep-restore/README.md`, `satkeep-cli/README.md` ("every leaf").
- **`docs/exit-drill.md`:** section A is rerun on P2WSH; the Taproot run stays as history.
- **`docs/signet-demo.md`, `docs/ledger-signet.md`:** the with-a-beneficiary rows get the new runs, and the October Taproot rows stay as history.
- `docs/milestone-1-status.md`, the root `README.md` and `docs/backup-format.md`: one line each.
- **The card crate's README:** the beneficiary shape on the card, in its own later PR.

## 9. What Brent reruns by hand

After the code PR is merged, the with-a-beneficiary half only. Plain Savings doesn't change, so its runs (rows 1–3, S and R; the Ledger's steps 5–7; the Sparrow import) stand.
1. **The signet demo** (`docs/signet-demo.md`, "Running it again"). **Done on 17 December 2026,** blocks 335,668–335,686, recorded in `docs/signet-demo.md`. Every spend was checked on the chain: the `or_d` script, the witness items in Section 3, and `nSequence` 12 on the heir's spend.
   - `setup`, then fund it from a faucet;
   - `move`: adding a beneficiary moves Savings into the P2WSH wallet;
   - `beneficiary`: 2 of 3, DEVICE + HELPER and PHONE + DEVICE, then the check-in;
   - `heir`: HEIR alone, refused before the delay, then spends at it.

   That's rows 4–8 again. It takes about three hours, mostly the heir delay. (`plain` can be skipped.)
2. **The Ledger on signet** (`docs/ledger-signet.md`, section B, steps 8–12). **Done on 18 December 2026,** blocks 335,814–335,821, recorded in `docs/ledger-signet.md`. Every payment was checked on the chain.
   - register the new wallet on the Ledger, and check it shows the heir path, the delay and 4 keys;
   - the move with Ledger + PHONE;
   - a payment from the wallet with a beneficiary with Ledger + HELPER;
   - the rest back to the faucet with Ledger + PHONE.
3. **Nothing else by hand for this change.** The exit drill and the Speculos tests run in CI. The card's signet run for this shape was Part A, step 5. **Done on 19 December 2026,** recorded in `docs/satochip-signet.md`.

## 10. For the outside review

- The script, Section 1, and the cost Section 4 describes: every Savings payment shows the heir path and its delay.
- Whether to return to Taproot when cards with v0.16 ship (Satochip says early 2027). The Taproot version stays tested for that.
- `pkh` for HEIR (smaller everyday spends, HEIR's key hidden until a claim), against `pk`.
- **Input amounts.** A SegWit v0 signature commits only to the amount of the input it signs, so on its own it doesn't prove what the other inputs are worth. A PSBT that understated another input could show a small fee while the real one burns most of the coins. Taproot signatures commit to every input's amount, which is why this never mattered for today's beneficiary shape. Satkeep handles it by requiring each P2WSH coin's whole previous transaction (`spend::check_inputs`): it must hash to the input's txid and hold the same output. `check_checkin`, `check_move` and the CLI's `sign` and `broadcast` all run it, and the Ledger checks the previous transaction against the amount it signs. After this change, it protects every Savings spend: payments, check-ins, moves and the heir's claim.
