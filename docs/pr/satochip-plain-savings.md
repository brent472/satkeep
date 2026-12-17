## Satochip as DEVICE for plain Savings (Milestone 3, Part A, step 2)

**Based on `main`** now that #42 (the findings) is merged. `main` is merged in, including #46 and #47, which make Savings with a beneficiary P2WSH.

### CodeQL: the secure channel's IV is built with no constant in it

CodeQL's first run on this PR (it runs only against `main`) flagged two places as "Hard-coded cryptographic value … used as an initialization vector": `channel.rs` `wrap_with` and `card_side::seal`. Both started from `let mut iv = [0u8; 16]`, which was overwritten with 12 random bytes and the 4-byte counter before use. That makes them false positives, but they're fixed rather than dismissed:
- **A helper, `iv(random, counter)`,** builds the IV straight from those 16 bytes with `std::array::from_fn`, with no array filled in first. Both places use it. The bytes on the wire are unchanged, and the pysatochip vector tests still pass.
- **New tests:**
  - `the_same_command_twice_gets_two_different_ivs`: wrapping one command twice gives different first 12 bytes, and the counter goes up by 2 (and is odd).
  - `the_iv_is_the_random_bytes_then_the_counter`: the layout.

### Fixed for #47: the card refuses Savings with a beneficiary by its rules

#47 makes Savings with a beneficiary P2WSH too. `check_policy` used to tell the two shapes apart by descriptor type (`Descriptor::Wsh(_) => Ok(())`), so after #47 the card would have signed for a wallet with a beneficiary. This PR passed alone but would have failed together with #47.
- **`check_policy` now refuses any wallet with a HEIR** (`policy.has_heir()`), and anything but P2WSH as before. It's the same assumption #47 fixed in `satkeep-restore`.
- **The card stays on plain Savings in this PR.** Signing the beneficiary shape (ECDSA, which these cards can do) is the next step, with its own tests.
- **Tests:**
  - `a_wallet_with_a_beneficiary_is_refused_for_now` (`simulated.rs`) now asserts the wallet is the P2WSH `wsh(or_d(…))` shape. It is refused with the PSBT unchanged and nothing sent to the card. Its `expect_err("Taproot")` is renamed.
  - The CLI's `a_wallet_with_a_beneficiary_is_refused_before_looking_for_a_card` (`card.rs`) is unchanged.
  - With the `has_heir` check taken out, both tests fail; with it, both pass.
- **Wording:** the error, the crate doc, `check_policy`'s comment and both READMEs no longer say the beneficiary shape needs Schnorr. It's ECDSA now; the card just isn't enabled for it yet. The CLI help already said only "Savings without a beneficiary, for now", so it's unchanged.
- **Checks after the merge:**
  - `cargo test --workspace --all-features` on regtest: 38 suites, 301 passed, 0 failed (6 ignored: Speculos and the 61,320-block test).
  - `cargo clippy -D warnings` passes.
  - `cargo deny check` passes.

The new crate `satkeep-satochip` makes a Satochip card on a USB reader (PC/SC) the DEVICE key of **plain Savings only**: `wsh(sortedmulti(2,…))` with ECDSA. The CLI gets `satkeep card-key` and `satkeep sign --card`. **Savings with a beneficiary is left out:** today it's Taproot, and the test cards' v0.12 applet has no Schnorr signing. Satochip has since confirmed shop cards are locked (#42), and brief 3.43 moves that shape to P2WSH (Part A, step 3, its own PR from `main`); the card signs it after that. Test networks only. No card was touched while writing this.

### How it signs

The card has no screen, so everything is checked before it signs:

1. **The wallet:** plain Savings on a test network. Otherwise it's refused before the payment is shown.
2. **The payment:** the CLI shows it with the usual checks (every coin is this wallet's, and amounts match the wallet's own record) and asks `Approve? (y/N)`. Only then does it look for the card and ask for the PIN, unseen.
3. **Each coin, without the card:**
   - DEVICE's key is in it at `m/87'/1'/0'/{0,1}/i`, equal to the wallet's DEVICE key at that index;
   - its script, rebuilt from the wallet's descriptor, matches both the coin and the PSBT's witness script;
   - it signs with `SIGHASH_ALL`, and DEVICE hasn't signed it already.
4. **The card:** its key at `m/87'/1'/0'` must be the wallet's DEVICE key, or nothing is sent to sign.
5. **Signing:** for each coin, the card derives the key, which must match, then signs the BIP143 sighash. The signature is normalised to low-S and checked against DEVICE's key.
6. **The PSBT changes only if every coin was signed.**

**Paths:** only the master key, `m/87'/1'` (for fingerprints) and keys under `m/87'/1'/0'` are ever sent to the card. Mainnet's `m/87'/0'/…`, or anything else, is refused before a command goes out.

### Ported from Satochip's own client

There's no Rust Satochip client, so the secure channel and the card's signed answers are **ported from pysatochip 0.18.10**, onto RustCrypto's `aes`/`cbc` and libsecp256k1. The README maps each Rust function to the pysatochip function it ports.

- **Checked against pysatochip itself:** `probe/make_vectors.py` ran pysatochip's channel and parsers on fixed inputs, from the probe's existing `.venv`, with nothing newly installed. The unit tests check the port gives byte-for-byte the same session keys, encrypted commands, decrypted answers and keys.
- **The simulated card** (feature `simulated-card`, tests only) answers as the applet does, from its source. It isn't the applet: the real check is the hardware steps in the README, on test card `2f2817b2`.

### Tests

All run locally on Windows with `BITCOIND_EXE` set: the whole workspace passes (38 test binaries), and clippy `-D warnings` is clean.

| Where | What |
| --- | --- |
| `satkeep-satochip` unit tests (11) | The channel and parsers match pysatochip's vectors. Changed or cut answers are refused, and so is a key signed by another authentikey. Only test-network paths pass. A PIN that can't be right (under 4 or over 16 characters) is refused before the card. |
| `tests/simulated.rs` (11, regtest) | **Works:** the card's key is a `tpub` at `m/87'/1'/0'`; card plus PHONE, or plus HELPER, spends, even with a card that signs high-S. **Refused, with nothing signed and the PSBT unchanged:** the card alone (refused by Satkeep and, built by hand, by the node); a wrong PIN (count-down, blocked after 5, then even the right PIN); signing without the PIN; a card that isn't DEVICE; a mainnet path; a wallet with a beneficiary; another wallet's script; a card whose signature isn't DEVICE's; signing twice. |
| `satkeep-cli/tests/card.rs` (3, regtest) | With no card: a wallet with a beneficiary is refused before the payment is shown; a declined payment never looks for a card or reads the PIN; `--card` conflicts with `--key-file`, `--key-stdin` and `--ledger`. |

### On the real test card

The README's "On the test card" section gives Brent's steps, all on regtest with card `2f2817b2` only:
1. `card-key`;
2. `create` with the card as DEVICE;
3. pay with the card plus PHONE (the card alone is refused at `broadcast`);
4. one wrong PIN, then the right one.

The output is public keys and txids only. **Not run yet.**

### Dependencies

| Crate | Why | Licence |
| --- | --- | --- |
| `pcsc` 2.9.0, `pcsc-sys` 1.3.0 | The card reader, through the OS smart card service. Linux needs `libpcsclite-dev`: CI now installs it in every job that links the CLI (build, regtest, fuzz, exit drill, fuzz-long). | MIT |
| `aes` 0.9.2, `cbc` 0.2.1, `block-padding` 0.4.2 | AES-128-CBC with PKCS#7 for the applet's secure channel (RustCrypto). `aes` 0.9.3 and up need Rust 1.89; the workspace is on 1.87. | MIT OR Apache-2.0 |
| `rpassword` 7.5.5, `rtoolbox` 0.0.6 (CLI) | The PIN, typed without being shown. | Apache-2.0 |

`getrandom`, `zeroize`, `bitcoin` and `secp256k1` were already in the build. HMAC-SHA1, SHA-256, ECDH and ECDSA come from `bitcoin`/libsecp256k1. `fuzz/Cargo.lock` gains the same crates at the same versions.

**`cargo deny check`:** passes, after merging `main`. (Before, advisories failed on the base branch without this change: RUSTSEC-2026-0649, -0650 and -0659 for `serde_json`, and yanked `serde`, `serde_core`, `serde_derive` and `pin-project-lite`. `main` has since fixed them.) None of the crates this PR adds is flagged.

### On the test card: passed (16 December 2026)

Brent ran "On the test card" on `2f2817b2`, on regtest. Everything passed, and it's recorded in the crate README:
- **`card-key`:** the tpub decodes to `02fafef8…c6cdfe`, the probe's key.
- **pay1:** the card signed; broadcasting with the card alone was refused; PHONE signed; then it was sent (`55d17b4d…e5930`).
- **pay2:** a wrong PIN was refused with "4 tries left" and nothing signed; then the right PIN signed.

### Security review

**The IV change for CodeQL (17 December 2026): none.** An independent review of the `channel.rs` diff (the `/security-review` method, keeping only confidence 8 or higher) found:
- **The bytes on the wire are unchanged:** the 12 random bytes, then the counter, big-endian. The pysatochip vectors still pass.
- **The counter:** it's read before it's incremented in both places, and the overflow check is intact. Host counters are odd and the card's even, so no IV repeats in a session.
- **Every IV byte** comes from the random bytes or the counter, and the indexing can't go out of bounds.
- **Nothing new is logged or exposed.**
- **The new test can't flake:** it would fail only if two 12-byte random values collided, about 1 in 2^96.
- **Not in this diff:** `random()` still zero-fills its buffer before `getrandom` fills it. That's no weakness, since a failed `getrandom` returns an error and never the zeros.

**The fix for #47 (17 December 2026): none.** An independent review (the `/security-review` method, with its own pass to disprove each candidate, keeping only confidence 8 or higher) read the fix commit, the whole of `satkeep-satochip/src/lib.rs` and the CLI's card call sites. It dismissed:
- **`has_heir()` false with a HEIR:** the policy's only constructor refuses a HEIR key without a heir delay and the other way round.
- **Taproot or another non-P2WSH wallet:** still refused after the `has_heir` check, and `new_taproot` never makes a plain wallet.
- **A plain policy with a PSBT carrying the `or_d` script:** each input's script is rebuilt from the policy at DEVICE's index and must equal the PSBT's `witness_utxo` and `witness_script`, before anything reaches the card.
- **A signing route that skips `check_policy`:** `Card::sign` is the only public one and calls it first. The CLI calls it before showing the payment.
- **Previous transactions:** the CLI runs `check_inputs` before contacting the card. That's unchanged.
- **DEVICE checks, and the PIN and keys:** the key, path, fingerprint, signature and sighash checks are unchanged. Nothing new is printed or logged.

**Gate-0 merge (16 December 2026): none.** The merge from #42 and the wording here change only Markdown (Satochip's answers, the stopped upgrade plan, the beneficiary shape moving to P2WSH); a security review of that diff found nothing in scope. No code changed.

**The crate (earlier):** **Findings: none.** A security review of the diff (the `/security-review` method: a finding pass, then trying to disprove each, keeping only confidence 8 or higher) checked:
- **What the card can be made to sign:** the wallet's shape, every coin's key, script and sighash type, the card's key against DEVICE's, test-network paths only, and the signatures (low-S, against DEVICE's key, kept only once every coin is signed).
- **Amounts and fees:** the card path runs the same `check_inputs` as key signing, before approval.
- **CLI flags:** no combination skips the approval.
- **The PIN:** never an argument, never printed, `Debug` redacted, sent only encrypted, wiped from memory.
- **The channel port** against pysatochip: key derivation, IVs that are never reused, the MAC, and checks on decrypted answers.
- **The parsers' bounds and signature checks.**

### Assumptions written down

These are in the crate README:
- **No screen:** the approval happens on the computer.
- **The card's answers carry no MAC,** so every key and signature is checked against the wallet's DEVICE key.
- **The channel isn't yet tied to a genuine Satochip:** authenticity is pending. A fake card or reader could learn the PIN, but it can't make DEVICE's signatures.
- **The PIN is 4 to 16 characters,** never an argument and never printed. It's wiped from memory once sent.
- **Exclusive reader access.**
- **Applet 0.12 or newer, with 2FA off.**

🤖 Generated with [Claude Code](https://claude.com/claude-code)
