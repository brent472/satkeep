Records Brent's run of `docs/satochip-signet.md` with the real test card on signet (Milestone 3, Part A, step 5). **Docs only.** Every step passed on 19 December 2026, with `satkeep` from main at `8aed795`.

## What changed

- **`docs/satochip-signet.md`:** the Results section: eight transactions, what was seen on screen, and the two wallets' public descriptors.
- **Step 5 marked done** in the card's README, the main README and `docs/savings-segwit-heir.md`. The card's README had two mentions of "step 5" for writing down that the card has no screen. That's step 6, so they're corrected.

## Checked against this PC's signet node

- **Every transaction ID** was looked up whole, and each was found in its block. Every amount and fee matches Brent's notes. Each transaction spends the one before it.
- **Every signature** was verified against its transaction, using keys derived from the wallets' public descriptors. Each payment has two, from the two keys Brent noted: the card with PHONE, or the card with HELPER. HEIR signed nothing.
- **Every Savings address and script** was rebuilt from the same descriptors. Bitcoin Core derives the same addresses.
- **The card's key** is, character for character, the one from 16 December. Brent could only compare it by eye, because his pasted comparison was rejected.
- **The version:** `satkeep-runs` is at `8aed795`, and the tool was built after that pull.

**Not checkable on the chain,** and marked that way: the refusals, the PIN tries left, and what the screens said.

## Part A, step 6 (what the card can't do)

Mostly covered in the card's README, under "Assumptions (step 2)": no screen, signs what the computer sends, and a second key is still needed. **Still missing:**
- the brief accepts this for card version 1 (3.25);
- the helper's rules are meant to limit the damage, and the helper doesn't exist yet (it's proposed as Milestone 4);
- a computer that's been taken over can also read the PIN as it's typed;
- the same goes for the phone, once it takes the computer's place in Part C.

This PR doesn't add them.

## Security review

**None.** The diff is Markdown only. It has no PIN, private key or recovery phrase: the keys in it are public test keys on signet. No key file was opened to make it, and no card or reader was used.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
