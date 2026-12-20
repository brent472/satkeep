Writes down what the Satochip card can't do, for the outside review (Milestone 3, Part A, step 6). **Docs only.**

## What changed

`crates/satkeep-satochip/README.md` has a new section in its assumptions, **What the card can't do**. Two earlier mentions of the missing screen now point to it. It covers:

- **What the card can't do:** show a payment or an address, check what it signs, ask about each payment, take a signature back, or hide the PIN from the device it's typed on.
- **What that puts at risk,** by which device has been taken over.
- **What limits it,** what's accepted so far, and three questions for the outside review.

## One thing to read closely

`docs/milestone-3.md` says the helper's rules limit the damage. **For payments approved by PHONE and the card, they don't:** those two keys are already 2 of 3, so the helper is never asked. Once the card works by tapping it to the phone (Part C), a phone that's been taken over holds PHONE and can get the card's signature from one tap. That's enough to move all of Savings.

Brief 3.27 says a compromised phone exposes at most the Face ID limit a day, which doesn't hold in that case. This PR states the gap and asks the outside review about it. It changes no rule, and it doesn't edit the brief or the milestone, which are in the private repo.

## Checked

- **The PIN and signing claims** were read in the applet's source at tag `v0.12` (applet version 0.12-0.5, the test card's): `SignTransactionHash` checks only that the PIN was entered and, if it's on, the 2FA code. `select`, `deselect` and a reset clear the PIN. None of this was tried on the card.
- **`satkeep` resets the card when it's done:** the `pcsc` crate (2.9.0) does that when the connection is dropped.
- **The helper and card version 1 claims** were read in the brief (3.25, 3.26, 3.27) and in `docs/milestone-3.md`.

No tests were run, since no code changed.

## Security review

**None** in the diff: it's Markdown only, with no PIN, key or recovery phrase. The design risk above is the subject of the PR, not something it adds.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
