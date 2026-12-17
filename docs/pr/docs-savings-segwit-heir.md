## Design note: Savings with a beneficiary in P2WSH (brief 3.43)

**A design note only, for Brent's approval. No code changes until it's approved.** Milestone 3, Part A, step 3. Branched from `main`, separate from the card PRs (#42, #43).

New file: [`docs/savings-segwit-heir.md`](docs/savings-segwit-heir.md).

### The proposal in short

- **The script:** `wsh(or_d(multi(2, PHONE, DEVICE, HELPER), and_v(v:pkh(HEIR), older(61320))))`. It's built with rust-miniscript.
  - rust-miniscript's own compiler picks exactly this script from the policy "2 of 3, or else HEIR after the delay".
  - It's also Liana's P2WSH shape.
  - It's sane and non-malleable, needs a signature on every path, stays within resource limits, and Bitcoin Core accepted and mined both paths on regtest.
- **Plain Savings stays `wsh(sortedmulti(2, …))`.**
- **Measured on regtest** (input size at the real 61,320-block delay):

  | Path | P2WSH (proposed) | Taproot (today) | Plain Savings |
  | --- | --- | --- | --- |
  | 2 of 3 | 112.25 vB | 116.75 vB | 104 vB |
  | HEIR alone | 103.25 vB | 83.75 vB | n/a |

  Everyday spends get about 4% smaller, and the heir's one claim about 23% bigger. The Taproot and plain figures match the Ledger's signet run.
- **On-chain:** before it's spent, an output looks like any P2WSH, with no key shown. Every Savings payment shows the whole script, including HEIR's key hash and the delay: the cost brief 3.43 accepts.
- **Exit:**
  - Liana v15.0 and Bitcoin Core 31.1 are expected to spend both paths: from Liana's source and tests, and Core's miniscript support. The exit drill confirms this in the code PR.
  - Sparrow can't read this shape (from its parser's source), so it stays the route for plain Savings only.
- **Signers:**
  - Key files and the Ledger need no code change.
  - The Satochip crate's checks widen to accept this shape for the 2-of-3 path, in a later PR.
- **Taproot** stays in `satkeep-savings` behind its own constructor, tested in the library's regtest suites, and is never used by the CLI.
- **Found while inventorying:** `satkeep-restore` routes by `starts_with("tr(")` and finds HEIR's path only in a Taproot leaf. Under P2WSH it would send a wallet with a beneficiary to Sparrow, and its heir route would find nothing. Both are in the note's change list.
- **Brent's reruns** after the code PR, with a beneficiary only:
  - the signet demo's `move`, `beneficiary` and `heir` steps (rows 4–8);
  - the Ledger on signet, section B (steps 8–12).

### How it was checked

- **Sizes:** a scratch regtest test, never committed, made with Satkeep's own signer and finalizer. It spent each shape and path, and `testmempoolaccept` accepted every transaction before it was mined.
- **The miniscript properties:** read from rust-miniscript 12.3.7 at delays of 10, 61,320 and 65,535.
- **The compiler's choice:** in a scratch project with miniscript's `compiler` feature, offline.
- **Liana:** read from `analysis.rs` and `mod.rs` at the v15.0 tag's commit `4684d5cb`.
- **Sparrow:** read from `drongo`'s `OutputDescriptor.java` on master (`70c3bf79`, 15 December 2026).

### Security review

**None.** An independent security review of the diff, using `/security-review`'s method and filters (HIGH or MEDIUM, at least 80% confidence), also covered the note as a design. What it checked:
- **Secrets:** none in the diff. Only public figures, such as script sizes and example opcodes.
- **The script:**
  - no single key, the helper included, can spend;
  - HEIR with any one other key can't skip the delay;
  - `older(61320)` is a block-based BIP68 value, encoded as a 3-byte push;
  - the script is non-malleable: `or_d` over an `e` `multi`, no mixed timelocks, no repeated keys.
- **No check gets weaker:** `check_inputs` keys its "whole previous transaction" rule on P2WSH, not on "not Taproot", so it protects the beneficiary shape too. The move and check-in checks don't change.
- **The planned card and restore changes are safe:**
  - the card signs only the 2-of-3 path, with the witness script matched to the wallet's;
  - the restore fix removes a wrong route and weakens nothing.
- **One wording fix, made:** NULLFAIL is a relay rule, not consensus. A miner could swap the heir witness's empty items, but that changes only the wtxid. The note says so now.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
