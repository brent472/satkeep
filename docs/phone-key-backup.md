# Phone key backup: research and proposed design

**Status:** research approved (decisions D1–D7, section 8), then updated for master brief v3.8. The prototype in section 9 is built in the same PR as this document.

The requirements come from the master brief v3.8 (private repo `brent472/satkeep-private`):
- Section 04, *Phone key backup* and *Threats to address*
- Section 13, the two open decisions on the backup
- the Section 19 screens: *Onboarding: back up your phone key*, *Restore a wallet*, *Protection*, *Recover my account* and *Settings*

This document doesn't reproduce the brief's text. Where it says a screen "promises" or "shows" something, it paraphrases what the copy requires the design to do.

Everything here is on test networks only, like the rest of Satkeep. Sources are linked inline. Anything marked **unconfirmed** wasn't verified against a primary source; treat it as a lead, not a fact.

## Contents

1. [What the design has to do](#1-what-the-design-has-to-do)
2. [Proposed design](#2-proposed-design)
3. [Which security devices can unlock a backup](#3-which-security-devices-can-unlock-a-backup)
4. [Encryption library](#4-encryption-library)
5. [The recovery contact: helping unlock without reading](#5-the-recovery-contact-helping-unlock-without-reading)
6. [Where the backup lives](#6-where-the-backup-lives)
7. [Threats](#7-threats)
8. [Decisions for you](#8-decisions-for-you)
9. [Prototype plan (after approval)](#9-prototype-plan-after-approval)

## 1. What the design has to do

From the brief, and from what the screen copy commits us to:

| # | Requirement | Comes from |
| --- | --- | --- |
| R1 | The phone key (its 12-word BIP39 phrase) is encrypted on the phone, and the ciphertext is stored in the person's personal cloud account (iCloud on iPhone, Google Drive on Android). There's nothing to write down in the main flow. | Section 04; backup onboarding screen |
| R2 | The cloud copy alone reveals nothing. Unlocking it needs the security device (the "second key"). | Section 04; backup onboarding screen |
| R3 | Satkeep's servers (the helper) store neither the backup nor **even a fragment** of what unlocks it. So restoring someone's phone key is impossible for them. | Section 04; backup onboarding screen |
| R4 | Restore on a new phone needs only the cloud login used before plus the second key, with **no delay**, and it brings back both wallets. | *Restore a wallet*; *Recover my account*, lost phone |
| R5 | Before unlocking, the restore screen shows the date of the backup it found. | *Restore a wallet* |
| R6 | The wrong second key gets its own clear error. | *Restore a wallet* |
| R7 | The old phone is alerted when the phone key is restored somewhere else. | *Restore a wallet* |
| R8 | When the second key is replaced, the backup is locked to the replacement instead. A lost or stolen old device also means a new phone key, swept in the one transaction that moves Savings. That way, old cloud copies open nothing of value. | Section 04; *Settings* |
| R9 | Lost phone **and** second key: the recovery contact helps open the backup straight away, but can never read it on their own. Once a new phone has restored, big Savings payments from it wait a few days in a helper hold, with alerts to all the owner's devices and contacts. | Section 04; *Recover my account*, lost both; Section 13 |
| R10 | No second key yet: no backup, so the app asks for a second key first. | Backup onboarding screen; Section 13 |
| R11 | The backup is under 1 MB. | Backup onboarding screen, the "no space" error |
| R12 | An advanced, opt-in export shows the 12 words, from Settings only. | Section 04; *Settings*, Recovery kit |
| R13 | Unlocking the backup or signing must require the security device's own PIN or fingerprint, since a taken-over cloud account plus a stolen device would otherwise add up to 2 of 3. | Section 04, *Threats* |
| R14 | It must cover the four threats asked for: cloud account takeover, a stolen device, malware on the phone during restore, and a stale backup after the device is replaced. | Work queue |
| R15 | If Satkeep disappears, the owner can still restore from a file they can reach without our app (an exit kit holding the locked backup) plus the second key, with an open-source tool. | Owner's instruction for this PR; see section 6.2 |

R11 is easy: the backup is a few hundred bytes.

R1, R4, R5, R6 and R12 are covered by the design in section 2.

The first version of this document raised four questions. v3.8 of the brief settles them:
- **R3 with R9:** the contact unlocks right away, with no wait on the unlock, and the helper holds no part of any key. The protection moves to Savings: a few days' hold on large payments after a restore. See section 5.
- **R7:** a thief with the cloud account and the second key can still unlock without contacting us, so the alert stays best-effort (section 7.1). The Savings hold after a restore doesn't depend on it.
- **R8:** deleting files can't stop an old device opening old copies of the backup. Replacing the phone key when a device is lost or stolen makes those copies worthless. See section 7.3.
- **R2/R9 vs the copy:** the backup screen's copy now says the recovery contact can help if both are lost (v3.7–3.8).

## 2. Proposed design

### 2.1 What's in the backup

The exact format, with test vectors, is now [`backup-format.md`](backup-format.md); this section is the design it came from.

One file, under 1 KB:

```text
header (plain, but authenticated):
  format version            1
  wallet id                 random 16 bytes, made when the wallet is created
  created                   date (shown on the restore screen, R5)
  lock entries, one per unlock path:
    kind                    "device" (reserved, not yet built: "contact")
    device id               hash of the device's public identity at the unlock path (R6)
    unlock method           e.g. slip11-cipherkeyvalue, ecdh, msg-signature, hmac-secret
    method parameters       path, label or salt; ephemeral public key for ECDH
    wrapped data key        XChaCha20-Poly1305(KEK, data key), with its nonce
body:
  XChaCha20-Poly1305(data key, payload), with its nonce; header as associated data
payload:
  the phone key's 12 words
  the wallet's public setup: the Savings descriptor and delays (so Savings comes back too, R4)
```

**How the pieces fit:**
- **Data key:** a fresh random 32-byte key for every backup. It encrypts the payload, and it's what gets "locked" with each unlock path.
- **KEK:** each lock entry wraps the data key under a KEK. The KEK is `HKDF-SHA256(secret from the device, salt = wallet id, info = "satkeep/phone-key-backup/v1" ‖ device id ‖ method)`.
  - This binds every wrap to this wallet, this device and this format, which Bitkey's own construction doesn't do ([`ssb.rs`](https://raw.githubusercontent.com/proto-at-block/bitkey/main/core/crypto/src/ssb.rs) uses an empty info and no associated data).
- **Associated data:** the whole header is authenticated, so changing the date, the device id or a lock entry makes decryption fail.

### 2.2 The four flows

- **Back up** (needs a second key, R10). The phone:
  1. makes a data key and encrypts the payload with it;
  2. asks the second key for its unlock secret (or, for an ECDH device, does the ECDH itself);
  3. wraps the data key and writes the file to the cloud.
  - Wiping memory: the phone wipes the data key and the secret. The phrase stays in the phone's own protected storage.
- **Restore** (R4–R6).
  1. Sign in to the cloud, then read the header.
  2. Show the backup's date.
  3. Check that the connected device's id matches a lock entry, so a wrong device gets the "wrong key" error before any unwrap.
  4. The device unlocks (PIN or fingerprint on the device), the KEK is derived, and the data key is unwrapped.
  5. The payload decrypts into the app's protected storage. It's never shown, never copied, never logged.
- **Replace the second key** (R8).
  1. Make a **new** data key and re-encrypt under it for the new device.
  2. Write the new file, delete the old one, and check that no old copy is left where the API lets us look.
  3. The old device's wrap is useless against the new file. Old copies are another matter (section 7.3).
- **Check-in** (once a year, with a beneficiary).
  - The check-in already needs two keys. When the second key is one of them, the app also unlocks the backup's header test value, which proves the backup still opens.
  - That catches a device whose firmware changed how it answers (section 3.2) before it's needed.

### 2.3 How this maps to the screens

| Screen | What the design does |
| --- | --- |
| Backup onboarding | Back up flow. With no second key, the app stops and asks for one (R10). Cloud not signed in and no space are reported before anything is written. |
| *Restore a wallet* | Finds the file, shows its date from the header, and checks the device id first, so "wrong key" is its own error. |
| *Restore a wallet*, alert to the old phone | Restoring registers the new phone with the helper (it has to, to co-sign Savings), and the helper pushes the alert to the old phone. A thief who skips the app skips the alert; see section 7.1. |
| *Protection* row for the backup | The file's date, and which device locks it. |
| *Recover my account*, lost phone | Restore flow, with no delay. |
| *Recover my account*, lost both | Section 5. |
| *Settings*, recovery kit | The opt-in written backup shows the 12 words from the phone's own storage, never from the cloud. |
| *Settings*, new second key | Replace flow. See section 7.3 for what the promise about the old key can honestly mean. |

## 3. Which security devices can unlock a backup

### 3.1 What a device must be able to do

The device has to give the phone a secret that:
- only it can produce,
- comes out the same every time, and
- comes only after its own PIN or fingerprint (R13).

There are four ways a device can do this:

| Mechanism | How it gives a secret | Notes |
| --- | --- | --- |
| **(a) Device-side encrypt/decrypt** | e.g. Trezor's [SLIP-0011 CipherKeyValue](https://github.com/satoshilabs/slips/blob/master/slip-0011.md): an AES key derived on the device from a path and a label | Clean: the output isn't something that's ever published |
| **(b) ECDH** | The device multiplies a host-supplied public key by its private key ([SLIP-0017](https://github.com/satoshilabs/slips/blob/master/slip-0017.md)) | Clean; the device confirms on screen |
| **(c) A deterministic message signature fed into HKDF** | Sign a fixed, Satkeep-specific message with RFC 6979 ECDSA | Works widely but has real caveats (3.2) |
| **(d) Wrapping keys on a custom card** | Seal/unseal (Bitkey), or a FIDO `hmac-secret`-style secret | What the Satkeep card should do (3.3) |

### 3.2 The survey

Verdicts are from vendor docs, specs and firmware source. **No hardware was tested.**

| Device | Mechanism | On-device check | Phone transport | Verdict |
| --- | --- | --- | --- | --- |
| **Old phone or tablet with the Satkeep app** | (b) or (d): a non-exportable P-256 key in the Secure Enclave or Android Keystore, needing biometrics, used for ECDH ([Apple](https://developer.apple.com/documentation/security/protecting-keys-with-the-secure-enclave), [Android](https://developer.android.com/privacy-and-security/keystore)) | Its own biometric or passcode | Network, between our own apps | **Works.** Our code at both ends. |
| **Future Satkeep card** | (d) Design it for this: FIDO CTAP2 [`hmac-secret`](https://fidoalliance.org/specs/fido-v2.1-ps-20210615/fido-client-to-authenticator-protocol-v2.1-ps-errata-20220621.html#sctn-hmac-secret-extension) / PRF, or HPKE ([RFC 9180](https://www.rfc-editor.org/rfc/rfc9180)) decapsulation, behind the fingerprint | Fingerprint, with retry limits | NFC | **Works by design** (3.3) |
| **Trezor Safe 7** | (a) CipherKeyValue with `ask_on_encrypt`/`ask_on_decrypt` set, on a dedicated path and label ([source](https://github.com/trezor/trezor-firmware/blob/main/core/src/apps/misc/cipher_key_value.py)); (b) as a fallback | PIN; confirms the label on screen | Bluetooth on iOS and Android ([Trezor](https://trezor.io/guides/trezor-devices/trezor-fundamentals/trezor-bluetooth-connections)) | **Works with caveats:** whether a third-party app can pair over Trezor's Bluetooth protocol and make this call is **unconfirmed** |
| **Trezor Model One, Model T, Safe 3, Safe 5** | (a), as above ([Model One](https://github.com/trezor/trezor-firmware/blob/main/legacy/firmware/fsm_msg_crypto.h)) | PIN | USB only: works on Android, not on iPhone | **Works with caveats:** Android only |
| **Blockstream Jade / Jade Plus** | (c) `sign_message` without anti-exfil (RFC 6979); or BIP-85 entropy encrypted to the phone ([Jade API](https://github.com/Blockstream/Jade/blob/master/docs/index.rst)) | PIN; confirms | Bluetooth on iOS and Android; USB on Android | **Works with caveats:** unlocking a Jade goes through its blind PIN server (Blockstream's by default), so restore needs the network. Its ECDH call is P-256 for ssh/gpg identities only, so it doesn't fit. |
| **Coldcard Mk4 / Q** | (c) message signing, which is deterministic ([`msgsign.py`](https://github.com/Coldcard/firmware/blob/master/shared/msgsign.py) → [libngu](https://github.com/switck/libngu/blob/master/ngu/k1.c) → libsecp256k1's RFC 6979 default) | PIN; confirms | NFC, where the user starts NFC Tools on the device ([docs](https://coldcard.com/docs/nfc-tools/)); QR on the Q; USB on Android | **Works with caveats:** clunky, user-driven flow, and the iPhone NFC round-trip is **unconfirmed**. HSM mode must be off, since it can allow signing without approval ([docs](https://coldcard.com/docs/hsm/rules/)). The duress ("delta") PIN gives invalid signatures, which fails safely. |
| **BitBox02 (Nova for iPhone)** | (c) message signing without anti-klepto ([`signmsg.rs`](https://github.com/BitBoxSwiss/bitbox02-firmware/blob/master/src/rust/bitbox02-rust/src/hww/api/bitcoin/signmsg.rs)) | PIN; shows the message | USB-C on Android; Bluetooth on iPhone (Nova only) | **Works with caveats:** whether its signatures repeat is **unconfirmed** (its code notes it "differs from plain RFC6979"). Only standard address paths. Avoid its BIP-85 Lightning export, which is the same secret as the BitBoxApp's Lightning wallet. |
| **Ledger (Nano X, Stax, Flex)** | (c) message signing in the Bitcoin app, RFC 6979 ([`crypto.c`](https://github.com/LedgerHQ/app-bitcoin-new/blob/develop/src/crypto.c)) | PIN; confirms | Bluetooth; USB on Android | **Works with caveats:** closed OS, so a future change could break repeatability. Nano S Plus: Android only. |
| **TAPSIGNER** | Only `derive` at a dedicated hardened path, using the returned chain code as the secret ([protocol](https://github.com/coinkite/coinkite-tap-proto/blob/master/docs/protocol.md)) | 6-digit code typed **on the phone**; slows down after wrong guesses but never wipes | NFC | **Works with caveats, weak:** the secret is only as private as an xpub (any app that reads that path learns it), and `derive` moves the card's signing path, so it has to be moved back. Signing can't be used: the card's signatures are deliberately random. |
| **SATSCARD** | none | none (bearer card, no PIN) | NFC | **Can't** |
| **Bitkey hardware** | Its own seal/unseal (AES-GCM under a secure-element key) | Fingerprint | NFC | **Can't for us:** no third-party API (**unconfirmed**). It's the reference pattern ([firmware](https://github.com/proto-at-block/bitkey/blob/main/firmware/lib/wallet/src/wallet.c)). |

**Mechanism (c), a signature used as a key, carries risks that (a), (b) and (d) don't:**
- **It's built to be published.** A Bitcoin signed message is meant for proving ownership, so anyone who ever sees that one signature can open the backup.
  - Use a path that's used for nothing else.
  - Use an unmistakable message, e.g. "Satkeep phone key backup unlock v1, wallet ‹id›", and never sign it for any other reason.
- **Malware with the unlocked device can ask for it.** On-device confirmation is the only defence, and the message text has to make the request obvious.
- **Repeatability is today's firmware behaviour, not a promise.** A firmware update that randomises signatures would lock the backup for good. Mitigations:
  - At setup: sign twice and compare; verify the signature against the known public key and normalise it to low-S compact form before HKDF.
  - Stay on legacy ECDSA, not Taproot/BIP-340, which adds randomness.
  - At every check-in: unlock-test the backup (2.2).
- A signed message can't be turned into a transaction signature, because of the message prefix.

**What we do for devices that can't** (SATSCARD, Bitkey, and in practice TAPSIGNER if we judge it too weak):
- The device can still be a Savings key. It just can't lock the backup.
- At setup, the app says so and offers the options that can lock it: an old phone or tablet, or the Satkeep card.
- If the person has neither, the backup isn't made, as with no second key (R10).
- Section 19 has the copy for this case since v3.8.

### 3.3 The Satkeep card

Two parts: the card we'd design, and what a Satochip, the candidate for card version 1, can do.

#### The goal: a card built for it

The survey points to two good options:
- **FIDO CTAP2 `hmac-secret` (WebAuthn PRF).** The card keeps a per-credential secret and returns HMAC-SHA-256(secret, salt) only after user verification. It's repeatable, and it's a published standard with phone support ([Yubico on PRF](https://developers.yubico.com/WebAuthn/Concepts/PRF_Extension/); whether iOS exposes it for NFC keys is **unconfirmed**).
- **HPKE decapsulation** with a key that can't leave the card. This has one advantage: backing up needs only the card's public key, so it works without the card present.

Either way the card needs:
- attestation that the key lives on the card;
- a secure channel over NFC;
- limited fingerprint and PIN retries;
- no fingerprint enrolment without an existing fingerprint or PIN.

#### Card version 1, on a Satochip

Milestone 3, Part B, step 1. Nothing was sent to a card for this.

**Where it stands (Brent, 19 December 2026): option 1 goes to the outside reviewer, for the cards people can buy today.** No code until the reviewer has checked it. Until then option 6 stays in force: the card approves payments, and another second key locks the backup.

**How it was checked.** From the applet's source at two versions:
- **v0.12,** the version on the test card and on the shop cards sold today: [`CardEdge.java`](https://github.com/Toporin/SatochipApplet/blob/v0.12/src/org/satochip/applet/CardEdge.java).
- **v0.16-0.2,** a pre-release, with shop cards planned for early 2027: [`Satochip.java`](https://github.com/Toporin/SatochipApplet/blob/v0.16-0.2/src/main/java/org/satochip/applet/Satochip.java).

Claims about the applet name the instruction (`0x6D`) and the method in that file. They hold for both versions unless one is named. Satochip's own answers of 16 and 24 December 2026 are in [`crates/satkeep-satochip/README.md`](../crates/satkeep-satochip/README.md).

**The same whenever the card itself locks the backup** (options 1 to 5):
- **Cloud backup + stolen card, without the PIN: nothing.** Each command that could give the secret checks the PIN first, and five wrong PINs lock the card for good.
- **Cloud backup + stolen card + PIN: everything.** They open the backup, and the card signs as DEVICE, so that's 2 of the 3 Savings keys. Only option 6 changes that.
- **No screen.** The card can't show that it's being asked to open a backup. Any app that has the PIN can ask, as often as it likes, until the card is reset or taken away.
- **The wrong card can be told apart before the PIN** (R6). The card signs with its own identity key, the authentikey, when the secure channel opens (`0x81`, `InitiateSecureChannel`), so the backup's device id can come from that key.
- **A lost, locked or factory-reset card opens nothing.** The owner makes a new backup under a new second key (2.2).
- **iPhone:** Satochip publishes a [Swift SDK](https://github.com/Toporin/SatochipSwift) that talks to its cards over NFC, and it has `0x6D` (`cardBip32GetExtendedkey`). Satochip says it supports v0.12 cards, with `0x6D` up to ten steps. **Not tried yet** with our card and our app (Part C, step 4 tries it).
- **The seed is imported** (`0x6C`, `importBIP32Seed`), so whatever device made it knew it at that moment. That device could work out DEVICE's key, and every secret derived from the seed, then and later, with no card and no PIN. If it kept a copy, or the owner wrote the seed down, that copy is as good as the card for DEVICE's key. Whether it also opens the backup depends on the option: see "The seed, option by option".

**Option 1. A key derived at its own hardened path**

The phone asks for the key at a path used for nothing else, and the card returns a public key and a 32-byte **chain code** (`0x6D`, `getBIP32ExtendedKey`). The chain code is the secret.

- **Against 3.1: passes all three.**
  - *Only the card:* with every step of the path hardened, the chain code can't be worked out from any other public key, only from the seed.
  - *The same every time:* it's plain BIP32. The test card's `tpub` at `m/87'/1'/0'`, which includes a chain code, was identical on 16 and 19 December 2026. Satochip says it stays the same for the same seed and path in every version of the applet.
  - *After the PIN:* yes.
- **Works on today's cards:** yes, v0.12 and v0.16. No change to the applet.
- **Is it TAPSIGNER's method, rated weak in 3.2?** The same idea, with two of its three problems gone:

  | TAPSIGNER's problem | On a Satochip |
  | --- | --- |
  | It slows down after wrong guesses but never wipes | Gone: five tries, then locked for good |
  | `derive` moves the card's signing path | Gone: the path is sent with each request, and nothing has to be moved back |
  | The secret is only as private as an xpub | **Still there.** A chain code is treated as public: Satochip's Python client prints it on request, and logs xpubs when debug logging is on. Satochip says the same: software treats chain codes as public, so the path has to stay used for nothing else, with every step hardened |

- **Making the last one smaller:** put the wallet's random id into the path, as five hardened steps after a fixed start (seven steps; the card allows ten). Each wallet then has its own secret, at a path no ordinary wallet would ever read. It's close to what `hmac-secret` does with its salt: each hardened step is an HMAC-SHA512 over a private key that never leaves the card.
- **Another app with the PIN** could read the secret, if it knows the path. The wallet id is in the backup's plain header, so it needs the backup file too. With the file, the card and the PIN, it opens the backup.
- **Exit kit: works.** The command is open source, and Satochip's Python client ([pysatochip](https://github.com/Toporin/pysatochip), `satochip-bip32-get-extendedkey`) reads the chain code at any path. Our format spec would have to fix the path, and `satkeep-restore` would need card support.
- **The seed:** whoever has it can work out the secret for every backup this card ever locks.

**Option 2. A signature used as a key**

- **Against 3.1: fails, because it can't be relied on to repeat.**
  - *ECDSA* (`0x7A`, `SignTransactionHash`; on v0.12 also `0x6E`, `signMessage`): the applet calls the chip's own `ALG_ECDSA_SHA_256` and never chooses the nonce. Java Card's [API page](https://docs.oracle.com/en/java/javacard/3.1/jc_api_srvc/api_classic/javacard/security/Signature.html) doesn't say whether it's random or fixed. **Satochip's answer (24 December 2026):** the nonce comes from the chip and has to be treated as random. So no secret is ever derived from a signature.
  - *Schnorr* (`0x7B`, `SignSchnorrHash`; v0.16 only): **never repeats.** It mixes 32 fresh random bytes into every nonce.
- **Works on today's cards:** no. **This option is out.**
- **Another app with the PIN** could ask for the same signature. The card signs any 32-byte hash and can't show a message, so 3.2's main protection, an unmistakable message on the device, isn't there.
- **iPhone and exit kit:** possible in the same way as option 1, but only if the signature repeats.
- **The seed:** whoever has it could work out the signing key, but not signatures that use a random nonce.

**Option 3. ECDH, or encrypt and decrypt**

No command does ECDH or decryption for the host with a key that only the card knows. Everything the applet has:

| Command | What it does | Why it can't simply be used |
| --- | --- | --- |
| Secure channel, `0x81` (`InitiateSecureChannel`) | ECDH with a key made fresh each time | Changes every session, and the result only encrypts the channel |
| Import from a SeedKeeper, `0xAC` (`importEncryptedSecret`) | ECDH between the card's identity key and one trusted public key | Decrypts only a seed or a 2FA secret, into the card. Nothing is returned |
| 2FA messages, `0x76` (`CryptTransaction2FA`) | AES-128 encrypt and decrypt with the 2FA key | **The host already knows the key:** it sent it, in the clear inside the channel (`0x79`, `set2FAKey`). It works only while 2FA is on |
| MuSig2, `0x7E` and `0x7F` (v0.16) | Encrypts a nonce under a key made on the card | The card decrypts it only for its own use, and the nonce is random |

- **Against 3.1:** the 2FA key repeats and needs the PIN, but whatever set it knows it too. And while 2FA is on, the card won't sign without a code made from that same key. If the key is locked in the backup, the card can't approve a payment until the backup is open. That breaks the lost-phone route to Savings, the card with the helper. The crate refuses a card with 2FA on.
- **A roundabout way exists, on paper.** The phone encrypts a random 2FA secret to the card's identity key, forgets it, and keeps the encrypted copy in the backup. To unlock, the card imports it (`0xAC`), gives back a value made from it (`0x76`), and 2FA is switched off again (`0x78`). The identity key is made on the card, so this one wouldn't depend on the seed.
  - The public key it needs can be set only before the card has its seed (`0xAA`, `importTrustedPubkey`).
  - Stopping halfway, such as by lifting the card off the phone, leaves the card unable to sign until 2FA is switched off, with a code made from the same secret.
  - It's a use nobody designed the card for. Not recommended, and **unconfirmed** on a card.
- **Works on today's cards:** only the roundabout way, untested.
- **Another app with the PIN** could do the same steps, if it has the backup file.
- **iPhone:** several commands in one tap, where a broken tap does harm. **Unconfirmed.**
- **Exit kit:** pysatochip has these commands, but the steps are easy to get wrong.

**Option 4. A secret stored on the card**

*In the Satochip applet itself,* two places can hold a random secret. Both work on today's cards, and neither depends on the seed:
- **The card's label** (`0x3D`, `cardLabel`), up to 64 bytes. It's the card's name: wallet apps show it, and any app with the PIN can overwrite it, which would lose the backup. **No.**
- **One of the 16 imported-key slots** (`0x32`, `ImportKey`). The phone makes a random private key, imports it and forgets it. Its **public key** is then the secret, read back after the PIN (`0x35`, `getPublicKeyFromPrivate`). Like option 1, it relies on keeping something secret that's meant to be public. It's also weaker than option 1 in two ways: any app with the PIN can read it without the backup file, or erase it (`0x33`). Its one advantage is that a copy of the seed doesn't reveal it.

*[SeedKeeper](https://github.com/Toporin/Seedkeeper-Applet)* is Satochip's separate applet for storing secrets, read at v0.2-0.1 (`SeedKeeper.java`):
- It can make a random secret on the card (`0xA3`, `generateRandomSecret`) and return HMAC-SHA512 of it with a salt, after the PIN (`0xAF`, `deriveMasterPassword`). On the face of it, that's `hmac-secret`.
- **The catch:** it derives only from secrets marked as exportable. So any app with the PIN can also read the stored secret itself (`0xA2`, `exportSecret`), and from then on doesn't need the card.
- **Could one card carry both?** In principle. They're separate applets with separate ids and separate PINs, and a [community guide](https://gist.github.com/openoms/510b2876cab19e15c4190456ea8aad82) says they can share a card. **Today's shop cards can't:** they're locked, so nothing can be added. A custom Satkeep card could: Satochip says a second applet is possible if it's loaded before the card is locked. Whether both fit in the chip's memory is **unconfirmed**. Each applet keeps its own PIN, so the owner would have two, unless the app sets them to be the same.
- **iPhone:** the same SDK supports it. **Exit kit:** Satochip's own open-source apps and pysatochip can read it.
- **The seed:** a secret made by SeedKeeper doesn't depend on it.

**Option 5. A small addition to the applet, or a FIDO applet beside it**

- **What to ask Satochip for:** one new command, behind the PIN, that takes a 32-byte salt and returns an HMAC of it under a secret that:
  - the card makes itself, with its own random generator, separate from the seed;
  - no command ever exports;
  - is erased with the seed and by a factory reset.

  The answer is signed by the card's identity key, as `0x6D`'s is.
- **What it would take:** little code, since the applet already has HMAC-SHA512 (`HmacSha512.java`) and a random generator. It also needs tests, a new protocol version, support in Satochip's client libraries, a review, and cards that ship with it.
- **Against 3.1: passes all three,** and it's made for the job.
- **Works on today's cards:** no. Shop cards are locked, and v0.16 doesn't have it. Satochip would welcome the command (24 December 2026), but doesn't promise it for early 2027's cards. v0.16's new `0x30` (`getRandom`) only returns random bytes, different each time.
- **The other way: a standard FIDO2 applet beside Satochip** on a custom card. One open-source example, [FIDO2Applet](https://github.com/BryanJacobs/FIDO2Applet), lists `hmac-secret` as implemented, and lists as working the same chip that Satochip recommends for v0.16, and uses in its v0.12 shop cards (NXP J3R180). It's a published standard, so it's the best of all for the exit kit. We haven't reviewed it. Memory and a second PIN are open, as for SeedKeeper.
- **Another app with the PIN** could ask for the secret for a salt it knows, so it needs the backup file. It can never take the card's own secret away. With no screen, the card can't refuse.
- **iPhone:** for our own command, as option 1. For FIDO, Yubico's [iOS SDK](https://github.com/Yubico/yubikit-swift) has `hmac-secret` in its code; using it over NFC with a card like this is **unconfirmed**.
- **Exit kit:** our own command works with open tools only once someone writes one. FIDO works with existing tools.
- **The seed:** doesn't reveal the secret.

**Option 6. Don't lock the backup with the card**

The card approves payments, and another second key locks the backup: an old phone or tablet, or a Trezor. This is brief 3.34's rule for the Ledger, and **it's how things stand today.**

- **Works on today's cards:** yes. There's nothing to build.
- **Cloud backup + stolen card, even with its PIN:** the backup stays shut. The thief has DEVICE, one key of three. Of all the options, only this one gives that.
- **Another app with the PIN:** nothing about the backup. It can still get signatures.
- **iPhone and exit kit:** whatever the other key gives (3.2, and [`restore-tool.md`](restore-tool.md), section 5).
- **The seed:** a copy of it gives DEVICE, but doesn't open the backup.
- **Its weakness is the owner's side.** Someone who has only the card has no backup. Unless they wrote down the phone key's words (R12), a lost phone means moving Savings with the card and the helper, and losing the everyday pocket. If Satkeep is gone too, the card is one key of three, and Savings waits for the heir path, if there is one.

**The seed, option by option**

| Option | What a copy of the seed gives, with the cloud backup |
| --- | --- |
| 1 | DEVICE and the backup's secret: **2 of 3, with no card and no PIN.** Changing the phone key doesn't help while the card keeps that seed |
| 2 | DEVICE, and the secret too if signatures are deterministic |
| 3, 4, 5 | DEVICE only: one of three. But in option 3, and in option 4's label and key slot, the phone made that secret too, so a phone that was already taken over at setup knew it. In option 5, and in SeedKeeper when it makes its own, no phone ever does |
| 6 | DEVICE only |

For option 1, the phone that makes the seed already holds the phone key, which is all the backup protects. So at that moment the lock gives it nothing new. The risk is later: **if that phone turns out to have been taken over, the owner must replace the card or reset it with a new seed, not only change the phone key.** How a real card's seed gets made is already an open decision in the crate's README, and option 1 makes it matter more.

**One check that every option needs.** When the backup is made, the phone must know that the secret came from the real card. A fake card can't make DEVICE's signatures, but it could hand over a secret that its maker knows. So the answer must be signed by the same identity key as DEVICE's, and that key checked against Satochip's certificate. The certificate check is still pending on the test card.

**Comparison**

| Option | Meets 3.1? | Today's shop cards (v0.12) | Cloud + stolen card, no PIN | Another app that has the PIN | iPhone over NFC | Exit kit without Satkeep | Safe if the seed is copied? |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **1. Own hardened path** | Yes | **Yes** | Nothing | The secret, if it also has the backup file | Should work; unconfirmed | Yes | **No** |
| **2. Signature as a key** (out) | No: has to be treated as random (ECDSA), never repeats (Schnorr) | No | Nothing | The same signature, if it repeats | Only if it repeats | Only if it repeats | Not if it repeats |
| **3. ECDH, 2FA** | Not as designed; a roundabout way on paper | Untested | Nothing | The secret, if it also has the backup file | Risky: a broken tap can stop the card signing | Hard | Yes |
| **4a. Label or key slot** | Yes, weakly | Yes | Nothing | **The secret, or it can erase it** | Should work; unconfirmed | Yes | Yes |
| **4b. SeedKeeper on the same card** | Yes, but the secret can be exported | No: a custom card | Nothing | **The stored secret itself** | Should work; unconfirmed | Yes | Yes |
| **5. New command, or FIDO** | **Yes** | No: new cards | Nothing | An answer, if it also has the backup file. Never the card's secret | Should work; unconfirmed | FIDO: yes. Our own: needs a tool | **Yes** |
| **6. Another key locks it** | Not asked of the card | **Yes** | Nothing, **even with the PIN** | Nothing | Depends on the other key | Depends on the other key | **Yes** |

**Recommendation**

1. **Now: option 6.** It's true today, it needs no code, and it's the safest if the card and its PIN are stolen together. The app would offer the card only alongside a key that can lock the backup.
2. **For the cards people can buy today: option 1, with the wallet id in the path, as the one to put to the outside reviewer.** It's the stronger of the two that pass 3.1 on a locked shop card. The other, a key slot, can be read without the backup file, and can be erased. It should go ahead only if:
   - the reviewer accepts a chain code as the secret;
   - it's decided how a real card's seed is made;
   - the card's identity is checked when the backup is made;
   - tests B and C pass.
3. **For Satkeep's own card: option 5,** on v0.16 or later. Satochip welcomes the command but doesn't promise it for the cards planned for early 2027, and a locked card can't be changed later. A custom card with a second applet is the other way. The backup format gives each lock its own method, so a later card can use the better lock without changing the first one.

**Why not stay on option 6 for good?** Many people will buy the card because they have no old phone. Asking them for a third device means some will have no backup at all, and that's a likelier loss than the ones option 1 leaves open. **Why isn't option 1 simply "weak", like TAPSIGNER?** Because five wrong PINs lock the card, and because the app best placed to misuse the lock is on the phone that already holds the phone key. What's left is a copied seed, or other software that has the card, the PIN and the backup file.

**Questions for the outside reviewer, on option 1**

1. **The secret.** Is a BIP32 chain code good enough as the secret that locks the backup, when wallet software treats chain codes as public? Every step of its path is hardened, the path is used for nothing else, and the result goes through HKDF (2.1).
2. **The path.** Is it right to put the wallet id in the path, so that each wallet has its own secret? The id isn't secret: it's in the backup's plain header. Every backup of one wallet, locked by the same card, then shares that secret.
3. **The seed.** The backup's secret and DEVICE's key come from the same imported seed, so a copy of the seed plus the cloud backup is 2 of 3. Is that acceptable, and under what rules for making the seed? If the phone makes it, is wiping it straight afterwards enough?
4. **A fake card.** When the backup is made, is it enough to check that the answer is signed by the same identity key as DEVICE's, and that key against Satochip's certificate?
5. **A stolen card in a lab.** Five wrong PINs lock the card. But Satochip knows of no independent lab test of getting keys out of the chip (J3R180). v0.12 also keeps derived keys in its lasting memory, under an AES key that's on the card too; v0.16 doesn't. In both, HMAC-SHA512 runs in software, a possible side channel for someone holding the card. Does using the card to lock the backup make that worse than it already is for signing?
6. **The trade.** Is a backup locked this way better for someone who has only the card than no backup at all?

**Questions for Satochip, answered on 24 December 2026**

These are Satochip's statements, in our words. None has been checked on a card.

| We asked | Satochip's answer |
| --- | --- |
| 1. Does the chip's ECDSA use a random nonce, or can the same hash give the same signature twice? | The nonce comes from the chip. Treat it as random |
| 2. Will `0x6D` keep returning the same chain code for the same seed and path in every future version? | Yes, it's standard BIP32. Software treats chain codes as public, so the path stays used for nothing else, with every step hardened |
| 3. Would you add a command like option 5's? Could it be in the cards planned for early 2027? | Welcome, but not promised for those cards. The same goes for a seed made on the card |
| 4. Could you make a custom card with a second applet (SeedKeeper or FIDO2) loaded before it's locked? Do both fit? | Possible, if it's loaded before the card is locked. Each applet keeps its own PIN. Whether both fit is still open |
| 5. Which chip is in the v0.12 shop cards? Has anyone tested whether a stolen card's keys can be read out in a lab? | NXP's J3R180. They know of no independent lab test. v0.12 keeps derived keys in lasting memory, under an AES key on the card; v0.16 doesn't. HMAC-SHA512 is in software, a possible side channel for someone holding the card |
| 6. Does v0.12 work over NFC with an iPhone, and how long does a seven-step path take? | Their Swift SDK supports it, with `0x6D` up to ten steps. No timing: measure a path the card has never been asked for (tests B and C) |

**Tests for later, on the test card `2f2817b2` only**

Nothing here was run on a card. Test A's commands were tried on regtest with a test key file in place of the card. The PIN is typed only at `satkeep`'s prompt. **Never type a wrong one on purpose:** five in a row lock the card for good.

**Test A: do ECDSA signatures repeat? No longer needed.** Satochip says to treat them as random, so option 2 is out whatever this card does. The steps stay as a record. It works with today's `satkeep`, on regtest. It signs one payment twice and compares.

1. Do steps 0 to 3 of "On the test card" in [`crates/satkeep-satochip/README.md`](../crates/satkeep-satochip/README.md), with one change in step 0, so this has its own folder:

   ```powershell
   $env:SATKEEP_HOME = "$env:USERPROFILE\.satkeep-card-repeat"
   ```

2. Prepare one payment, and copy it:

   ```powershell
   & $tf send --to $burn --amount 1 --out repeat-a.psbt
   Copy-Item repeat-a.psbt repeat-b.psbt
   ```

3. Sign each copy with the card. Answer `y`, then type the PIN. Take the card off the reader and put it back in between.

   ```powershell
   & $tf sign --psbt repeat-a.psbt --card
   ```

   ```powershell
   & $tf sign --psbt repeat-b.psbt --card
   ```

4. Compare the two signatures:

   ```powershell
   $sigs = foreach ($f in "repeat-a.psbt", "repeat-b.psbt") { (& $bcli -regtest decodepsbt (Get-Content $f -Raw).Trim() | ConvertFrom-Json).inputs[0].partial_signatures.PSObject.Properties.Value }
   $sigs
   $sigs[0] -eq $sigs[1]
   ```

   **`False`** settles it: the card's signatures are random, and option 2 is out. **`True`** means only that this card repeated once. Don't broadcast either copy. Send back what it prints; nothing in it is secret.

**Test B: the option 1 path.** It needs a small read-only command first, in its own PR, if option 1 is chosen. Then:

1. Put the card on the reader and run the command. It reads a made-up seven-step path that this card has never been asked for, and never one that locks a real backup.
2. Take the card off, put it back, and run it again.
3. Send back both results: whether the secret was the same (as a yes or no, not the secret), and how long each read took. v0.12 remembers derived keys, so the first read is the one that counts.

**Test C: the same over NFC, on your iPhone.** Part of Part C, step 4, in the TestFlight build: the same path, the same answer as test B on the reader, and whether it finishes in one tap. For the timing, it needs another path that the card has never been asked for: it would remember test B's.

**Test D: the certificate check.** Still pending from Part A, step 1. Every option that uses the card needs it.

## 4. Encryption library

**Recommendation:** RustCrypto [`chacha20poly1305`](https://docs.rs/chacha20poly1305), using `XChaCha20Poly1305`, with [`hkdf`](https://docs.rs/hkdf) and [`sha2`](https://docs.rs/sha2) for key derivation. No hand-rolled crypto: the only construction of our own is "derive a key with HKDF, encrypt with an AEAD", with every input labelled.

| Option | Audit | Fit |
| --- | --- | --- |
| **`chacha20poly1305` (XChaCha20-Poly1305)** | [NCC Group, 2020](https://www.nccgroup.com/research/public-report-rustcrypto-aesgcm-and-chacha20pluspoly1305-implementation-review/): no significant findings. Short (5 days) and on older versions, so treat it as thin. | Random 24-byte nonces remove the risk of reusing a nonce. Bitkey uses the same primitive in production ([`ssb.rs`](https://raw.githubusercontent.com/proto-at-block/bitkey/main/core/crypto/src/ssb.rs)). |
| `age` / rage | No audit found ([spec](https://github.com/C2SP/C2SP/blob/main/age.md)) | Built around X25519 and password recipients, which our hardware unlocks don't fit. In a multi-recipient file, any recipient can forge the contents for the others ([Filippo Valsorda](https://words.filippo.io/age-authentication/)). |
| `hpke` | "Nobody has performed a paid audit" ([docs](https://docs.rs/crate/hpke/latest)) | Only needed for an HPKE card; revisit then. |

All three are new dependencies, approved for the prototype.

**Which versions, and why.** The prototype now uses RustCrypto's current generation, all one line: `chacha20poly1305` 0.11.0, `hkdf` 0.13.0 and `sha2` 0.11.1, with `aead` 0.6, `hmac` 0.13, `digest` 0.11 and `ctutils` 0.4.5. The cipher's, `hmac`'s and `sha2`'s optional `zeroize` features are on, so the cipher's key and HKDF's HMAC state are wiped on drop (`hkdf` has no such feature; what's left unwiped is in `satkeep-backup`'s README).
- **At first it used the mature line** (0.10.1 / 0.12.4 / 0.10.9). Back then the newest line pulled in `ctutils` 0.4.2, which has an advisory ([RUSTSEC-2026-0385](https://rustsec.org/advisories/RUSTSEC-2026-0385), non-constant-time comparisons), and the fixed `ctutils` needed Rust 1.87, above our 1.85 floor.
- **Why it moved:** the second phone (decision D4 in `restore-tool.md`) needs `p256`, and only `p256` 0.14 is free of advisories: 0.13 pulls in `crypto-bigint` 0.5, which has a timing advisory of its own ([RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387)). `p256` 0.14 belongs to the current generation, and keeping one generation means one set of constant-time helpers, with no old line kept alive.
- **The minimum Rust version** rose from 1.85 to 1.87 for the fixed `ctutils`.
- **The format didn't change:** the spec's test vectors still come out byte for byte. NCC's 2020 audit covered an older `chacha20poly1305`; the vectors show this one makes the same bytes.
- **`subtle` and `generic-array` are gone.** `ctutils`, `cmov` and `hybrid-array` take their place, all MIT or Apache-2.0, so `deny.toml` no longer needs a licence exception for `subtle`.

## 5. The recovery contact: helping unlock without reading

**What v3.8 decided.** If the phone and the second key are both lost:
- The recovery contact helps unlock the backup on the new phone **right away**. They can't read it on their own: they never get the backup file.
- **Once a new phone has restored, big Savings payments from it wait a few days in a helper hold, with alerts to all the owner's devices and contacts.** The hold length is pending review.
- The helper holds **no part** of any unlock key (R3).

This is Bitkey's model ([recovery design](https://bitkey.world/blog/sharing-our-recovery-design); [`RelationshipsCrypto.kt`](https://raw.githubusercontent.com/proto-at-block/bitkey/main/app/domain/relationships/public/src/commonMain/kotlin/build/wallet/relationships/RelationshipsCrypto.kt)):
- The contact's own app makes a keypair.
- The owner's app wraps the backup's data key to the contact's public key, and stores that wrap **in the owner's backup file**, as one more lock entry.
- To recover, the owner and the contact run a short-code exchange (Bitkey uses SPAKE2). The contact's app unwraps the data key and passes it to the new phone over that channel.

**What changed from the first version.** This document first recommended an Apple-style split, with the helper releasing its half after a wait (option A). v3.8 chose the immediate model instead. That means:
- **Spending is exposed at once** if the contact is fooled or pressured and someone has the owner's cloud account. Bitkey can afford immediate unlocking because its app key alone can't spend; our phone key alone is the Spending wallet. The brief accepts this, and says Spending should hold everyday amounts only. See section 7.5.
- **Savings is protected by the hold**, not by the unlock. The helper can do that without any key material: it already co-signs Savings, and it sees a new phone register.

**For when the contact path is built** (not in this prototype, which keeps the `contact` lock entry reserved):
- **The short code must be single-use and come from a secure random source.** Bitkey's [August 2026 enrolment bug](https://bitkey.world/blog/relationship-enrollment-bug-in-bitkey) used a non-cryptographic random generator, which let the relaying server predict the code and swap in its own key.
- **Bind the contact's key at enrolment** to the owner's keys (Bitkey uses a key certificate), so our relay can't substitute its own.
- **The contact's app sends its own alerts** (to the owner's devices and other contacts) when it's used to unlock, so a compromised helper can't hide a restore by staying quiet.
- **Replacing the contact** means writing a new backup under a new data key without the old contact's wrap. Old cloud copies still hold the old wrap, so the old contact plus an old copy still opens it, the same limit as section 7.3.
- **The contact isn't in the Savings policy.** Here the contact helps unlock the *backup*; they don't sign anything. The brief's role table also lists the contact as approving recovery in the policy; that's separate policy work for the inheritance design.

## 6. Where the backup lives

The backup is kept in **two places**, holding the same locked bytes:
- **the app's own copy**, which the app reads for everyday restores;
- **an exit kit**, a normal file in the owner's visible cloud drive, which works even if Satkeep is gone.

### 6.1 The app's own copy

| | iPhone | Android |
| --- | --- | --- |
| **Proposed** | CloudKit private database, the backup in an `encryptedValues` field ([Apple](https://developer.apple.com/documentation/cloudkit/ckrecord/encryptedvalues)). It survives deleting the app, and isn't a visible file. | Google Drive's [`appDataFolder`](https://developers.google.com/workspace/drive/api/guides/appdata): hidden, can't be trashed or shared, and needs only the `drive.appdata` permission. |
| **What others do** | Bitkey: the iCloud key-value store, moving to CloudKit ([Bitkey README](https://raw.githubusercontent.com/proto-at-block/bitkey/main/app/domain/cloud-backup/README.md)) | Bitkey: app-specific Drive storage (from the search snippet of [Bitkey's recovery paper](https://bitkey.build/content/files/2025/06/Bitkey-Recovery-Features.pdf), **unconfirmed**) |
| **Encryption by the provider** | End-to-end only with Advanced Data Protection on ([Apple](https://support.apple.com/en-us/102651)). We don't rely on it: our own encryption is the barrier. | Drive files aren't end-to-end encrypted. Same: we don't rely on it. |
| **Not used** | The iCloud key-value store ("don't store … sensitive information", [Apple](https://developer.apple.com/documentation/foundation/nsubiquitouskeyvaluestore)). iCloud Keychain sync: end-to-end, but it ties the backup to the device's own sync, with no published size limit (**unconfirmed**). | Block Store: 4 KB per entry ([Android](https://developer.android.com/identity/block-store)), which is enough for a wrapped key but not a clean fit. Auto Backup: device-wide, and keeps only the latest copy ([Android](https://developer.android.com/identity/data/autobackup)). |

### 6.2 The exit kit: a copy any tool can reach

**Why the app's copy isn't enough.**
- **iPhone:** a CloudKit private database is read through the app's own CloudKit container, so only apps with that container's entitlement can read it ([Apple](https://developer.apple.com/documentation/cloudkit/ckcontainer)).
- **Android:** Drive's `appDataFolder` is readable only by the app that created it ([Google](https://developers.google.com/workspace/drive/api/guides/appdata)).
- **So if Satkeep disappeared** (the app pulled from the stores, our developer accounts closed), no outside tool could fetch that copy, and the owner couldn't recover Spending. They'd also lose PHONE, one of their three Savings keys.

**The exit kit**, following Bitkey's Emergency Exit Kit (a PDF saved to the person's personal iCloud or Google Drive, holding the app key encrypted by the hardware, plus a standalone way to use it; [Bitkey](https://support.bitkey.world/hc/en-us/articles/24395170222868)):
- **A normal file in the owner's visible cloud drive.** On iPhone, iCloud Drive's Satkeep folder, shown in the Files app (the app's iCloud container with its Documents folder made public, `NSUbiquitousContainerIsDocumentScopePublic`; [Apple](https://developer.apple.com/documentation/bundleresources/information-property-list/nsubiquitouscontainers)). On Android, a regular file in Google Drive, made through the `drive.file` permission, so the app can still update it. The owner can open, download or copy it with any device or browser.
- **It holds a copy of the locked backup itself**: the exact bytes of section 2.1, the same lock entries, the same encryption. It also has plain instructions, and the public wallet setup the restore tool needs to rebuild the wallets.
- **The restore tool needs only this file and the second key.** No Satkeep app, account, server or helper, and no access to the app's private storage. That tool is the next research item, `research/restore-tool`.

**What that means for security and upkeep:**

| Topic | What it means |
| --- | --- |
| **Security** | No weaker than the app's copy: it's the same ciphertext under the same locks. It's easier to find, though: anyone who takes over the cloud account sees it at once. That changes nothing in section 7.1, where the threat is the account plus the second key. |
| **Keeping it current** | Every backup write updates both copies: a new backup, a new second key, a new phone key. When the second key is replaced, the old kit is also overwritten, and its earlier versions are subject to the same limit as section 7.3. |
| **The owner can delete or move it** | It's a visible file. The app checks it's still there (at the check-in and on opening Protection), rewrites it if it's missing, and says so. |
| **Wording** | The kit's file name, its instructions and anything the app says about it are product copy, so they belong in the brief's Section 19. Nothing here proposes that wording. |
| **Old copies** | The kit has the same revision and trash history as any Drive or iCloud Drive file (section 7.3). Replacing the phone key after a lost or stolen device (D3) is what makes old kits worthless. |

**For the prototype:** the format already fits. The kit carries the same bytes `make_backup` produces, and `restore` opens them. Writing the visible file, and the tool that reads it, come with the real cloud code and the restore tool.

### 6.3 The phone's own storage

- **The phrase stays out of device backups.** On Android, exclude it with `dataExtractionRules` ([Android](https://developer.android.com/identity/data/autobackup)). On iOS, keep it in the keychain with a "this device only" setting.
- **Only the locked backup leaves the phone**, in its two copies: the app's own and the exit kit.

## 7. Threats

### 7.1 Cloud account takeover

**How it happens:** SIM swaps and phishing take over cloud accounts ([FBI](https://www.ic3.gov/PSA/2022/PSA220208)). In the [Retool breach](https://www.bleepingcomputer.com/news/security/retool-blames-breach-on-google-authenticator-mfa-cloud-sync-feature/), secrets synced to a cloud account turned a phishing text into a theft.

**Takeover alone:**
- The attacker gets only ciphertext (R2).
- Our encryption is the only barrier, so the data key and every KEK are full-strength random or device-derived secrets. Nothing is derived from a guessable password.

**Takeover + stolen second key:** this is the brief's named threat. Together they open the backup: the phone key plus the device makes 2 of 3 in Savings, and Spending in full.

| Defence | What it does |
| --- | --- |
| **The device's own PIN or fingerprint (R13)** | **Required.** Section 3 marks devices without one as "can't" (SATSCARD). TAPSIGNER's code is typed on the phone and never wipes, which is why it's marked weak. |
| **An alert to the old phone (R7)** | Only fires if the attacker uses our app. A thief who reads the cloud file with their own code and unlocks the device directly sends no alert. Making it unskippable would need a helper step inside the unlock, which R3 rules out. |
| **Savings is still protected by the helper** | After the attacker has 2 of 3, the helper co-signs according to its limits and holds. But phone + device don't need the helper at all. |

**Conclusion:** for this threat, the device PIN is the real defence, and the alert is best-effort. I recommend we say so plainly in the threat model rather than claim more.

### 7.2 Stolen security device

- **The device alone:** it can't open anything without the cloud file. It can't sign or unlock without its own PIN or fingerprint (R13).
- **Duress:** a Coldcard's duress PIN gives invalid signatures, so a forced unlock fails (3.2).
- **What we require:** for message-signing devices, HSM or auto-approve modes must be off.

### 7.3 Stale backup after device replacement (R8)

**The problem.** Replacing the second key writes a new file under a new data key. But the old device still opens **any old copy of the old file**, and old copies survive:
- **Google Drive** keeps old revisions of binary files for about 30 days ([Drive](https://developers.google.com/workspace/drive/api/guides/manage-revisions)). An app can delete some of them through the API ([revisions.delete](https://developers.google.com/workspace/drive/api/reference/rest/v3/revisions/delete)); whether `appDataFolder` files keep revisions at all is **unconfirmed**.
- **Google** keeps deleted data in its backups for up to about 6 months ([Google](https://policies.google.com/technologies/retention)).
- **iCloud Drive** has a 30-day Recently Deleted and data recovery ([Apple](https://support.apple.com/guide/icloud/recover-files-mmae56ea1ca5/icloud)). Retention for CloudKit records is **unconfirmed**.
- **Anyone who copied the file before** keeps their copy.

**What we can do:**
- Always write a new file, then delete the old one.
- Delete revisions where the API allows, then list what's left and check.
- Still, the promise that the old key stops working only holds for files we control.

**When that matters:**

| Why the device is replaced | Risk | Proposed handling |
| --- | --- | --- |
| Upgrade, old device in hand | Low: the old device is reset | Re-encrypt and delete, as above |
| **Lost or stolen device** | Old device + any old file copy = the phone key | **Re-encrypt and also rotate the phone key** (see below) |

**How the rotation works:**
- *Recover my account* already moves Savings to a new wallet when the card is lost, with one network fee.
- Rotating the phone key means a new Spending wallet and a new PHONE key in that new Savings wallet.
- Both sweeps can go in **the same transaction**: Spending's coins (phone key) and Savings' coins (phone + helper) as inputs, the new wallets as outputs. So it's still one network fee.

This is decision D3, and v3.8 adopts it. A helper-held revocable share would have been the alternative, but R3 rules it out.

### 7.4 Malware on the phone during restore

**What can't be avoided:**
- The phone's hardware key stores can't hold the bitcoin key itself. The Secure Enclave works only with P-256 ([Apple](https://developer.apple.com/documentation/security/protecting-keys-with-the-secure-enclave)), and StrongBox lists no secp256k1 ([Android](https://developer.android.com/privacy-and-security/keystore)).
- So the phrase is in the app's memory when it signs, and malware with that level of control on the new phone gets the key.
- Android banking trojans already read recovery phrases off the screen through accessibility services ([SC Media](https://www.scworld.com/news/android-trojan-crocodilus-hijacks-accessibility-settings-for-control)).

**What we do:**
- Restore happens entirely inside the app, decrypting straight into protected storage. The phrase is never shown in the main flow and never goes on the clipboard.
- **Android:**
  - `FLAG_SECURE` and `HIDE_OVERLAY_WINDOWS` on these screens ([Android](https://developer.android.com/security/fraud-prevention/activities)).
  - Marking views as sensitive to accessibility (API 34).
  - Play Integrity's app-access risk verdict, to warn when apps that capture the screen or misuse accessibility are running ([Android](https://developer.android.com/google/play/integrity/overview)).
- **iOS:** App Attest, so the helper knows it's talking to a real copy of the app. Its keys don't survive reinstall or restore, which also signals a new install for the alert ([Apple](https://developer.apple.com/documentation/devicecheck/establishing-your-app-s-integrity)).
- **Any device that shows its request on its own screen** (Trezor, Jade, Coldcard, BitBox02, Ledger) stops malware from quietly using it for something else. The message must say plainly that it's a Satkeep backup unlock.

**What this can't do:** none of it stops malware that already controls the new phone. The written backup in Settings is the same risk: the copy already warns against typing or photographing the words.

### 7.5 Collusion and coercion around the recovery contact

**A fooled or pressured contact + a cloud account takeover.** Together they open the backup straight away (v3.8 accepts this, section 5):
- **Spending:** exposed in full. The phone key alone spends it, and there's no wait. The brief's answer is that Spending holds everyday amounts only.
- **Savings:** the attacker has the phone key, but the second key is still with the owner (or lost). Big payments from the new phone need the helper, which makes them wait a few days and alerts all the owner's devices and contacts. In that time the owner can use the second key and the helper to move Savings to safety.

**A compromised helper + the contact.** They still need the owner's cloud backup file: the contact's wrap is stored only in that file, and the helper never has it. So it takes all three: the cloud account, the contact and the helper. A compromised helper on its own:
- can't unlock anything (it holds no part of any key, R3);
- can skip the Savings hold, which is its job, and so lose that protection;
- can't hide the restore, because the contact's app sends its own alerts.

**What this asks of the contact path when it's built:** the contact's app shows who is asking and why, alerts the owner's other devices and contacts itself, and never unwraps without the owner's short code (section 5).

## 8. Decisions

All seven were approved as recommended, except **D2, which brief v3.8 superseded** (section 5). D4 and D5 are copy changes, made in the brief's Section 19 (v3.7–3.8).

| # | Decision | Options | Recommendation (approved unless noted) |
| --- | --- | --- | --- |
| **D1** | Which devices to support at launch for locking the backup | Old phone/tablet and the Satkeep card (works); Trezor and Ledger (works with caveats); Coldcard, Jade, BitBox02 (works with caveats, mechanism (c)); TAPSIGNER (weak) | Start with **old phone/tablet** and **Trezor (CipherKeyValue)**, the cleanest mechanisms. Then add message-signing devices with the setup and check-in tests in 3.2. Leave TAPSIGNER out of backup locking, and let the card be designed for it. |
| **D2** | The rule that our servers hold neither the backup nor its unlock key (R3): may the helper hold **half** of a key, alone useless, for the lost-both path? | Yes, option A / no, option B or C | **Superseded by v3.8:** the contact unlocks right away, the helper holds no key part, and large Savings payments wait after a restore. *(Originally recommended: yes, option A.)* It's the only enforced wait. The helper still never holds the backup or anything that unlocks it alone. |
| **D3** | What replacing a lost or stolen second key does | Re-encrypt only / re-encrypt + rotate the phone key in the same Savings move / helper-held revocable share | **Re-encrypt + rotate**, one transaction, one fee. Re-encrypt only for an upgrade with the old device in hand. |
| **D4** | Copy: the backup onboarding screen says only the second key unlocks the cloud copy | Keep R9 (contact-assisted unlock) and adjust the copy / keep the copy and drop R9 for the backup (option C) | Keep R9 and adjust the copy. That's your edit in Section 19; I won't change product wording. |
| **D5** | Copy for a second key that can't lock a backup (3.2) | New line in Section 19 | Needed before the app ships that case |
| **D6** | Section 13's open decision on Spending-only users | Second key first (current copy) / password-locked (weaker) / recovery contact | **Keep "second key first."** An old phone counts as a second key, so nobody has to buy anything. |
| **D7** | The written backup's restore path | Settings only, as the copy says | Agree; nothing to change |

## 9. Prototype

Built as planned, as the `backup` module in [`satkeep-savings`](../crates/satkeep-savings/README.md#phone-key-backup-prototype), on test networks only. One addition: a fuzz target (`backup_file`), because the backup file is outside input once it comes back from the cloud.

The plan, as approved:

**Simulated device:**
- It holds a random secret, generated in each test.
- It answers only after a simulated PIN, and refuses after too many wrong tries.
- It implements the **(a) device-side encrypt/decrypt** method, the cleanest one.
- A second method can be added later behind the same trait.

**Contents:**
- The file format in 2.1 (header with associated data, data key, per-device lock entry). The contact-split entry is reserved but not implemented.
- Backup, restore and replace-device functions, with a fake "cloud" folder that keeps old versions, like the real ones do.

**Tests, each with the working case and the forbidden one:**

| Case | Works | Forbidden version fails |
| --- | --- | --- |
| The backup alone reveals nothing | The file decrypts with the device | Without the device: no plaintext, and no phrase words anywhere in the file |
| Restore needs backup + device | Right device + PIN → the same phone key | Wrong device → "wrong key"; no device → refused; wrong PIN → refused, then locked |
| Replacing the device re-encrypts | The new device opens the new file | The old device can't open the new file. The test also shows the old device **still opens an old copy**, as an explicit test of the limit in 7.3, so the limit is pinned rather than hidden. |
| Tampering | Unchanged file opens | Any change to the header (date, device id) or body → refused |
| The restored key signs | The restored phone key co-signs a regtest 2-of-3 Savings spend with the helper's key | A key from a different backup can't |
| The backup holds the BIP39 phrase | The restored phrase is the same 12 words as `HolderKey` | n/a |
| No key material in logs, errors or test output | n/a | Errors never repeat input, and tests check output for phrase words, as the CLI tests do |

**New dependencies, to approve then:** `chacha20poly1305`, `hkdf`, `sha2`. Each will have its reason and a `cargo deny` pass in the PR.
