Records Brent's rerun of the Ledger on signet with Savings with a beneficiary in P2WSH (brief 3.43; the design note's Section 9, item 2). It ran on the evening of 18 December 2026 (19 December UTC), blocks 335,814–335,821. Docs only. Both halves of Section 9's reruns are now done.

## Checked on the chain

Every transaction was read back from the signet node on Brent's PC, from the blocks themselves.

- **All four IDs** were found whole, so the ones read from screenshots match character for character. Their fees and amounts match too.
- **Blocks:** funding 335,814, the move 335,816, step 11 335,820, step 12 335,821. Each spends the one before it.
- **Addresses** were derived by Bitcoin Core from the wallets' public descriptors: the funding, the move's output (`tb1qczn4…huyvp`) and step 11's change.
- **Who signed** was read from the PSBTs, by key fingerprint. It matches Brent's table.
- **Scripts:** steps 11 and 12 spend the P2WSH `or_d` script through its 2 of 3. The move spends plain Savings.

**From Brent's notes, not checkable on the chain:** what the Ledger showed, the first refusal, the second try, and the faucet's five replaced amounts.

**One detail differs from the notes:** the doc doesn't repeat that the Ledger locked itself "during the 18-minute wait for the move to confirm". The move confirmed within about 3 minutes: PHONE's signature was saved at 18:14 and the node received the block at 18:17. The registration was saved at 18:35, about 18 minutes after that. The doc says only that the Ledger locked itself while it waited.

## Changes

- **`docs/ledger-signet.md`:**
  - The December run is the current result for Savings with a beneficiary. October's plain steps 5–7 still stand, and its Taproot steps are kept as history.
  - **New note:** the Ledger locks itself during the waits, what the refusal looks like, and what to do. Step 10 has a reminder.
- **Marked done:** the design note's Section 9, `docs/signet-demo.md`, `docs/milestone-1-status.md` and the root README.
- **A correction to #50, in `docs/signet-demo.md`:** December's two descriptors had only the receive branch (`/0/*`), so the change addresses couldn't be checked from them. They now have both (`/<0;1>/*`), like October's, and Bitcoin Core derives the recorded receive and change addresses from them.

The clearer error message for a locked Ledger is a separate PR.

## Security review

**None.** Only Markdown changes. It adds public data from a signet test run: transaction IDs, addresses, and descriptors with public test keys. It has no private keys, seed words, PINs or `ledger.json` contents. Neither `ledger.json` nor any key file was opened for this.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
