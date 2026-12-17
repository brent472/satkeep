## Satochip findings (Milestone 3, Part A, step 1)

What Satochip's applet and client say the card can do, and a probe to confirm it on Brent's cards. **No signing code, and no crate code yet:** `crates/satkeep-satochip/` holds only the README and `probe/`, and it isn't in the Cargo workspace. Test cards and test networks only.

### Results on Brent's test card (13 December 2026)

Card `2f2817b2` runs **applet v0.12-0.5**, and Brent reports his other cards do too.

| Check | Result |
| --- | --- |
| Setup | Done with 5 PIN tries |
| No PIN | Refused |
| One wrong PIN | Refused, 4 tries left |
| The right PIN | Tries back to 5 |
| DEVICE key at `m/87'/1'/0'` | `02fafef8f8d5240f92099d5584e03edbb87d1a2190d280ed1d1ab74bd9b2c6cdfe` |
| ECDSA | Valid; `s` low on this one signature, and Satkeep normalises anyway |
| Untweaked Schnorr | Refused, `0x6D00` (no such instruction on v0.12) |
| Tweaked Schnorr | Refused, `0x6D00` |
| Mainnet path | Derived, so Satkeep must refuse it |
| Authenticity | Not checked yet. Fresh, it failed with `0x9C04` (setup not done). After setup, `status` crashed: v0.12 wants the PIN before exporting the certificate. Fixed; pending Brent's rerun. |

**Conclusion:**
- These cards can sign **plain Savings** (SegWit, ECDSA).
- They **can't** sign **Savings with a beneficiary** (Taproot). Per `docs/milestone-3.md`, the Taproot shape stops here for them.
- **Upgrading the test card's applet** to v0.16-0.2 was planned (`crates/satkeep-satochip/applet-upgrade-plan.md`) and **stopped at gate 0 on 16 December 2026:** Satochip says its production cards are locked. Nothing was ever run on a card, and the default key is never tried on Brent's cards.
  - **Tools:** GlobalPlatformPro v26.06.04 and Satochip's v0.16-0.2 CAP, with sizes and SHA-256s.
  - **What gets erased:** everything the applet holds, including the authenticity certificate, so the upgraded card fails authenticity for good.
  - **Gates:**
    1. Ask Satochip whether these cards are locked.
    2. Confirm it's card `2f2817b2`.
    3. `gp --info`, with no keys.
    4. One read-only try of the default key, once ever, since too many wrong keys brick the card.
    5. Only then, with Brent's approval again, delete and install.
  - **How we'd confirm it worked:** with `gp --list` and the probe.

### Satochip's answers (16 December 2026)

What Satochip told Brent in reply to gate 0. **These are Satochip's statements, not checked on a card.** They're in the README ("Satochip's answers") and the upgrade plan:
- **Production cards are locked.** Satochip manages their GlobalPlatform keys, so the owner can't replace the applet, and the upgrade plan stops for Brent's cards. Satochip's DIY cards come unlocked, for development.
- **v0.16 is a pre-release.** Shop cards with it are planned for early 2027.
- **Untweaked Schnorr with a BIP32-derived key works in v0.16:** `getBIP32ExtendedKey` (`0x6D`), then `INS 0x7C` with P1 = `0xFF` and P2 = `0x01`, then `INS 0x7B` with the sighash.
- **Watch-outs:**
  - the bypass needs the Nostr policy as well as the Schnorr policy;
  - the card signs any hash;
  - one staged key per session.
- **Seed:** no on-card generation. v0.16 adds `INS_GET_RANDOM` (`0x30`).

Brief 3.43 (16 December 2026) then moved Savings with a beneficiary from Taproot to P2WSH, which these v0.12 cards can sign with ECDSA.

### What's here

- **`crates/satkeep-satochip/README.md`:** the findings, each with what Satochip's open-source applet and client say and a row for what Brent's cards actually do. Those rows stay **pending** until the probe is run. It also has the exact steps for Brent's PC.
- **`crates/satkeep-satochip/probe/satochip_probe.py`,** using Satochip's own Python client (`pysatochip`):
  - `selftest` needs no card. It checks the probe's BIP340 verifier and BIP341 tweak against the official vectors.
  - `status` reads any card with no PIN: applet version, flags, tries left and the authenticity check.
  - `test` takes one fresh card. It sets it up with a test PIN Brent types, gives it a random seed nobody sees, and checks the PIN rules (one wrong PIN only). Then it signs two test messages: ECDSA, untweaked Schnorr and tweaked Schnorr. Finally it notes whether the card derives a mainnet path.
- `.gitignore` ignores the probe's `.venv/`.

### The answers so far, from the source

1. **Applet version:**
   - Schnorr arrived in v0.14-0.1.
   - The untweaked "bypass" arrived in v0.14-0.2 (December 2024, beta).
   - The newest is v0.16-0.2. Brent's cards: pending.
2. **Authenticity:** checked against Satochip's root CA and sub-CA bundled in pysatochip, with the certificate's subject matching the card's serial, then a challenge-response. Needs no PIN. Brent's cards: pending.
3. **Signing:**
   - **ECDSA:** a DER signature with the derived key, **not low-S**, so Satkeep must normalise `s`.
   - **Schnorr for the script path: looks possible.** Stage the derived key with `P2 = 0x01`, which is no tweak (the Nostr bypass), then sign BIP340 over the given sighash.
   - Brent's cards: pending. This is the one that decides whether Savings with a beneficiary can use the card.
4. **PIN rules:**
   - Tries are set at setup. Satochip's own setup uses 5, with a random PUK no one knows.
   - So 5 wrong PINs lock the card for good, and only a factory reset brings it back, empty.
   - From v0.16 that reset needs no PIN: anyone holding the card can wipe it, but not use it.

### Brent's decisions (recorded in the README)

- **The seed can't be made on the card:** Satochip's applet only imports a seed, while `docs/milestone-3.md` says each card's seed is made on the card.
  - **For this test card,** a seed made by the PC is fine. The probe makes 32 random bytes, hands them to the card through the secure channel, and never shows or keeps them.
  - **The real product still needs a decision,** pending Satochip's answer on making the seed on the card. If the phone made it at setup, the phone would briefly hold 2 of the 3 Savings keys.
- **PIN tries: 5.** So 5 wrong PINs lock the card for good, and that's the [N] in the brief's "Forgot PIN" line.

### New dependencies

Python packages, for the probe only, installed into a local `.venv`. No Rust dependency changes; `cargo deny` is unaffected.

**Why each is here:**
- **`pysatochip` 0.18.10** (LGPL-3.0, Satochip's own client). `docs/milestone-3.md` asks to prefer an existing, maintained implementation of Satochip's protocol, including its secure channel. Using it here means the findings test the card, not a port of ours.
- **`pyscard` 2.3.2,** pysatochip's PC/SC layer, with a Windows wheel for Python 3.14.
- **What they need on Windows with Python 3.14:**
  - `cryptography` 50.0.2, with `cffi` 2.1.1 and `pycparser` 3.12;
  - `pyopenssl` 26.4.0;
  - `pycryptodomex` 3.24.2;
  - `certifi` 2026.11.20;
  - `pyaes` 1.6.1.
- **`setuptools` 84.2.1,** only to build pyaes.

**How they're pinned** (`probe/requirements.txt`, `probe/build-requirements.txt`):
- **Every package is pinned with its SHA-256,** taken from PyPI's metadata for the files pip installs on Windows x64 with CPython 3.14. pip installs with `--require-hashes`.
- **Every version was at least 14 days old** on 11 December 2026. cryptography 51.0.1 and pyOpenSSL 26.5.1 are too new, so it's 50.0.2 and 26.4.0. pyOpenSSL 26.4.0 also requires cryptography below 51.
- **Wheels only** (`--only-binary :all:`), **except pyaes,** which is published as source only (`--no-binary pyaes`), with its hash still checked. It's built with the hash-pinned setuptools installed first, and `--no-build-isolation`, so the build doesn't fetch an unpinned setuptools.

### Steps for Brent

The README's "The steps" section:
1. Install into `.venv`.
2. Run `selftest`.
3. Plug in the reader.
4. Run `status` on each card.
5. Run `test` on one fresh card.
6. Send the output, which holds nothing secret.

The PIN is typed only into the probe, which doesn't show it.

### Checks

- `python satochip_probe.py selftest` passes here: the BIP340 vectors 0, 1, 4, 5 and 6, a wrong-message check, and the BIP86 tweak vector.
- Not run against a card: the reader isn't attached to this session, and the PIN must be Brent's to type.
- No Rust code changed.
- The two requirement files read as pip reads them: 10 requirements, each pinned with `==` and a SHA-256, covering the whole dependency tree on Windows with CPython 3.14 (from each pinned version's own dependency list on PyPI).
- **Fixed after Brent's first run** (install and `selftest` passed, then `status` failed before anything reached the card):
  - **The cause:** pysatochip connects to the card, selects the applet and reads its status in its card-monitor observer, which can run after `CardConnector()` returns. The probe sent GET STATUS before then, on an unconnected connection, and pyscard 2.3 refused it ("Invalid protocol in transmit").
  - **The fix:** `connect()` now waits, up to 10 seconds, until the observer has selected the Satochip applet and read its status. Satochip's own CLI simply sleeps 1 second there. Nothing else changed.
  - **The test's second connect:** it was already ready when the constructor returned, because the monitor thread already knows the card and runs the observer synchronously. The same wait covers it.
  - **Checked:** with a stand-in connector, the probe waits for an observer in another thread, returns at once when the observer ran in the constructor, and gives up with "No card found" after the timeout.
- **`status` on a set-up card (after Brent's run):**
  - It asks for the PIN, hidden, before the authenticity check, or skips the check if Enter is pressed. It reports errors instead of crashing.
  - Checked with a stand-in card: right PIN, skip, wrong PIN, not set up, and an error inside the check. The PIN is never printed.
- **Not tried:** a real install. It would download the packages, so it's Brent's first step. If a hash or version doesn't match, pip stops before installing anything.

### Security review

**Gate-0 update (16 December 2026): none.** A security review of that diff (`/security-review`) found nothing: it changes only Markdown (the README, the upgrade plan, this description), which the review treats as out of scope. It adds no commands, keys, PINs or secrets, and it removes the default-key try for Brent's cards rather than adding one.

**The probe (earlier): none.** I ran a security review of the diff (`/security-review`). Nothing reached the reporting threshold. What it checked:
- **The PIN:**
  - It's read only with `getpass`, twice, and is never in the command line, the environment, a print or a log.
  - pysatochip's setup and PIN calls log only fixed text, and their errors carry tries left or status words, never the PIN.
  - Logging is held at WARNING, so pysatochip's debug output (the card's certificate and serial) stays off.
- **The PUK, the second PIN and PUK, and the seed:**
  - All come from `secrets.token_bytes`.
  - None is printed or written anywhere, and the seed is never even held in a variable.
- **The wrong-PIN check:**
  - The wrong PIN is random and redrawn if it ever equals the real one, so the real PIN is never sent as the wrong one.
  - It uses one try of five, so the card can't lock.
  - The cached PIN is cleared before each check that must be refused, so the library can't quietly unlock with it.
- **Signing:** only two fixed test hashes are signed. Nothing builds or signs a transaction, and the script itself never signs.
- **The verifiers:**
  - BIP340 verification follows the reference and passes the official accepting and rejecting vectors.
  - ECDSA is checked with `cryptography`.
- **Injection and paths:** no shell, subprocess, `eval` or file paths from input.
- **One caveat:** the review read pysatochip's `master` branch, not the pinned 0.18.10 tag. A diff between the two around PIN, setup and seed import would confirm they match.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
