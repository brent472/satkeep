# satkeep-satochip

A Satochip card as DEVICE, the second key of a Satkeep Savings wallet. **Milestone 3, Part A, step 1: findings only.** There's no crate code yet, and this folder isn't in the Cargo workspace. Test cards and test networks only.

This step answers four questions before any signing code depends on the card:

1. Which applet version is on each card?
2. Does the authenticity check pass, using Satochip's certificate?
3. Can the card sign what Savings needs?
   - ECDSA, for plain Savings (`wsh(sortedmulti(2,…))`).
   - Schnorr with an untweaked key, for a Taproot script-path spend (Savings with a beneficiary, the `multi_a` leaf).
4. What are the PIN rules?

Each answer has two parts:
- **From the source:** what Satochip's open-source applet and client say.
- **On the card:** what Brent's test card actually did, from the probe in `probe/`, run on 13 December 2026. That's card `2f2817b2`, the first 8 characters of its serial's SHA-1.

## Conclusion (13 December 2026)

**Brent's cards ship with applet v0.12-0.5.**
- That's before Satochip added Schnorr signing (v0.14). On the test card, both Schnorr commands were refused as unknown instructions (`0x6D00`).
- **These cards can sign plain Savings,** SegWit `wsh(sortedmulti(2,…))` with ECDSA. The test card made a valid ECDSA signature with DEVICE's key at `m/87'/1'/0'`.
- **They can't sign Savings with a beneficiary,** the Taproot shape. Following `docs/milestone-3.md` ("If it can't, stop and report"), **the Taproot shape stops here for these cards.**
- Plain Savings with this card can go on to Part A, step 2.
- **Upgrading the test card's applet** to v0.16 was planned (`applet-upgrade-plan.md`), and **stopped at gate 0 on 16 December 2026:** Satochip says its production cards are locked. Nothing was run on any card.
- **Brief 3.43 (16 December 2026)** moved Savings with a beneficiary from Taproot to P2WSH, which these cards can sign with ECDSA (`docs/milestone-3.md`, Part A, step 3).

## Satochip's answers (16 December 2026)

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

## Findings

### 1. Applet version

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

### 2. Authenticity

**From the source** (pysatochip `card_verify_authenticity`):
- It needs no PIN.
- It reads the card's device certificate (`INS 0x93`) and checks three things:
  1. the certificate's subject is the SHA-1 of the card's serial number (its GlobalPlatform CPLC);
  2. the certificate chains to Satochip's root CA through Satochip's sub-CA, both bundled in pysatochip (`pysatochip/cert/`);
  3. the card proves it holds the certified key, by a challenge-response on 32 random bytes.
- A chain that validates only against pysatochip's test CA is reported as a failure.
- It's available from applet v0.12. The certificate survives a factory reset.

**On the card** (`2f2817b2`): **not checked yet.**
- **Fresh:** the check failed with `0x9C04`, "setup not done". On v0.12, a card that isn't set up doesn't export its certificate.
- **After setup:** `status` crashed with `PinRequiredError` in `card_verify_authenticity`, at the certificate export. On v0.12, a set-up card wants the PIN before it exports its certificate.
- **The fix:** `status` now asks for the PIN first, on a set-up card. The PIN isn't shown, and pressing Enter skips the check, since a wrong PIN uses a try. It reports any error instead of crashing.
- **Pending:** Brent's rerun of `status` on the set-up test card.

#### Common to both

**From the source** (applet `Satochip.java` / `CardEdge.java`, pysatochip `CardConnector.py`):
- **BIP32 derivation:** `INS 0x6D` derives a key at a path of up to 10 levels. Hardened levels are allowed, so `m/87'/1'/0'` works.
- **Only public keys leave the card.** It returns the x-coordinate and a signature, and the full public key is recovered from them. Private keys never leave the card.
- **Key `0xFF`** means "the key just derived". Every signing command can use it, not only the 16 imported key slots.
- **The card signs a 32-byte hash it's given.**
  - It never sees or parses a transaction. Satkeep computes the sighash.
  - It has no screen. Part A, step 5 writes this down for the outside review.

#### ECDSA, for plain Savings

**From the source:**
- `INS 0x7A` (`card_sign_transaction_hash`) signs with key `0xFF` and returns a DER signature.
- The applet's own comment says the signature is **not normalised to low-S**. Satkeep must replace `s` with `n − s` when `s > n/2`, or nodes won't relay the transaction.

**On the card** (`2f2817b2`):
- **DEVICE's key at `m/87'/1'/0'`:** `02fafef8f8d5240f92099d5584e03edbb87d1a2190d280ed1d1ab74bd9b2c6cdfe`.
- **The signature:** a **valid** DER signature over the probe's test message.
- **Low-S:** its `s` happened to be low. One signature proves nothing, so Satkeep still normalises `s` every time, as the applet's comment says to.

#### Schnorr with an untweaked key, for the Taproot script path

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

v0.12 has no Schnorr commands at all: the probe's checks (the staged key, the BIP340 signature, the BIP341 tweak) never got that far. **So Savings with a beneficiary can't use this card as it stands,** and the Taproot shape stops here for these cards (`docs/milestone-3.md`). See the conclusion at the top, and `applet-upgrade-plan.md`.

### 4. PIN rules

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

### 5. Other findings for the outside review

- **The seed can't be made on the card.**
  - The applet only imports a seed (`INS 0x6C`, 16 to 64 bytes). There's no on-card generation in the source.
  - This conflicts with `docs/milestone-3.md`'s ground rule that "each card's seed is made on the card".
  - The probe does the next best thing: 32 random bytes, made in memory on the PC, handed to the card once through the secure channel, and never shown or kept. Nobody can ever see that card's seed.
  - **Brent's decision (11 December 2026):**
    - **For this test card,** a seed made by the PC is fine.
    - **The real product still needs a decision.** Satochip's answer (16 December 2026): no on-card seed in any version, but v0.16 adds `INS_GET_RANDOM` (`0x30`), the card's own random bytes. If the phone made the card's seed at setup, the phone would briefly hold 2 of the 3 Savings keys: its own phone key, and the card's seed until it's handed over and wiped. Together those can move Savings. The brief's rule is that no one key, or one place, can move Savings alone. So this needs a decision, then the outside review.
- **The secure channel:**
  - It's required for every command except GET STATUS and the two that open the channel.
  - It uses ECDH on secp256k1, then AES-128-CBC and HMAC-SHA1 with a counter against replays.
  - The client learns the card's channel key from the card itself, so it should check that key against the authenticity certificate.
  - It's marked for the outside review, as Part A, step 2 asks.
- **Networks:** the card doesn't know about networks and will derive any path, mainnet included. **Confirmed on `2f2817b2`:** it derived `m/87'/0'/0'`. Satkeep must refuse a mainnet path before anything reaches the card, as the Ledger code does. That was a public key from a test seed.
- **2FA:** the card's optional 2FA (an HMAC from a second device for every signature) stays off, as Satochip's setup leaves it.
- **Updating a card:** shop cards come with the applet installed. **Satochip says they're locked** (16 December 2026): the owner can't replace the applet. Only Satochip's DIY cards are unlocked.

## The steps (on Brent's PC)

These need the USB card reader and the cards. **They never ask for your PIN in a chat.** Only the probe asks for it, in the console, without showing it. Nothing the probe prints is secret: copy its output into the PR.

### Before you start

- **The cards:**
  - Use **one** card for the test (step 5), a fresh one that has never been set up.
  - The other cards only get a status read (step 4), which changes nothing.
  - Put a sticker on the test card ("Satkeep test card 1").
- **The test PIN:** choose one for that card that you use nowhere else. Keep it in your own notes, never in a chat or a file in the repo.
- **Python:** the PC has Python 3.14, which works: `pyscard` 2.3.2 publishes a Windows wheel for it.
- **The reader:** Windows' Smart Card service starts on its own when you plug the reader in.

### 1. Install the probe's packages (once)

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

### 2. Check the probe itself (no card needed)

```powershell
.venv\Scripts\python.exe satochip_probe.py selftest
```

It should say the verifier and the tweak **PASS** the official vectors (BIP340, BIP86).

### 3. Plug in the reader

Plug the reader into a USB port and leave it empty.

### 4. Read each card (changes nothing)

Put one card on the reader, then:

```powershell
.venv\Scripts\python.exe satochip_probe.py status
```

Do this for each of the three cards. Each prints its version, whether it's set up and seeded, its tries left, and whether authenticity passes.

A fresh card needs no PIN. On a card that's set up, like the test card after step 5, v0.12 exports its certificate only after the PIN:
- **`status` asks for it** first, without showing it.
- **Press Enter to skip** the authenticity check instead.
- **A wrong PIN uses one of the card's tries,** and the probe then reports it rather than retrying.

### 5. Test one fresh card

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

### 6. Send the results

Copy the output of steps 2, 4 and 5 into the PR, or a chat. It holds versions, flags, public keys, test messages and signatures, and nothing secret. The "on the card" rows above are then filled in from it.

### If something goes wrong

- **"No card found":** the card isn't on the reader, or the reader isn't plugged in. The probe waits up to 10 seconds for pysatochip to connect to the card.
- **`status` asks for a PIN:** the card is set up, and on v0.12 its certificate needs the PIN. Type it, which isn't shown, or press Enter to skip the authenticity check.
- **The test card says `Set up: True`:** don't run `test` on it. Pick another card, or tell me.
- **The PIN is typed wrong twice in a row:** nothing is sent. The probe checks the two entries match before touching the card.

## Assumptions

Each one is written down here, as the project rules require.

- **Key path `m/87'/1'/0'`:** the same test-only placeholder as every Satkeep key.
- **PIN tries 5, PUK random:** Satochip's own defaults, and **Brent's decision (11 December 2026): 5 tries.** So brief Section 19's "Forgot PIN" line reads "After 5 wrong tries…", and 5 wrong PINs lock the card for good.
- **The probe's packages are hash-pinned and at least 14 days old,** wheels only except pyaes. See "The steps", step 1.
- **The probe uses Satochip's own Python client (`pysatochip`).** It's maintained by Satochip and LGPL-3.0, so it's fine for a findings tool. Part A, step 2 chooses how the Rust crate talks to the card. `docs/milestone-3.md` asks to prefer an existing implementation, and otherwise to port it with established crypto crates.
- **The test messages are SHA-256 of fixed strings,** printed with their signatures. They're never transactions.
- **The probe's BIP340 verifier follows BIP340's reference code** and only verifies. It's checked against the official test vectors before every test run. ECDSA is verified with `cryptography`.
- **Sources:** SatochipApplet's source at tags `v0.14-0.2` and `master` (v0.16-0.2), its releases page, and pysatochip `master` (0.18.10), read on 11 December 2026. Brent's cards may run an older applet than either. Section 1 of the probe's output says which.
