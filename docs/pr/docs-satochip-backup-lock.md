How a Satochip card could lock the phone key's backup: the options, and the one going to the outside reviewer (Milestone 3, Part B, step 1). **Docs only.** No code, and nothing was sent to any card.

## What changed

`docs/phone-key-backup.md`, Section 3.3. What was there stays, as the goal for a card we'd design. A new part, **Card version 1, on a Satochip**, measures six options against Section 3.1 and ends with a comparison table, a recommendation, questions for the outside reviewer and for Satochip, and tests to run later.

## The short version

- **Works on today's locked cards:** a key derived at its own hardened path (option 1). The card's answer repeats, comes only after the PIN, and locks for good after five wrong tries, which TAPSIGNER doesn't do. Putting the wallet id into the path means an app needs the backup file too. Its main weakness: a copy of the card's seed, with the cloud backup, is 2 of 3.
- **Doesn't work:** signatures as a key (v0.16's Schnorr never repeats; whether the chip's ECDSA does is unconfirmed) and the applet's ECDH or 2FA commands.
- **Best, but only on new cards:** a small command like FIDO's `hmac-secret`, or a FIDO2 applet beside Satochip.
- **Recommendation:** stay with option 6 now, where another key locks the backup. Put option 1 to the outside reviewer for today's cards. Ask Satochip for option 5 now, before the v0.16 shop cards are made.

**Brent's choice (19 December 2026):** option 1 goes to the outside reviewer, for today's cards. The section now says so, and lists six questions for the reviewer. No code until they've checked it; option 6 stays in force until then. The brief and the milestone aren't changed here.

## How it was checked

- **The applet's source,** at tags `v0.12` (the test card's version) and `v0.16-0.2`. Each claim names the instruction and the method. SeedKeeper was read at `v0.2-0.1`.
- **The chain code repeats on the real card:** the `tpub` recorded on 16 December and the one in the 19 December signet run are identical, and a `tpub` includes the chain code. No new card run was needed.
- **Test A's commands** were run on a throwaway regtest node, with a test key file in place of the card. Its result on the card isn't known.
- **Marked unconfirmed in the text:** whether the card's ECDSA repeats, iPhone NFC with our card, whether two applets fit on one card, and the roundabout 2FA route.

## Security review

**None** in the diff: it's Markdown only, with no PIN, key or recovery phrase. The design risks it describes are the subject of the PR. Two matter before any code: how a real card's seed is made, and checking the card's identity when the backup is made, so a fake card can't hand over a secret that its maker knows.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
