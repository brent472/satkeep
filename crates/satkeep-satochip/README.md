# satkeep-satochip

A Satochip card as DEVICE, the second key of a Satkeep Savings wallet, over a USB card reader (PC/SC). Test cards and test networks only.

- **Step 2:** DEVICE's key, and ECDSA signing for plain Savings (`wsh(sortedmulti(2,…))`). `satkeep card-key` and `satkeep sign --card` in the CLI.
- **Step 3's last bullet:** the card also signs as DEVICE for **Savings with a beneficiary**, which since brief 3.43 is P2WSH, `wsh(or_d(multi(2, PHONE, DEVICE, HELPER), and_v(v:pkh(HEIR), older(N))))` (`docs/savings-segwit-heir.md`). It's the same ECDSA signing, which the test cards' applet (v0.12) can do. The card signs only as DEVICE, in the 2 of 3, never as HEIR. The Taproot version of that shape (unused) needs Schnorr, which these cards don't have, so it's refused before the card is asked anything.
- **Step 5: done on 19 December 2026.** On signet, the test card approved payments with PHONE and with HELPER, with and without a beneficiary, and with PHONE the move and a check-in. The card alone was refused, and so was a wrong PIN: [`docs/satochip-signet.md`](../../docs/satochip-signet.md).
- **Step 6:** what the card can't do, for the outside review, under [What the card can't do](#what-the-card-cant-do-part-a-step-6).
- **Step 1 (findings):** what the cards can do, from Satochip's source and from Brent's test card, further down.

## Step 2: what the crate does

Three calls, the same shape as `satkeep-ledger`:

1. **`Card::connect`** finds the first Satochip on any reader, holds it for this program alone (exclusive access), and reads its status. It refuses a card that isn't a Satochip, an applet older than 0.12, a card that isn't set up or has no seed, and a card with Satochip's second-factor approval on.
2. **`Card::unlock`** opens Satochip's secure channel and sends the PIN through it. A wrong PIN says how many tries are left; the last one blocks the card's PIN for good (see "PIN rules").
3. **`Card::public_key`** reads the card's key at `m/87'/1'/0'`, as `[fingerprint/87'/1'/0']tpub…/<0;1>/*`: DEVICE's key for `satkeep create --device`. **`Card::sign`** signs a Savings payment as DEVICE: plain Savings, a payment from Savings with a beneficiary, a check-in or a move.

**The card has no screen.** Once unlocked it signs any 32-byte hash it's sent, so everything is checked before it's asked, and the person approves the payment on the computer:

1. The wallet must be P2WSH Savings on a test network, plain or with a beneficiary (`check_policy`). DEVICE's key must be exactly one of the three keys of its 2 of 3 (`sortedmulti(2,…)`, or the `multi(2,…)` that `or_d` tries first) and appear nowhere else in the script, such as behind the heir delay. `SavingsPolicy` only builds wallets like that; this checks it rather than relying on it. Anything else, such as the Taproot version, is refused (`NotP2wsh`, `DeviceNotInTwoOfThree`). The CLI checks all this before showing the payment.
2. The CLI shows the payment, with its usual checks (every coin is an unspent coin of this wallet, and its amount matches the wallet's own record, so the fee shown is the fee paid), and asks `Approve? (y/N)`. Only then does it look for the card and ask for the PIN.
3. `Card::sign` checks each coin without the card. DEVICE's key must be in it at `m/87'/1'/0'/{0,1}/i`, equal to the wallet's DEVICE key at that index. The coin's script, rebuilt from the wallet's own descriptor at that index, must match both the coin and the PSBT's witness script. With a beneficiary, that script includes HEIR's key hash and the heir delay, so a coin whose script has another HEIR or another delay isn't this wallet's. It must sign with `SIGHASH_ALL`, and DEVICE mustn't have signed it already.
4. The card's key at `m/87'/1'/0'` must be the wallet's DEVICE key, or nothing is sent to sign (`NotThisCard`). A card holding the wallet's HEIR key is refused here: it isn't DEVICE, and a wallet can't use one key for two roles.
5. For each coin, the card derives the coin's key, which must be the one the wallet expects, and signs the BIP143 sighash Satkeep computed over the coin's full witness script (`SIGHASH_ALL`). The signature is normalised to low-S, since the applet doesn't, and checked against DEVICE's key.
6. The PSBT is changed only if every coin was signed and every signature checked.

**Paths:** the card is only ever asked for the master key and `m/87'/1'` (for the key's fingerprints), and keys under `m/87'/1'/0'`. Anything else, mainnet's `m/87'/0'/…` included, is refused before a command is sent (`NotTestPath`). The card itself would derive any path (step 1 confirmed it derives `m/87'/0'/0'`).

### Where the code comes from

`docs/milestone-3.md` asks to prefer Satochip's own implementation, and otherwise to port it with established crypto crates. There's no Satochip client in Rust, so the protocol is **ported from pysatochip 0.18.10**, Satochip's Python client:

| Rust | pysatochip |
| --- | --- |
| `src/channel.rs`: the secure channel (host side) | `SecureChannel.py`; `card_initiate_secure_channel`, `card_encrypt_secure_channel`, `card_decrypt_secure_channel` and the retry in `card_transmit` (`CardConnector.py`) |
| `src/response.rs`: the card's signed keys | `parse_initiate_secure_channel`, `parse_bip32_get_authentikey`, `parse_bip32_get_extendedkey`, `get_pubkey_from_signature` (`CardDataParser.py`) |
| `src/lib.rs`: the commands | `card_select`, `card_get_status`, `card_verify_PIN_simple`, `card_bip32_get_authentikey`, `card_bip32_get_extendedkey`, `card_bip32_get_xpub`, `card_sign_transaction_hash` |

**Licence of the ported code: MIT, with Satochip's permission.** Satochip gave it by email on 24 December 2026; the email is kept outside this repository.
- **What it covers:** using, changing and distributing the Rust port of [pysatochip](https://github.com/Toporin/pysatochip) 0.18.10 under the MIT licence, like the rest of this repository. That's `src/channel.rs`, `src/response.rs` and the card commands in `src/lib.rs`.
- **What it doesn't:** pysatochip itself, which stays under LGPL-3.0. Porting anything more from it needs asking again.
- **The one condition:** the notice at the top of each of those three files stays, word for word. `tests/licence.rs` checks it.

- **The secure channel:** ECDH on secp256k1 (the x-coordinate of the shared point), HMAC-SHA1 for the AES-128 key (`"sc_key"`) and the MAC key (`"sc_mac"`), AES-128-CBC with PKCS#7 under an IV of 12 random bytes and an odd counter, and HMAC-SHA1 over each command. If the card has lost the channel (`0x9C20` to `0x9C23`), it's opened again and the command sent again, once, as pysatochip does. **Two things are stricter than pysatochip** (22 December 2026): the PIN is never sent again, and every channel must be signed by the card's identity key, which pysatochip treats as optional.
- **Recovering a key from the card's answer:** the card sends an x-coordinate and a signature by that key. pysatochip recovers the key from the signature and keeps the one with that x. Here the two keys with that x are tried, and the one whose signature checks is kept: the same answer, using signature checks only.
- **Checked against pysatochip itself:** `probe/make_vectors.py` runs pysatochip's channel and parsers on fixed inputs, and `src/vectors.rs` holds what they produced. The unit tests check the port gives the same session keys, the same encrypted commands, the same decrypted answers and the same keys. The scalars there are made up (`0x11…` and so on) and never used for bitcoin.
- **Left out:** 2FA, imported key slots, Schnorr and Taproot, seed import and setup (the probe does those), the authenticity certificate (Satochip's own library checked it on the test card, and it passed: step 1; Satkeep doesn't check it), and the old applets' `0x74`/`0x75` speed-ups.

### Dependencies

| Crate | Why | Licence |
| --- | --- | --- |
| `pcsc` 2.9.0 (+ `pcsc-sys`), only with the feature `card-reader` | Talks to the card reader through the operating system's smart card service (WinSCard on Windows, PC/SC Lite on Linux, CryptoTokenKit on macOS). The standard Rust binding. Linux builds need `libpcsclite-dev`; CI installs it. | MIT |
| `aes` 0.9.2, `cbc` 0.2.1 (+ `block-padding`) | AES-128-CBC with PKCS#7, which the applet's secure channel uses. RustCrypto's. `aes` 0.9.2 because 0.9.3 and later need Rust 1.89, above the workspace's 1.87. With their `zeroize` feature, so the cipher wipes its expanded key when it's dropped. | MIT OR Apache-2.0 |
| `getrandom` 0.2 | Random bytes for the channel's session key and IVs, from the operating system. Already in the build. | MIT OR Apache-2.0 |
| `zeroize` | Wipes the PIN and the channel keys from memory. Already in the build. | MIT OR Apache-2.0 |
| `rpassword` 7.5.5 (+ `rtoolbox`), in the CLI | Asks for the card's PIN at the terminal without showing it. | Apache-2.0 |

**The card reader is optional.** `Card::connect` and `PcscReader` need the feature `card-reader`, which `satkeep-cli` turns on. It's off by default because `pcsc` is for desktop card readers: on the iPhone, [`satkeep-mobile`](../satkeep-mobile/README.md) brings its own `Transport`, over a link the app's Swift gives, and uses the same `Card`, secure channel and checks. It also refuses a card with one PIN try left. CI checks that neither `pcsc` nor the simulated card gets in without being asked for (`.github/scripts/check-phone-crates.sh`).

HMAC-SHA1, SHA-256, ECDH and ECDSA come from `bitcoin` and `secp256k1` (libsecp256k1), already in the build, through `bdk_wallet`.

### Tests

- **Unit tests** (`cargo test -p satkeep-satochip --lib`): the channel and the parsers against pysatochip's vectors, and changed or cut answers refused. Only test-network paths are allowed, and a PIN that can't be right is refused before the card.
- **Against the simulated card, on regtest** (`tests/simulated.rs`, needs `BITCOIND_EXE`). The simulated card (feature `simulated-card`) answers the commands as the applet does, from its source: secure channel, PIN tries, signed keys, DER signatures, optionally high-S.
  - **Works:** the card's key is a `tpub` at `m/87'/1'/0'`; the card plus PHONE, or plus HELPER, spends, in plain Savings and in Savings with a beneficiary, and the node relays it even when the card signs high-S; the card plus PHONE signs the yearly check-in, which still passes `check_checkin`.
  - **Refused, with nothing signed and the PSBT unchanged:**
    - the card alone: Satkeep refuses to finalize, and the node refuses it built by hand. With a beneficiary, also one block before the heir delay and after it, through the 2 of 3 and through the heir path (the node: `non-BIP68-final` early, the script failing after);
    - a wrong PIN, five of them (blocked, and then even the right PIN), and signing without the PIN, in both shapes;
    - a card that isn't the wallet's DEVICE, including one that holds the wallet's HEIR key;
    - the Taproot version of Savings with a beneficiary, with nothing at all sent to the card;
    - a mainnet path in the payment (and the card never asked for one);
    - a coin whose script is another wallet's: one with the same PHONE, DEVICE and HELPER but another HEIR, or another heir delay, whether it's that wallet's coin or this wallet's coin with that script put in;
    - a card whose signature isn't DEVICE's;
    - signing twice.
- **The CLI** (`crates/satkeep-cli/tests/card.rs`), with no card: a wallet with a beneficiary is shown for approval and then the card is looked for (and an empty PIN is refused before it's sent, so the test is safe with a real card on the reader), a declined payment never looks for a card or reads the PIN, and `--card` takes no key file, `--key-stdin` or `--ledger`.
- **The simulated card isn't the applet.** The real check is the hardware steps below, on the test card. A Java Card simulator (jCardSim) running Satochip's own applet in CI is proposed for step 3.

### Assumptions (step 2)

- **With a beneficiary, the card is only ever DEVICE.** Its signature counts once in the 2 of 3 and never for the heir path, which needs HEIR's own signature after the heir delay. A card can't be HEIR in this version: `satkeep` would need a way to sign the heir path with a card, which isn't asked for.
- **Check-ins and moves** are signed like any other payment: the CLI's own checks (`check_checkin`, `check_move`, the fee ceiling) run before the payment is shown, and the card signs as DEVICE.
- **The card has no screen,** so the approval is on the computer (`Approve? (y/N)`), and the card trusts whatever the computer sends once its PIN is in. A computer that's been taken over can get the card to sign a payment of its own choosing. Moving Savings still takes a second key, but that key may be on the same computer or phone: see [What the card can't do](#what-the-card-cant-do-part-a-step-6).
- **The card's answers aren't authenticated by the channel:** the applet sends no MAC on its answers. So no answer is trusted for what it says. The status words and the first status read aren't even encrypted. An answer doesn't say which path it's for either, so `public_key` refuses the same key for two paths: otherwise an earlier answer, given again by something between the card and Satkeep, could pass the master key off as DEVICE's. Every key the card gives is checked against its authentikey's signature (as pysatochip does) and against the key the wallet expects, and every signature against DEVICE's key, before anything is kept.
- **The channel isn't tied to a genuine Satochip yet.** The authentikey is read from the card itself, and must have signed every channel used, the one that carried the PIN included. That can be checked only after the PIN is sent. The applet always signs (its source, tag `v0.12`, `InitiateSecureChannel`). The real test card passes with that required ([22 December 2026](#result-the-stricter-channel-passed-on-the-test-card-22-december-2026)). Satkeep doesn't check it against Satochip's certificate (authenticity) yet. For signing it doesn't matter much: a card that isn't DEVICE can't make DEVICE's signatures. It does matter when the card's key is read to make a wallet: a fake card, or something between Satkeep and the real one that plays a fake card from the start, could give its own key as DEVICE's. It could also learn the PIN.
- **PIN:** 4 to 16 characters, as the applet requires. Satkeep refuses anything else before sending it, so it can't cost a try. It's typed unseen (`rpassword`), or read from standard input with `--pin-stdin` (for tests), never taken as an argument, never printed or logged, and wiped from memory once sent.
- **Exclusive access:** the reader is held for `satkeep` alone while it runs, so no other program can send the card commands mid-payment.
- **Applet 0.12 or newer,** and 2FA off (Satochip's setup leaves it off).
- **The card's derivation cache:** if the card says it's full (`0x9C01`), the command is sent again with the cache-emptying flag, as pysatochip does.

#### What the card can't do (Part A, step 6)

For the outside review. **The card's signature shows that someone had the card and its PIN. It doesn't show what they meant to approve.**

- **It can't show anything.** With no screen, the owner can't check a payment's address, amount or network fee on the card, or a Savings address before receiving to it or moving to it. They see only what the computer shows.
- **It can't check what it signs.** It's sent a 32-byte hash, never the payment, and it doesn't know about networks. Every check is Satkeep's, on the computer, so a computer that's been taken over can skip them all.
- **It can't ask about each payment.** In the applet's source (tag `v0.12`, which is 0.12-0.5), one PIN entry lasts until the card is reset, taken off the reader or selected again, and there's no limit on how many signatures it gives in that time. `satkeep` asks for the PIN on every `sign` and resets the card when it's done. Other software doesn't have to.
- **It can't take a signature back.** One made in secret can be kept and used later, for as long as its coin hasn't been spent.
- **It can't hide the PIN from the device it's typed on.** The secure channel protects the PIN on its way to the card, not at the keyboard. A computer that's been taken over can read the PIN, then use the card whenever it's on the reader. A copied PIN is no use without the card.

**What that puts at risk.** This assumes the owner uses the card and types its PIN on a device that's been taken over:

| Taken over | What it can move |
| --- | --- |
| A computer with none of the other keys on it | Nothing alone: the card is one key of three. But it can show one payment and have the card sign another. That's caught only if the second key's owner checks the payment on a different device. |
| A computer that also holds PHONE's or HELPER's key, as in this repository's test runs | All of Savings |
| The phone, once the card is tapped to it and the PIN is typed on it (`docs/milestone-3.md`, Part C) | All of Savings, from one tap: it can use PHONE's key, and PHONE and the card are 2 of the 3 |

**What limits it:**

- **The helper's rules, only where the helper signs.** They're meant to limit and delay payments approved by PHONE and HELPER. A payment approved by PHONE and the card already has its 2 of 3, so the helper is never asked and can't hold or refuse it. `docs/milestone-3.md` says the helper's rules limit the damage. For a phone that's been taken over and then used with the card, they don't.
- **The helper doesn't exist yet.** It's proposed as Milestone 4. Until then no limit or hold applies to any Savings payment.
- **A second key with its own screen does help.** The Ledger shows the payment itself, so a changed address or amount can be seen before it signs (`crates/satkeep-ledger/README.md`).
- **A fingerprint wouldn't change this.** Card version 2 (brief 3.25) would show who approved, not what.

**What's accepted so far:** `docs/milestone-3.md` says the brief accepts a card with no screen for version 1 (3.25: a tap, and a PIN typed on the phone). Brief 3.25 itself compares the PIN with a fingerprint. It doesn't mention the missing screen, or a phone that's been taken over and has the card tapped to it. Brief 3.27 says a compromised phone exposes at most the Face ID limit a day. That doesn't hold once the card is used with that phone.

**Questions for the outside review:**

1. Is a card with no screen acceptable as DEVICE when the phone it's tapped to holds PHONE? If so, up to what amount, and what should the owner be told?
2. Should larger Savings call for a second key with its own screen? Making the helper part of payments by PHONE and the card would change the Savings rules, so it isn't proposed here.
3. Satochip has an optional second-device approval for every signature (its 2FA). Could it stand in for a screen? We haven't looked into it: for now, Satkeep refuses a card that has it on.

### On the test card (Brent, on his PC)

These use the test card `2f2817b2` only, already set up with your test PIN and a random seed. **Never your other two cards.** The PIN is typed only at `satkeep`'s prompt, which doesn't show it. Nothing it prints is secret.

You need the reader plugged in, the test card on it, and a regtest node running, as for the CLI demo (`crates/satkeep-cli/README.md`).

```powershell
# 0. Build, and use a separate folder so the demo's keys and wallets stay as they are.
cargo build -p satkeep-cli
$tf   = ".\target\debug\satkeep.exe"
$bcli = "C:\Program Files\Bitcoin\daemon\bitcoin-cli.exe"
$env:SATKEEP_HOME = "$env:USERPROFILE\.satkeep-card"
$keys = "$env:SATKEEP_HOME\regtest\keys"

# 1. DEVICE's key, from the card: type the PIN when asked.
$device = (& $tf card-key | Where-Object { $_ -like "  *" }).Trim()
$device                                                  # DEVICE's key: send this back

# 2. Fresh PHONE and HELPER keys, and plain Savings with the card as DEVICE.
$phone  = (& $tf keygen --name phone  | Where-Object { $_ -like "  *" }).Trim()
$helper = (& $tf keygen --name helper | Where-Object { $_ -like "  *" }).Trim()
& $tf create --phone $phone --device $device --helper $helper

# 3. Fund it: one block's reward, then 100 blocks to an address nobody can spend from.
$nums = (& $bcli -regtest getdescriptorinfo "rawtr(50929b74c1a04954b78b4b6035e97a5e078a5a0f28ec96d547bfee9ace803ac0)" | ConvertFrom-Json).descriptor
$burn = (& $bcli -regtest deriveaddresses $nums | ConvertFrom-Json)[0]
$null = & $bcli -regtest generatetoaddress 1 (& $tf address).Trim()
$null = & $bcli -regtest generatetoaddress 100 $burn

# 4. Pay with the card and PHONE.
& $tf send --to $burn --amount 1 --out pay1.psbt
& $tf sign --psbt pay1.psbt --card                       # answer y, then type the PIN
& $tf broadcast --psbt pay1.psbt                         # refused: one approval isn't enough
& $tf sign --psbt pay1.psbt --key-file $keys\phone.key   # answer y
& $tf broadcast --psbt pay1.psbt                         # sent
```

**Send back** the output of steps 1 and 4. It holds public keys, amounts and txids, and nothing secret. Step 1's key should be the one step 1 of the findings recorded (`02fafef8…` at `m/87'/1'/0'`); I'll check it against the `tpub`.

- **"No card reader found" or "no Satochip found":** plug the reader in, or put the card on it.
- **"in use by another program":** close Satochip-Utils or anything else using the reader.
- **Never type a wrong PIN on purpose.** That's the standing rule for this card (22 December 2026): five wrong PINs in a row lock it for good. That a wrong PIN is refused is tested on the simulated card.
- **If the card ever shows fewer than 5 tries left, stop,** and tell the reviewer before typing a PIN. The probe's `status` shows the tries before it asks for one.

#### Result: passed on the test card, on regtest (16 December 2026)

Brent ran the steps above on `2f2817b2` (applet v0.12-0.5), with a local regtest node. Step 5, one wrong PIN on purpose, was in the steps then. It has been removed, and isn't to be repeated on this card.

| Step | What happened |
| --- | --- |
| 1. `card-key` | `[3322bf35/87'/1'/0']tpubDDPAtESnAS7Gc5HpKGuW8arhoui7Lh9fbTjqUoaBYuc3kuAftoy2trp9u8wyvexkwd2ntJxv5AFzzJCy2rPNkhc6tQ6rv83Yn2TowNjm2qt/<0;1>/*`. It decodes, with a valid checksum, to depth 3, child `0'` and the public key `02fafef8…c6cdfe`: **the key the probe read at `m/87'/1'/0'` in step 1.** |
| 4. `pay1`: the card signs | ✅ the card signed |
| 4. `pay1`: broadcast with the card alone | ✅ refused: *"not enough keys have approved this payment"* |
| 4. `pay1`: PHONE signs, then broadcast | ✅ sent, txid `55d17b4d2613070055225889b7fb0ab340c58b1bdb20269258cba968e96e5930` (regtest) |
| 5. `pay2`: a wrong PIN | ✅ refused: *"wrong PIN; nothing was signed. 4 tries left before the card blocks its PIN for good."* |
| 5. `pay2`: the right PIN | ✅ *"Added 1 signature to pay2.psbt."* |

So on the real card, as in the simulated tests:
- the card's key is DEVICE's key;
- it signs plain Savings with ECDSA, and the node accepts the result;
- it can't approve a payment alone;
- a wrong PIN signs nothing.

The PIN was typed only at `satkeep`'s prompt, and nothing above is secret. Signet with the card is Part A, step 5, done on 19 December 2026: [`docs/satochip-signet.md`](../../docs/satochip-signet.md).

#### Result: the stricter channel, passed on the test card (22 December 2026)

Since #73, Satkeep refuses a card that hasn't signed every secure channel used, and never sends the PIN twice. That had only been tested on the simulated card. Brent ran `card-key` on `2f2817b2` with it before the merge, at about 17:18 Denver time, with `satkeep` built from `85dcb2d`.

| Step | What happened |
| --- | --- |
| The probe's `status`, before | Card `2f2817b2`, applet v0.12-0.5, set up, seeded, 2FA off. **PIN tries left: 5.** PUK tries left: 1. Authenticity skipped |
| `card-key`, with the right PIN | ✅ No error. The key is, character for character, the one the card gave on 16 December (`-ceq` said `True`) |
| The probe's `status`, after | ✅ **PIN tries left: 5.** The right PIN was typed here too, so the authenticity check ran, and passed ("Authenticity", below) |

So the real card signs its channel, as the applet's source says, and the stricter checks accept it. The right PIN was typed twice in all, and no wrong one. Nothing was signed, and no payment was made.

**Not covered:** signing a payment since the change, which uses the same unlocking, and anything over NFC.

## Step 1: findings

Step 1 answered four questions before any signing code depended on the card:

1. Which applet version is on each card?
2. Does the authenticity check pass, using Satochip's certificate?
3. Can the card sign what Savings needs?
   - ECDSA, for plain Savings (`wsh(sortedmulti(2,…))`).
   - Schnorr with an untweaked key, for a Taproot script-path spend (Savings with a beneficiary as it was until brief 3.43, the `multi_a` leaf; it's P2WSH with ECDSA now).
4. What are the PIN rules?

Each answer has two parts:
- **From the source:** what Satochip's open-source applet and client say.
- **On the card:** what Brent's test card actually did, from the probe in `probe/`, run on 13 December 2026. That's card `2f2817b2`, the first 8 characters of its serial's SHA-1.

### Conclusion (13 December 2026)

**Brent's cards ship with applet v0.12-0.5.**
- That's before Satochip added Schnorr signing (v0.14). On the test card, both Schnorr commands were refused as unknown instructions (`0x6D00`).
- **These cards can sign plain Savings,** SegWit `wsh(sortedmulti(2,…))` with ECDSA. The test card made a valid ECDSA signature with DEVICE's key at `m/87'/1'/0'`.
- **They couldn't sign Savings with a beneficiary as it was then,** the Taproot shape, which needs Schnorr. Following `docs/milestone-3.md` ("If it can't, stop and report"), **the Taproot shape stopped here for these cards.**
- Plain Savings with this card can go on to Part A, step 2.
- **Upgrading the test card's applet** to v0.16 was planned (`applet-upgrade-plan.md`), and **stopped at gate 0 on 16 December 2026:** Satochip says its production cards are locked. Nothing was run on any card.
- **Brief 3.43 (16 December 2026)** moved Savings with a beneficiary from Taproot to P2WSH (merged in #47), which these cards can sign with ECDSA. Enabling the card for it is Part A, step 3's last bullet, done in this PR on the simulated card (`docs/milestone-3.md`).

### Satochip's answers (16 December 2026)

What Satochip told Brent in reply to gate 0 of the upgrade plan. **These are Satochip's statements, not checked on a card here.**

1. **Production cards are locked.** Satochip manages their GlobalPlatform keys, so the card's owner can't replace the applet. So the upgrade plan stopped for Brent's cards, and **GlobalPlatform's default key is never tried on them.** Satochip's **DIY cards** come unlocked, for development.
2. **v0.16 is a pre-release.** Shop cards with it are planned for **early 2027**.
3. **Untweaked Schnorr with a BIP32-derived key works in v0.16,** in three commands in one session:
   1. `getBIP32ExtendedKey` (`INS 0x6D`) derives the key;
   2. `INS 0x7C` with **P1 = `0xFF`** (the key just derived) and **P2 = `0x01`** (bypass: no tweak) stages it;
   3. `INS 0x7B` signs the sighash.

   This matches what the source said (Findings, "Schnorr with an untweaked key"), and is how a v0.16 card would sign a Taproot script path.
4. **Watch-outs,** which Satkeep would have to handle on a v0.16 card:
   - **The bypass needs the Nostr policy on, as well as the Schnorr policy.** Both are feature policies the card reports in its status.
   - **The card signs any hash it's given.** It doesn't see the transaction. (The same as for ECDSA: Findings, "Common to both".)
   - **One staged key per session.** Staging another key replaces the first, so each coin's key is staged, then signed, before the next.
5. **No seed made on the card,** in any version. **v0.16 adds `INS_GET_RANDOM` (`0x30`),** random bytes from the card's own generator, which a host could use when making a seed. The seed question stays open (Findings, 5).

### Satochip's answers (24 December 2026)

What Satochip told Brent in reply to the questions in [`docs/phone-key-backup.md`](../../docs/phone-key-backup.md) (3.3), in our words. **These are Satochip's statements, not checked on a card here.**

1. **The chain code from `0x6D` won't change.** It's standard BIP32: the same seed and path give the same one in every version of the applet. But software treats chain codes as public, so a path used for a secret has to be used for nothing else, with every step hardened.
2. **ECDSA nonces come from the chip,** and have to be treated as random. So **never derive a secret from a signature.** Signing payments isn't affected.
3. **The chip, and a stolen card in a lab:**
   - v0.12 shop cards use NXP's J3R180. Satochip knows of no independent lab test of getting keys out of it.
   - v0.12 keeps the keys it has derived in the card's lasting memory, encrypted with an AES key that's also on the card. v0.16 no longer keeps them.
   - The applet's HMAC-SHA512 runs in software. For someone holding the card, that's a possible side channel: a way to learn a key by measuring the chip while it works.
   - So v0.16 is the better base for a Satkeep card.
4. **An HMAC command behind the PIN, and a seed made on the card:** Satochip welcomes both, but promises neither for the cards planned for early 2027.
5. **A second applet** is possible on a custom card, if it's loaded before the card is locked. Each applet keeps its own PIN.
6. **iPhone:** their Swift SDK supports v0.12 over NFC, including `0x6D` with up to ten steps. They gave no timing. To measure it, use a path the card has never been asked for, because v0.12 remembers the ones it has.

### Findings

#### 1. Applet version

**From the source** ([SatochipApplet](https://github.com/Toporin/SatochipApplet), releases and tags):
- **Schnorr arrived in v0.14:**
  - v0.14-0.1 added Schnorr signing (beta).
  - v0.14-0.2 (tag `v0.14-0.2`, December 2024, a pre-release titled "Schnorr support for Taproot & Nostr") added "an option to bypass key tweaking". That's the untweaked signing this project needs.
- **The newest release is v0.16-0.2,** a pre-release. It keeps protocol 0.16, the same commands and APDU formats as v0.16-0.1.
- **v0.16-0.1 changed three things:**
  - the Taproot tweak became BIP341-exact (before, a non-empty merkle root was mixed with XOR);
  - derived and tweaked keys are cleared when the card is deselected, so derive, tweak and sign must happen in one session;
  - factory reset became a single command.
- **GET STATUS (`0x3C`)** needs no PIN and no secure channel. It returns the protocol and applet versions first, then the PIN and PUK tries left, then flags: 2FA, seeded, set up, secure channel. Applets after v0.14-0.2 add Schnorr and Nostr feature policies.
- **Hardware:** Schnorr needs a card with SHA-512, `ALG_EC_SVDP_DH_PLAIN_XY`, and an RSA engine that the applet uses for big-number arithmetic.

**On the card** (`2f2817b2`, fresh):
- **Applet v0.12-0.5:** protocol 0.12, applet 0.5.
- **State:** not set up, not seeded, secure channel required.
- **Feature policies:** v0.12 has none, so the Schnorr and Nostr policies are absent.
- **Untweaked Schnorr expected from its version:** no.
- Brent reports his other two cards also ship with v0.12. Their status hasn't been read with the probe.

#### 2. Authenticity

**From the source** (pysatochip `card_verify_authenticity`):
- It needs no PIN.
- It reads the card's device certificate (`INS 0x93`) and checks three things:
  1. the certificate's subject is the SHA-1 of the card's serial number (its GlobalPlatform CPLC);
  2. the certificate chains to Satochip's root CA through Satochip's sub-CA, both bundled in pysatochip (`pysatochip/cert/`);
  3. the card proves it holds the certified key, by a challenge-response on 32 random bytes.
- A chain that validates only against pysatochip's test CA is reported as a failure.
- It's available from applet v0.12. The certificate survives a factory reset.

**On the card** (`2f2817b2`): **it passes** (22 December 2026).
- **Fresh:** the check failed with `0x9C04`, "setup not done". On v0.12, a card that isn't set up doesn't export its certificate.
- **After setup:** `status` crashed with `PinRequiredError` in `card_verify_authenticity`, at the certificate export. On v0.12, a set-up card wants the PIN before it exports its certificate.
- **The fix:** `status` now asks for the PIN first, on a set-up card. The PIN isn't shown, and pressing Enter skips the check, since a wrong PIN uses a try. It reports any error instead of crashing.
- **The rerun:** with the right PIN, the probe said `Authenticity: PASSES`. So all three checks above passed, against Satochip's own root CA, not its test one. The probe's lines name each certificate's issuer: `Toporin Personalization Root CA 1` for the CA and the sub-CA, and `Satochip Personalization SubCA 1` for the card.
- **What it doesn't show:** this was pysatochip's check, on the PC. Satkeep doesn't make it, so it would still accept a fake card. And on a set-up v0.12 card it needs the PIN first, so it can't protect the PIN from a fake one.

##### Common to both

**From the source** (applet `Satochip.java` / `CardEdge.java`, pysatochip `CardConnector.py`):
- **BIP32 derivation:** `INS 0x6D` derives a key at a path of up to 10 levels. Hardened levels are allowed, so `m/87'/1'/0'` works.
- **Only public keys leave the card.** It returns the x-coordinate and a signature, and the full public key is recovered from them. Private keys never leave the card.
- **Key `0xFF`** means "the key just derived". Every signing command can use it, not only the 16 imported key slots.
- **The card signs a 32-byte hash it's given.**
  - It never sees or parses a transaction. Satkeep computes the sighash.
  - It has no screen. What that means for Savings: [What the card can't do](#what-the-card-cant-do-part-a-step-6).

##### ECDSA, for plain Savings

**From the source:**
- `INS 0x7A` (`card_sign_transaction_hash`) signs with key `0xFF` and returns a DER signature.
- The applet's own comment says the signature is **not normalised to low-S**. Satkeep must replace `s` with `n − s` when `s > n/2`, or nodes won't relay the transaction.

**On the card** (`2f2817b2`):
- **DEVICE's key at `m/87'/1'/0'`:** `02fafef8f8d5240f92099d5584e03edbb87d1a2190d280ed1d1ab74bd9b2c6cdfe`.
- **The signature:** a **valid** DER signature over the probe's test message.
- **Low-S:** its `s` happened to be low. One signature proves nothing, so Satkeep still normalises `s` every time, as the applet's comment says to.

##### Schnorr with an untweaked key, for the Taproot script path

**From the source:** this is the decisive question, and the source says **yes**:
- **Staging the key** (`INS 0x7C`, `card_taproot_tweak_privkey`) has two modes:
  - `P2 = 0x00` applies the BIP341 tweak;
  - `P2 = 0x01` copies the key **as it is**: the "bypass", which the release notes describe for Nostr with "no key tweaking".
  - In the current source (v0.16), both modes take key `0xFF`, the derived key, not only an imported slot. For v0.14-0.2 the client passes `0xFF` the same way, but I couldn't read that version's handler line by line, so the card has to confirm it.
  - From v0.16, the bypass needs the card's Nostr feature policy on, which it is by default.
- **Signing** (`INS 0x7B`, `card_sign_schnorr_hash`) makes a BIP340 signature, 64 bytes, over the 32-byte message given. It doesn't hash the message again. Its aux randomness comes from the card's secure RNG.
- **So a script-path signature is three steps in one session:**
  1. derive `m/87'/1'/0'`;
  2. stage it with the bypass;
  3. sign the BIP341 script-path sighash.

  That's exactly the `multi_a` leaf's signature by DEVICE's own key.
- **Caveats:**
  - Satochip still calls this feature beta.
  - Before v0.16-0.1, the tweak mode mixed a non-empty merkle root with XOR rather than BIP341. That doesn't affect the bypass. It also doesn't affect a key-path spend with no script tree (BIP86).

**On the card** (`2f2817b2`, applet v0.12-0.5): **refused.**
- **Untweaked Schnorr:** refused with `0x6D00`, "instruction not supported".
- **Tweaked Schnorr (key path):** also refused with `0x6D00`.

v0.12 has no Schnorr commands at all: the probe's checks (the staged key, the BIP340 signature, the BIP341 tweak) never got that far. **So Savings with a beneficiary, then Taproot, couldn't use this card,** and the Taproot shape stopped here for these cards (`docs/milestone-3.md`). Since brief 3.43 it's P2WSH, signed with ECDSA, which this card can do. See the conclusion at the top, and `applet-upgrade-plan.md`.

#### 4. PIN rules

**From the source** (applet `SETUP`, `VERIFY_PIN`, `UNBLOCK_PIN`, factory reset; pysatochip's `satochip-cli common-initial-setup`):
- **Tries:** the number of PIN tries and PUK tries is chosen at setup, from 1 to 16. The PIN is 4 to 16 characters.
- **Satochip's own setup** uses 5 PIN tries, and a **random PUK** with 1 try that's never shown to anyone. The probe does the same.
- **Wrong PINs:** each one answers `0x63Cx`, where `x` is the tries left. After the last try, the PIN is blocked (`0x9C0C`).
- **Unblocking:** the PIN can be unblocked with the PUK, but Satochip's setup makes the PUK unknowable. So in practice, **5 wrong PINs lock the card for good**. That matches the brief's "Forgot PIN" line ("After [N] wrong tries your [SECOND_KEY] locks for good"), with N = 5 if Satkeep keeps Satochip's setup.
- **Reset:** once locked, the card can only be **factory-reset**.
  - The reset erases the seed, the derived keys, the key slots, the PINs, the label and the settings. It keeps the authenticity certificate, so the card can be set up again as new.
  - From v0.16, it's one command that needs no PIN (`INS 0xFD`, P1 `0xAA`, P2 `0x55`).
  - Before v0.16 (v0.12 and v0.14), it's a sequence of removing and putting back the card. Satochip-Utils' "Factory reset" walks through it.
- **So anyone holding the card can wipe it,** but can't sign with it or read its key. For Satkeep that's the same as losing the card: the owner recovers through "I lost my second key".

**On the card** (`2f2817b2`): as the source says.
- **Setup:** done, with 5 PIN tries and a random PUK that was thrown away.
- **No PIN:** the card refused to give DEVICE's key.
- **One wrong PIN:** refused, with 4 tries left, and still no key.
- **The right PIN:** the tries went back to 5.

The probe doesn't run the tries out, since that would lock the card.

#### 5. Other findings for the outside review

- **The seed can't be made on the card.**
  - The applet only imports a seed (`INS 0x6C`, 16 to 64 bytes). There's no on-card generation in the source.
  - This conflicts with `docs/milestone-3.md`'s ground rule that "each card's seed is made on the card".
  - The probe does the next best thing: 32 random bytes, made in memory on the PC, handed to the card once through the secure channel, and never shown or kept. Nobody can ever see that card's seed.
  - **Brent's decision (11 December 2026):**
    - **For this test card,** a seed made by the PC is fine.
    - **The real product still needs a decision.** Satochip's answer (16 December 2026): no on-card seed in any version, but v0.16 adds `INS_GET_RANDOM` (`0x30`), the card's own random bytes. On 24 December 2026 it said a seed made on the card would be welcome, but isn't promised for early 2027's cards. If the phone made the card's seed at setup, the phone would briefly hold 2 of the 3 Savings keys: its own phone key, and the card's seed until it's handed over and wiped. Together those can move Savings. The brief's rule is that no one key, or one place, can move Savings alone. So this needs a decision, then the outside review.
- **The secure channel:**
  - It's required for every command except GET STATUS and the two that open the channel.
  - It uses ECDH on secp256k1, then AES-128-CBC and HMAC-SHA1 with a counter against replays.
  - The client learns the card's channel key from the card itself, so it should check that key against the authenticity certificate.
  - It's marked for the outside review, as Part A, step 2 asks.
- **Networks:** the card doesn't know about networks and will derive any path, mainnet included. **Confirmed on `2f2817b2`:** it derived `m/87'/0'/0'`. Satkeep must refuse a mainnet path before anything reaches the card, as the Ledger code does. That was a public key from a test seed.
- **2FA:** the card's optional 2FA (an HMAC from a second device for every signature) stays off, as Satochip's setup leaves it.
- **Updating a card:** shop cards come with the applet installed. **Satochip says they're locked** (16 December 2026): the owner can't replace the applet. Only Satochip's DIY cards are unlocked.

### The steps (on Brent's PC)

These need the USB card reader and the cards. **They never ask for your PIN in a chat.** Only the probe asks for it, in the console, without showing it. Nothing the probe prints is secret: copy its output into the PR.

#### Before you start

- **The cards:**
  - Use **one** card for the test (step 5), a fresh one that has never been set up.
  - The other cards only get a status read (step 4), which changes nothing.
  - Put a sticker on the test card ("Satkeep test card 1").
- **The test PIN:** choose one for that card that you use nowhere else. Keep it in your own notes, never in a chat or a file in the repo.
- **Python:** the PC has Python 3.14, which works: `pyscard` 2.3.2 publishes a Windows wheel for it.
- **The reader:** Windows' Smart Card service starts on its own when you plug the reader in.

#### 1. Install the probe's packages (once)

In PowerShell:

```powershell
cd C:\Users\Brent\Documents\twofold\crates\satkeep-satochip\probe
python -m venv .venv
.venv\Scripts\python.exe -m pip install --require-hashes --only-binary :all: -r build-requirements.txt
.venv\Scripts\python.exe -m pip install --require-hashes --only-binary :all: --no-binary pyaes --no-build-isolation -r requirements.txt
```

**What this installs,** into `.venv` (which git ignores), not into your Python:
- `pysatochip` 0.18.10, Satochip's own client library;
- `pyscard` 2.3.2, which talks to the reader;
- everything they need on Windows with Python 3.14: `cryptography` 50.0.2, `cffi` 2.1.1, `pycparser` 3.12, `pyopenssl` 26.4.0, `pycryptodomex` 3.24.2, `certifi` 2026.11.20 and `pyaes` 1.6.1.

**How it's pinned:**
- **Every package is pinned with its SHA-256 hash** (`requirements.txt`), and pip refuses anything else (`--require-hashes`).
- **Every version was at least 14 days old** on 11 December 2026. cryptography 51.0.1 and pyOpenSSL 26.5.1 were too new, so the probe uses 50.0.2 and 26.4.0. pyOpenSSL 26.4.0 also requires cryptography below 51.
- **Wheels only** (`--only-binary :all:`), so nothing is built on your PC, **except pyaes.**
  - pyaes (1.6.1, 2017) is published as source only, so pip builds it (`--no-binary pyaes`). Its hash is still checked.
  - The build uses `setuptools` 84.2.1, installed first from `build-requirements.txt`, hash-pinned and as a wheel. `--no-build-isolation` makes pip use that setuptools instead of fetching an unpinned one.

If pip stops with a hash or version error, nothing has been installed outside `.venv`. Send me the message.

#### 2. Check the probe itself (no card needed)

```powershell
.venv\Scripts\python.exe satochip_probe.py selftest
```

It should say the verifier and the tweak **PASS** the official vectors (BIP340, BIP86).

#### 3. Plug in the reader

Plug the reader into a USB port and leave it empty.

#### 4. Read each card (changes nothing)

Put one card on the reader, then:

```powershell
.venv\Scripts\python.exe satochip_probe.py status
```

Do this for each of the three cards. Each prints its version, whether it's set up and seeded, its tries left, and whether authenticity passes.

A fresh card needs no PIN. On a card that's set up, like the test card after step 5, v0.12 exports its certificate only after the PIN:
- **`status` asks for it** first, without showing it.
- **Press Enter to skip** the authenticity check instead.
- **A wrong PIN uses one of the card's tries,** and the probe then reports it rather than retrying.

#### 5. Test one fresh card

Put the test card on the reader. Its status should say `Set up: False`.

```powershell
.venv\Scripts\python.exe satochip_probe.py test
```

The probe asks for your new test PIN twice. It's not shown, and you type nothing else. It then does the following, printing each result:
1. Sets up the card with 5 PIN tries and a random PUK it throws away.
2. Gives the card a random seed nobody sees.
3. Checks that the card refuses without the PIN, and after one wrong PIN.
4. Unlocks the card with your PIN, which gives the try back.
5. Reads DEVICE's key at `m/87'/1'/0'`.
6. Signs two test messages (not transactions): ECDSA, then untweaked and tweaked Schnorr.
7. Notes whether the card derives a mainnet path.

The probe refuses a card that's already set up or seeded, and changes nothing on it.

**Afterwards,** that card stays set up with your test PIN and its random seed. It's the test card for the next steps. If it ever needs to start over, use Satochip-Utils' "Factory reset".

#### 6. Send the results

Copy the output of steps 2, 4 and 5 into the PR, or a chat. It holds versions, flags, public keys, test messages and signatures, and nothing secret. The "on the card" rows above are then filled in from it.

#### If something goes wrong

- **"No card found":** the card isn't on the reader, or the reader isn't plugged in. The probe waits up to 10 seconds for pysatochip to connect to the card.
- **`status` asks for a PIN:** the card is set up, and on v0.12 its certificate needs the PIN. Type it, which isn't shown, or press Enter to skip the authenticity check.
- **The test card says `Set up: True`:** don't run `test` on it. Pick another card, or tell me.
- **The PIN is typed wrong twice in a row:** nothing is sent. The probe checks the two entries match before touching the card.

### Assumptions

Each one is written down here, as the project rules require.

- **Key path `m/87'/1'/0'`:** the same test-only placeholder as every Satkeep key.
- **PIN tries 5, PUK random:** Satochip's own defaults, and **Brent's decision (11 December 2026): 5 tries.** So brief Section 19's "Forgot PIN" line reads "After 5 wrong tries…", and 5 wrong PINs lock the card for good.
- **The probe's packages are hash-pinned and at least 14 days old,** wheels only except pyaes. See "The steps", step 1.
- **The probe uses Satochip's own Python client (`pysatochip`).** It's maintained by Satochip and LGPL-3.0, so it's fine for a findings tool. Part A, step 2 chooses how the Rust crate talks to the card. `docs/milestone-3.md` asks to prefer an existing implementation, and otherwise to port it with established crypto crates.
- **The test messages are SHA-256 of fixed strings,** printed with their signatures. They're never transactions.
- **The probe's BIP340 verifier follows BIP340's reference code** and only verifies. It's checked against the official test vectors before every test run. ECDSA is verified with `cryptography`.
- **Sources:** SatochipApplet's source at tags `v0.14-0.2` and `master` (v0.16-0.2), its releases page, and pysatochip `master` (0.18.10), read on 11 December 2026. Brent's cards may run an older applet than either. Section 1 of the probe's output says which.
