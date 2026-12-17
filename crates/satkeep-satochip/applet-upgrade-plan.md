# Upgrading the test card's applet to v0.16-0.2: the plan

**Status: stopped for Brent's cards, on 16 December 2026, at gate 0.** Satochip answered that its production cards are locked (below), so none of Brent's cards can take a new applet from its owner. **Gates 1 to 4 are never run on them, and the default key is never tried on any of them**: not on the test card `2f2817b2`, and not on Brent's other two cards. Nothing was ever run on a card for this plan.

The plan stays here as a record, and for Satochip's **DIY cards**, which Satochip says come unlocked for development. Using one would be a new decision, with a card bought for it; it doesn't change anything for Brent's cards.

(It was approved by Brent on 13 December 2026, for the test card only, with gate 4 needing his approval again.)

**Why:** Brent's cards run applet v0.12-0.5, which has no Schnorr signing. So they can't sign Savings with a beneficiary, the Taproot shape (README, "Conclusion"). Satochip's latest applet, v0.16-0.2, has untweaked Schnorr. Upgrading the **test card** would show whether the Taproot shape works with a Satochip at all. It wouldn't make Brent's other cards, or shop cards, able to do it.

## What it would take

A Java Card applet can't be updated in place. The old one is **deleted** and the new one **loaded**, through the card's GlobalPlatform card manager. That needs the card manager's keys.

- **Satochip's own install instructions** (SatochipApplet README, "Installing on a card") need a card that still has GlobalPlatform's **default test key**, `404142434445464748494A4B4C4D4E4F`, or the Keycard development key.
- **Satochip can also "lock" a card,** replacing those keys with random ones nobody knows. After that, "nobody — including you, the card owner — can delete, update or reinstall the applet". **Shop cards may well be locked.** Whether Brent's are is the first thing to find out.
- **A wrong key is dangerous.** GlobalPlatformPro's wiki: "Too many tries (usually 3 or 10) with incorrect keys can irreversibly lock (brick) your card!" So this plan tries **one** key, **once**, and only after the checks that can't hurt the card.

## Tools and exact versions

| What | Version | Released | File | SHA-256 |
| --- | --- | --- | --- | --- |
| [GlobalPlatformPro](https://github.com/martinpaljak/GlobalPlatformPro/releases/tag/v26.06.04) (`gp`), the standard open-source tool for loading Java Card applets. LGPL-3.0. Satochip's README points to it. | v26.06.04 | 4 June 2026 | `gp.jar`, 15,577,086 bytes | `38b464deabb20f48ba4fa1379354e41e913f635a537c9ea5cd2b1e919e0f908c` |
| [Satochip applet](https://github.com/Toporin/SatochipApplet/releases/tag/v0.16-0.2), built by Satochip. AGPL-3.0. | v0.16-0.2 | 24 November 2026 | `satochip-v0.16-0.2.cap`, 99,166 bytes | `4a3d2ef537eebed8aaadc31c2fdaeef9fd42db0e08b65c4355940d0dba715a40` |
| Java, to run `gp.jar` | already installed: Eclipse Adoptium JDK 25.0.5 | | | |
| The probe (`probe/`) | as in #42, with pysatochip 0.18.10, which supports applet v0.16 | | | |

- **The hashes are GitHub's,** listed in each release's metadata. Brent checks them with `Get-FileHash` after downloading, before anything runs.
- **Both are at least 14 days old.**
- GlobalPlatformPro marks all its releases "pre-release". v26.06.04 is its newest.
- Satochip marks v0.16-0.2 a pre-release too, and v0.16-0.1 came after a security code review of the applet.

## What gets erased

Deleting the v0.12 applet erases **everything the applet holds**, for good:
- **The seed, and with it DEVICE's key.** `02fafef8…c6cdfe` will never come back. The upgraded card gets a new seed and a new DEVICE key.
- **The PIN, the PUK, the label, the settings.**
- **The authenticity certificate.** Satochip writes it into the applet when it personalises the card at the factory, so a reinstalled applet has none. **The upgraded test card will fail the authenticity check from then on** ("the card has not been personalized"), and only Satochip could restore it.

**What stays:** the card itself, its card manager and keys, and its serial number. So the probe still calls it `2f2817b2`.

**If the load fails after the delete,** for example because the chip lacks something v0.16 needs, the card has no Satochip applet. With the default keys still working, v0.12 can be put back from Satochip's v0.12 release (`SatoChip-0.12-05.cap`, which has no published hash; we'd record our own). It would still have no certificate.

## The gates, in order

Each gate stops the whole plan if it fails. Gates 0 to 2 can't change or harm the card.

### Gate 0: ask Satochip (no risk)

Brent asks Satochip, from his own email, three questions:
1. Do Satochip's v0.12-0.5 shop cards keep GlobalPlatform's default test keys, or are they locked?
2. Is there a supported way to move such a card to v0.16?
3. Can new shop cards come with v0.16, and with the seed made on the card? This is the seed question from the README.

**If Satochip says the cards are locked: stop.** Nothing is tried on the card.

#### Satochip's answer (16 December 2026): locked, so the plan stopped here

These are **Satochip's statements**, from its reply to Brent. They haven't been checked on a card, and the plan doesn't try to.
1. **Production cards are locked.** Satochip manages their GlobalPlatform keys, so the owner can't delete, replace or update the applet. **Satochip's DIY cards come unlocked**, for development.
2. **There's no way for an owner to move a shop card to v0.16.** v0.16 is still a pre-release; **shop cards with it are planned for early 2027.**
3. **No seed made on the card,** in any version. v0.16 adds `INS_GET_RANDOM` (`0x30`), random bytes from the card's own generator, which the host could use.

Satochip also confirmed how v0.16 signs a Taproot script path, which is in the README ("Satochip's answers").

**So this plan stops at gate 0 for all of Brent's cards.** Gates 1 to 4 below are kept as written, for the record, and are not run.

### Gate 1: the right card, and only it (no risk)

- **Only the test card on the reader:** the other two cards are put away, out of reach of the reader.
- **Only one reader connected.**
- The probe's `status` must say `Card 2f2817b2`, applet v0.12-0.5. (On the set-up card it asks for the PIN; press Enter to skip the authenticity check.)
- **Anything else: stop.**

### Gate 2: what the chip is (no risk, no keys)

```powershell
java -jar gp.jar --info
```

- `--info` reads the card's public data **without authenticating:**
  - its CPLC, which names the chip (for example NXP JCOP3 J3H145 or JCOP4 J3R180, the two Satochip lists as tested);
  - the key information template, which gives the version of each key set.
- It uses no key and can't count against the card. Brent sends the output.
- **Stop if** the chip isn't one Satochip lists (JCOP3 J3H145, JCOP4 J3R180) or clearly lacks what v0.16 needs. That's Java Card 3.0.5's `ALG_EC_SVDP_DH_PLAIN_XY`, SHA-512 and an RSA engine.
- The key set's version is a hint, not proof: unlocked NXP cards often show the factory key set. **We read it together before gate 3.**

### Gate 3: one try with the default key (read-only, one attempt ever)

```powershell
java -jar gp.jar --key 404142434445464748494A4B4C4D4E4F --list
```

- **`--list` only reads** the card's applets. It changes nothing.
- **It authenticates with the default key,** which is the risky part. A wrong key counts against the card's limit.
  - GlobalPlatformPro checks the card's own answer (its cryptogram) **before** sending the step that counts on most cards (EXTERNAL AUTHENTICATE). If the key is wrong, it stops there, with an error about an invalid card cryptogram.
  - We don't know whether Brent's chip also counts the first step, so we treat this as **the one attempt this card will ever get.**
- **If it fails, for any reason:** stop for good. No other key, no second try. The card stays a working v0.12 test card.
- **If it works,** it lists the Satochip package (AID `5361746F43686970`) and instance. Brent sends the output, and we stop to confirm before gate 4.

### Gate 4: delete and install (destructive; Brent approves again first)

Satochip's own steps (SatochipApplet README, "Install the CAP file with GlobalPlatformPro"), with the default key given explicitly, and only the Satochip instance. Satochip's README also creates a second applet, an NDEF tag that opens a web link when the card is tapped. Satkeep doesn't need it, so it's left out.

```powershell
java -jar gp.jar --key 404142434445464748494A4B4C4D4E4F --delete 5361746F43686970 -f
java -jar gp.jar --key 404142434445464748494A4B4C4D4E4F --load satochip-v0.16-0.2.cap
java -jar gp.jar --key 404142434445464748494A4B4C4D4E4F --package 5361746F43686970 --applet 5361746F4368697000 --create 5361746F4368697000
java -jar gp.jar --key 404142434445464748494A4B4C4D4E4F --list
```

The keys are **not** changed: nothing here uses `--lock`.

## How we'd confirm it worked

1. **`gp --list`** shows the package `5361746F43686970` with its v0.16 version and the instance `5361746F4368697000` as SELECTABLE.
2. **The probe's `status`:**
   - `Card 2f2817b2`, applet **v0.16-0.2**, not set up, not seeded;
   - feature policies Schnorr and Nostr **enabled** (v0.16 reports them);
   - "Untweaked Schnorr … expected: yes";
   - authenticity **fails, as expected:** no certificate after a reinstall.
3. **The probe's `test`,** on the now-fresh card with a new test PIN:
   - **PIN rules as before:** 5 tries, one wrong PIN leaves 4, the right one restores 5.
   - **ECDSA valid.**
   - **Untweaked Schnorr valid,** with the staged key equal to DEVICE's own. That's the Taproot script-path signature.
   - **Tweaked Schnorr valid,** matching BIP341.
   - **The mainnet path derives,** as before.
4. **The README** records the results. If untweaked Schnorr is valid, the upgraded test card can go on to Part A's Taproot signing on signet. It would still be the only card that can.

## What this doesn't settle

- **Brent's other two cards** stay on v0.12, and so may every v0.12 card in a shop. For the product, Satkeep needs cards that **ship** with v0.14-0.2 or later. Satochip's answer to gate 0, question 3: shop cards with v0.16 are planned for early 2027. Meanwhile brief 3.43 moved Savings with a beneficiary to P2WSH, which v0.12 cards can sign with ECDSA.
- **An upgraded card can't prove it's genuine.** It has no Satochip certificate, so it's fine for a test card, but not for a customer's card.
- **Load-time security:** whoever has a card's GlobalPlatform keys can replace its applet. A shop card that's still unlocked could be given a bad applet before it reaches a customer. That's for the outside review, and a reason Satochip may lock its cards.
