Records Brent's signet rerun of the with-a-beneficiary half on the P2WSH shape (brief 3.43; the design note's Section 9, item 1). It ran on 17 December 2026, blocks 335,668–335,686. Docs only.

## Checked on the chain, not taken from the message

Every transaction was read back from a pruned Bitcoin Core 31.1 signet node, from the blocks themselves (`getblock` with full transactions, blocks 335,660–335,689).

- **All seven transaction IDs exist, looked up whole.** The funding and return IDs, read from screenshots, match character for character.
- **Fees, amounts and the new wallet's first address** (`tb1q6v7h…sejapnt`) match.
- **Who signed what** matches Brent's table. It was read from the partial signatures in the run's PSBTs, by key fingerprint.
- **Every address** matches what Bitcoin Core derives from the run's public descriptors: the funding output, R's change, the move's output, and the change of 5, 6 and 7.
- **Scripts:**
  - R and the move spend `sortedmulti`, with witness items 0/71/71/105.
  - 5, 6 and the check-in spend the P2WSH `or_d` script through the 2 of 3, with witness items 0/71/71/135.
  - The heir's spend uses the heir path, with witness items 71/33/0/0/0/135 and `nSequence` 12.
  - These are all as in the design note's Section 3, and the sizes (158, 201, 208, 165, 156 vB) match its regtest measurements.
- **Each spend uses the one before it,** from the funding's output 14 to the heir's spend.
- **The faucet's replaced 0.05555486 BTC** (`0326b2b9…`) never confirmed in those blocks.

### Two differences from the message

- **The check-in is in block 335,673, not 335,674.** So the earliest block for HEIR alone was 335,685, and the heir's spend, in 335,686, was **one block after** the earliest, not in it (as in October).
  - The first refusal, saved in the demo's txid file, is at 2 confirmations, which is consistent with 335,673.
  - The doc uses the chain's numbers.
  - The count of 17 refusals is Brent's; the chain can't show it.
- **The return transaction's block** was left as "check": it's 335,669.

Not checked: the Bitcoin Core version comes from the node on the PC the run used, as it is now.

## Changes

- **`docs/signet-demo.md`:**
  - A new December section is the current result for Savings with a beneficiary: the table with block, fee and link per transaction; who signed; the refusals; what was checked on the node; and the two wallets' public descriptors.
  - October's run stays. Its plain rows (S, 1–3) still stand, and its Taproot rows 4–8 are marked as history.
  - **New note under "Running it again":** wait for the faucet's payment to confirm and check the balance before sending the excess back, since a faucet can change the amount before it confirms.
  - **Also noted under the network-fee assumption:** the heir's spend paid the check-in's fee (331 sats) for 9 vB less, so the fee looks to have been set for the 2-of-3 witness. It overpaid by about 18 sats.
- **The signet half is marked done** in the design note's Section 9 (item 1), `docs/milestone-1-status.md` and the root README. **The Ledger half (steps 8–12) stays "still to do".** `docs/ledger-signet.md` is unchanged.

## Security review

**None.** This changes only Markdown.
- **What it adds:** public data from a signet test run: transaction IDs, signet addresses, and two descriptors with four public test `tpub`s, as the October section already has.
- **What it doesn't add:** private keys, seeds, PINs, wallet files, local paths or node credentials. A scan of the added lines for `tprv`/`xprv`/seed/password/cookie terms found nothing.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
