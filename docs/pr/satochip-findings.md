## Satochip findings (Milestone 3, Part A, step 1)

What Satochip's applet and client say the card can do, and a probe to confirm it on Brent's cards. **No signing code, and no crate code yet:** `crates/satkeep-satochip/` holds only the README and `probe/`, and it isn't in the Cargo workspace. Test cards and test networks only.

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

### For Brent to decide

- **The seed can't be made on the card.**
  - Satochip's applet only imports a seed. `docs/milestone-3.md` says each card's seed is made on the card.
  - The probe makes 32 random bytes on the PC, hands them to the card through the secure channel, and never shows or keeps them.
  - Accept that (later, the phone would make it at setup), or ask Satochip for on-card generation.
- **N in "After [N] wrong tries":** 5, if Satkeep keeps Satochip's setup.

### New dependencies

Two Python packages, for the probe only, installed into a local `.venv` and pinned in `probe/requirements.txt`. No Rust dependency changes; `cargo deny` is unaffected.
- **`pysatochip` 0.18.10** (LGPL-3.0, Satochip's own client). `docs/milestone-3.md` asks to prefer an existing, maintained implementation of Satochip's protocol, including its secure channel. Using it here means the findings test the card, not a port of ours.
- **`pyscard` 2.3.2,** pysatochip's PC/SC layer, with a Windows wheel for Python 3.14.

pip also installs their own dependencies (`cryptography`, `pyopenssl`, `pycryptodomex`, `pyaes`, `certifi`).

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

### Security review

**None.** I ran a security review of the diff (`/security-review`). Nothing reached the reporting threshold. What it checked:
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
