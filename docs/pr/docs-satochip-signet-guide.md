The guide for Brent's test card on signet (Milestone 3, Part A, step 5): `docs/satochip-signet.md`, written like `docs/ledger-signet.md`. **The guide only:** Brent runs it after this merges, and the results go in a later PR.

## What it covers

- **Plain Savings:** the card alone is refused, card + PHONE pays, card + HELPER pays.
- **Adding a beneficiary:** the move, approved with the card and PHONE.
- **Savings with a beneficiary:** card + PHONE pays, card + HELPER pays, a check-in with the card and PHONE.
- **The end:** what's left goes back to the faucet.

## Safety

- **Only the test card `2f2817b2`.** The other two go in another room before the reader is plugged in. Before any PIN, the probe shows the card's ID and tries left. After that, the card's key must match the one recorded on 16 December.
- **One deliberate wrong PIN,** skipped if one was already mistyped. The right PIN follows straight away. Five in a row lock the card for good, and the guide says to stop at 3 left.
- **The PIN goes only in the hidden prompt.** Screenshots are checked for it before they're sent.
- **One command per box,** so a second pasted command can't land in the PIN prompt.

From the last two runs: a separate clone, waiting for the faucet's confirmation, and moving an earlier run's folder aside. This run's files all go in one new folder, so the demo's and the Ledger's aren't touched.

## Checked

- **Every command in steps 1–12 was run in order,** taken from the file itself, in Windows PowerShell on a throwaway regtest node. Funded with the guide's minimum (0.0002 BTC), it ended at 0. The refusal with one approval matched the guide's words.
- **A key file stood in for the card.** The card's own prompts, the wrong PIN and the probe's `status` weren't run. Their wording comes from the code and from the 16 December run on the test card. No card or reader was touched.

## Also changed

- Links to the guide from the card's and the CLI's READMEs.
- The README's crate table said the card does "plain Savings only, for now". It has also signed Savings with a beneficiary since #48 (on the simulated card), so that's corrected.

## Security review

**None.** The diff is Markdown only. It has no PIN, private key or recovery phrase. The one key in it is the test card's public key, already in the card's README. Every command uses signet, and the PIN is never an argument or a file.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
