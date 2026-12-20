# A real Satochip card as DEVICE, on signet

Step-by-step instructions for testing `satkeep-satochip` with your test card, on your Windows PC (Milestone 3, Part A, step 5). **Test bitcoin only.** The card is the test card `2f2817b2`, with fresh test keys for PHONE, HELPER and HEIR and new wallets.

It takes about two hours, mostly waiting for eight confirmations.

**What it checks,** with the card as DEVICE:

- **Savings with no beneficiary:**
  - the card alone is refused;
  - the card plus PHONE pays;
  - one wrong PIN signs nothing;
  - the card plus HELPER pays.
- **Adding a beneficiary:** the card approves the move, with PHONE.
- **Savings with a beneficiary:**
  - the card plus PHONE pays;
  - the card plus HELPER pays;
  - the card approves a check-in, with PHONE.
- **At the end:** what's left goes back to the faucet.

## Results

**Passed on 19 December 2026,** in the afternoon. Every step worked, with the test card `2f2817b2` (applet v0.12-0.5) on the USB reader, `satkeep` from main at `8aed795`, and a pruned Bitcoin Core 31.1 signet node on Windows.

| Step | What | Approved by | Block | Network fee | Transaction |
| --- | --- | --- | --- | --- | --- |
| 4 | Funding, from a public faucet: output 701, 253,047 sats | the faucet | 335,934 | — | [`b71bff56…d1e84`](https://mempool.space/signet/tx/b71bff563554b9ee99ae720a58f02bcb40ee77dc60e25f4589693e29e30d1e84) |
| 5 | The card alone: refused by `broadcast`; nothing sent | card | — | — | — |
| 5 | Savings with no beneficiary pays 1,000 sats to the faucet | card + PHONE | 335,936 | 402 sats (201 vB) | [`dbd356a4…8921a`](https://mempool.space/signet/tx/dbd356a4c60da8b80c89f6045057b592c1af9a3275a8d797483be517daa8921a) |
| 6 | One wrong PIN: refused; nothing signed | — | — | — | — |
| 6 | Savings with no beneficiary pays 1,000 sats to the faucet | card + HELPER | 335,937 | 402 sats (201 vB) | [`80c7e147…93f0a`](https://mempool.space/signet/tx/80c7e147ffd79297259e080895cb120b2fd1dc4fd8d1aa30ce1d92e2aa393f0a) |
| 8 | The move to the wallet with HEIR: everything, 249,927 sats, in one payment | card + PHONE | 335,939 | 316 sats (158 vB) | [`4195e29f…038a0`](https://mempool.space/signet/tx/4195e29fdae91713daf9ff736b47b9681b690fb8d46f4f9eb5bfd5d7e35038a0) |
| 9 | The wallet with HEIR pays 1,000 sats to the faucet | card + PHONE | 335,941 | 417 sats (209 vB) | [`38ba2ae4…8bb4d`](https://mempool.space/signet/tx/38ba2ae47997884426fb69b9639f98b7d304d7db18041241d5ee884ad1a8bb4d) |
| 10 | The wallet with HEIR pays 1,000 sats to the faucet | card + HELPER | 335,944 | 417 sats (209 vB) | [`64ed6db5…90387`](https://mempool.space/signet/tx/64ed6db51691333afe9898010673bd8d84b20c504d9f0d4d9e403ec2ed590387) |
| 11 | The check-in: everything, 246,762 sats, to a new address in the same wallet | card + PHONE | 335,946 | 331 sats (166 vB) | [`d03055c9…27715`](https://mempool.space/signet/tx/d03055c9fe948fa2bad982b556748a2e75f0926dd94b21e884030e74b7d27715) |
| 12 | The rest, 246,431 sats, back to the faucet | card + PHONE | 335,949 | 331 sats (166 vB) | [`03664b9b…ce4c0`](https://mempool.space/signet/tx/03664b9b3a57533a85a569bc37ceefbd4f1bb5a85b011b1bf47f05c3b79ce4c0) |

**Checked on the signet node.** Each transaction was found in its block by its whole ID, and each spends the one before it.
- **Who signed:** every signature was checked against the keys derived from the two descriptors below. Each payment has two valid signatures, from the two keys in the table. The card's is DEVICE's, `3322bf35`; PHONE is `ed796112` and HELPER is `054b7b33`. HEIR (`401a92d0`) signed nothing.
- **The card's key** in both wallets is, character for character, the one the card gave on 16 December.
- **The addresses** are the ones Bitcoin Core derives from the same descriptors:
  - the funding pays the first wallet's receive address 0;
  - the move pays the new wallet's receive address 0, `tb1qwjs5ejeesx5g4jcclatdumgtywty6qh60gz7s2eu62kx4epzd4ysw9664x`;
  - every payment's change, and the check-in, goes to the next change address of the wallet it came from.
- **The scripts:** steps 5, 6 and 8 spend plain Savings' 105-byte script. Steps 9 to 12 spend the 135-byte P2WSH `or_d` script through its 2 of 3: their witness items are 0, two signatures and the script, as in the design note ([`savings-segwit-heir.md`](savings-segwit-heir.md), Section 3).
- **The card's signatures are 71 or 72 bytes,** because it doesn't pick shorter ones. So steps 9 and 10 are 209 vB and steps 11 and 12 are 166 vB, a byte more than with key files.
- **Steps 5, 6, 9, 10 and 12 pay the faucet's own address** (`tb1p4tp4…sdent4`), the funding's output 0.

**Seen on screen.** These are from Brent's screenshots and notes, and can't be checked on the chain:
- **Before the run:** the probe showed card `2f2817b2` with 5 PIN tries left. The authenticity check was skipped.
- **Step 5,** with only the card's signature: `error: not enough keys have approved this payment`.
- **Step 6,** the one deliberate wrong PIN: `error: wrong PIN; nothing was signed. 4 tries left before the card blocks its PIN for good.` The right PIN then added the signature.
- **Step 8:** "Move to approve" showed HEIR's key (`401a92d0`), the 12-block delay, and the address from step 7.
- **After step 11,** `balance` showed one coin, 0.00246762 BTC, with "heir path opens in 12 blocks". That's what it says before the check-in's first confirmation; with one, it says 11.

**What differed:** in step 1, the long line that compares the card's key was pasted twice onto one line, and PowerShell rejected it. Brent compared the key by eye instead. The check above confirms it.

**Blocks can be slow.** By their own timestamps, blocks 335,934, 335,937 and 335,941 each came 30 minutes after the one before.

**The two wallets.** Public descriptors only, test keys on signet, so anyone can check the addresses. The keys are PHONE, DEVICE (the card), HELPER and HEIR, in that order.

Savings with no beneficiary (birthday 335,933):

```
wsh(sortedmulti(2,[ed796112/87'/1'/0']tpubDCaPHmeCu9NY738PKhCcXjygTtZvA53d9uWzJPm5goMUtEqzJj1R1w2GkUEYsGUPkEivsQ8Vb7eiEGoi9dCN8cmoMpDxJMQsMtt1abYtCow/<0;1>/*,[3322bf35/87'/1'/0']tpubDDPAtESnAS7Gc5HpKGuW8arhoui7Lh9fbTjqUoaBYuc3kuAftoy2trp9u8wyvexkwd2ntJxv5AFzzJCy2rPNkhc6tQ6rv83Yn2TowNjm2qt/<0;1>/*,[054b7b33/87'/1'/0']tpubDChi9TjxMdTgvAxU9PesnivCNL7yL5Zp2KFKX69L9nh96DUsBgzRZT5pziLSpT7D2uqfSnwFZyt4YULa5m6AJUvMXuSG5WPdqWmBG4TnvUb/<0;1>/*))#e0wsyadv
```

Savings with a beneficiary (birthday 335,937), in P2WSH:

```
wsh(or_d(multi(2,[ed796112/87'/1'/0']tpubDCaPHmeCu9NY738PKhCcXjygTtZvA53d9uWzJPm5goMUtEqzJj1R1w2GkUEYsGUPkEivsQ8Vb7eiEGoi9dCN8cmoMpDxJMQsMtt1abYtCow/<0;1>/*,[3322bf35/87'/1'/0']tpubDDPAtESnAS7Gc5HpKGuW8arhoui7Lh9fbTjqUoaBYuc3kuAftoy2trp9u8wyvexkwd2ntJxv5AFzzJCy2rPNkhc6tQ6rv83Yn2TowNjm2qt/<0;1>/*,[054b7b33/87'/1'/0']tpubDChi9TjxMdTgvAxU9PesnivCNL7yL5Zp2KFKX69L9nh96DUsBgzRZT5pziLSpT7D2uqfSnwFZyt4YULa5m6AJUvMXuSG5WPdqWmBG4TnvUb/<0;1>/*),and_v(v:pkh([401a92d0/87'/1'/0']tpubDDNEXRqd6gtzaa9QnCm24S4Yfa4uC7nqiMKoPCTRAoVLcdpKkubMqb1z1yRQax4hptv5Mp1XkFJTgtaHARReQkyaZwm1SBTJHrt6mcaYPdK/<0;1>/*),older(12))))#jdhun4yv
```

## Three rules

**1. Only the test card goes near the reader.** Put your other two cards away, in another room or a drawer, before you plug the reader in. Satkeep uses whichever Satochip it finds, and typing the test PIN on one of your own cards would use up one of *its* tries.

**2. Five wrong PINs in a row lock the card for good.** Nothing can unlock it.
- This guide has **one** deliberate wrong PIN, in step 6. Never type another on purpose.
- The right PIN gives the tries back. If you mistype, the tool says how many are left. Run the same command again and type the right PIN slowly.
- **Stop if the tool ever says 3 tries left or fewer,** or if you aren't sure of the PIN. Tell me before typing anything more.

**3. The PIN goes in one place only:** the prompt `Card PIN (not shown):`. Nothing appears as you type, not even dots. That's normal.
- **`Approve? (y/N)` comes first, and that one does show what you type.** Answer it with `y` and Enter, and wait for the PIN prompt.
- Don't write the PIN in a command, a file, a message or a screenshot. If it ever shows on the screen, don't send that screenshot. Just tell me it happened.

**Paste one command at a time, on an empty prompt, and press Enter after each.** Wait for it to finish before pasting the next. With the card this matters more than before: if you paste several at once, the next command can land in the PIN prompt. So every command below is in its own box.

## Before you start

1. **Put your other two cards away** (rule 1).
2. **Start the signet node** in its own PowerShell window, and leave it running:
   ```powershell
   & "C:\Program Files\Bitcoin\daemon\bitcoind.exe" -signet -prune=550
   ```
   If it says another copy is already running, that's fine: use that one. Then, in a second window, which you'll use for everything else, check it has caught up:
   ```powershell
   & "C:\Program Files\Bitcoin\daemon\bitcoin-cli.exe" -signet getblockchaininfo
   ```
   It must show `"initialblockdownload": false`.
3. **Use your separate clone, not `twofold`.** I work in `twofold` and switch branches there, which could change the tool in the middle of your run. Your last run used `satkeep-runs`:
   ```powershell
   cd C:\Users\Brent\Documents\satkeep-runs
   ```
   If that folder doesn't exist, make it first, then run the `cd` above:
   ```powershell
   git clone https://github.com/brent472/satkeep.git C:\Users\Brent\Documents\satkeep-runs
   ```
4. **Bring it up to date.** Your last run's build can't sign for a beneficiary with the card, so don't skip this:
   ```powershell
   git switch main
   ```
   ```powershell
   git pull
   ```
   ```powershell
   git log -1 --oneline
   ```
   Note the 7 characters it starts with: that's the version you're testing.
5. **Build the tool:**
   ```powershell
   cargo build -p satkeep-cli
   ```
   ```powershell
   $sk = ".\target\debug\satkeep.exe"
   ```
6. **Choose this run's folder.** Everything from this run goes in it: keys, wallets and payments.
   ```powershell
   $run = "$env:USERPROFILE\.satkeep\signet-card"
   ```
   ```powershell
   Test-Path $run
   ```
   - **`False`:** go on.
   - **`True`:** an earlier card run is there. Move it aside by renaming it. Nothing is deleted:
     ```powershell
     Rename-Item $run "signet-card-$(Get-Date -Format yyyyMMdd-HHmm)"
     ```
     If that run still held test coins, they're still in the renamed folder.
7. **Connect the reader,** with nothing else using it: close Satochip-Utils. Put the test card on it, and leave it there for the whole run.
8. **Check it's the test card, before any PIN.** This uses the probe from step 1, with the Python set up for it in `twofold`:
   ```powershell
   & "C:\Users\Brent\Documents\twofold\crates\satkeep-satochip\probe\.venv\Scripts\python.exe" .\crates\satkeep-satochip\probe\satochip_probe.py status
   ```
   - It must say **`Card 2f2817b2`** and **`PIN tries left: 5`**.
   - It then asks for a PIN, for a check you don't need here. **Just press Enter,** and it says `Authenticity: SKIPPED`.
   - **Any other card ID:** take that card off the reader and stop.
   - **Fewer than 5 tries:** stop and tell me.

**If you close the window partway,** open a new one and run these three again. The wallets are all still there:

```powershell
cd C:\Users\Brent\Documents\satkeep-runs
```
```powershell
$sk = ".\target\debug\satkeep.exe"
```
```powershell
$run = "$env:USERPROFILE\.satkeep\signet-card"
```

- **If step 3 hadn't finished,** the new keys' public halves are lost with the window. Move the folder aside (6, above) and start again from step 1.
- **From step 5 on,** set the faucet's address again: it's the first command of that step.
- **Step 7** has its own way to get HEIR's key back.

## A. Savings with no beneficiary

1. **The card's key, DEVICE.** Type the test PIN at the prompt:
   ```powershell
   $device = (& $sk --network signet card-key | Where-Object { $_ -like "  *" }).Trim()
   ```
   ```powershell
   $device
   ```
   It must be exactly the key your test card gave on 16 December:
   ```text
   [3322bf35/87'/1'/0']tpubDDPAtESnAS7Gc5HpKGuW8arhoui7Lh9fbTjqUoaBYuc3kuAftoy2trp9u8wyvexkwd2ntJxv5AFzzJCy2rPNkhc6tQ6rv83Yn2TowNjm2qt/<0;1>/*
   ```
   This compares the two for you, and must say `True`:
   ```powershell
   $device -ceq "[3322bf35/87'/1'/0']tpubDDPAtESnAS7Gc5HpKGuW8arhoui7Lh9fbTjqUoaBYuc3kuAftoy2trp9u8wyvexkwd2ntJxv5AFzzJCy2rPNkhc6tQ6rv83Yn2TowNjm2qt/<0;1>/*"
   ```
   If it says `False`, stop and tell me.
2. **Three fresh test keys:** PHONE, HELPER and HEIR. The last command keeps a copy of HEIR's public key, for step 7.
   ```powershell
   $phone = (& $sk keygen --out "$run\keys\phone.key" | Where-Object { $_ -like "  *" }).Trim()
   ```
   ```powershell
   $helper = (& $sk keygen --out "$run\keys\helper.key" | Where-Object { $_ -like "  *" }).Trim()
   ```
   ```powershell
   $heir = (& $sk keygen --out "$run\keys\heir.key" | Where-Object { $_ -like "  *" }).Trim()
   ```
   ```powershell
   Set-Content "$run\heir-public.txt" $heir
   ```
   ```powershell
   $phone; $helper; $heir
   ```
   That prints three different public keys, each starting `[` and ending `/<0;1>/*`.
3. **Create the wallet:**
   ```powershell
   & $sk --network signet --wallet-dir "$run\savings" create --phone $phone --device $device --helper $helper --min-heir-delay 10
   ```
   It says "Created a Savings wallet on signet", and that no key can approve alone, ever.
4. **Fund it.** Get an address:
   ```powershell
   & $sk --wallet-dir "$run\savings" address
   ```
   Send it **at least 0.0002 signet BTC** (20,000 sats) from a signet faucet. More is fine: step 12 sends back what's left.

   **Wait for the faucet's payment to confirm before relying on its amount.** A faucet can replace its payment with a different amount until then; yours did, five times, on 18 December. Run this every few minutes:
   ```powershell
   & $sk --wallet-dir "$run\savings" balance
   ```
   Go on once the coin shows **1 confirmation** and there's no "Waiting for confirmation" line. **From here on, "wait for a confirmation" means this:** run `balance` until it says so.
5. **The card alone is refused, then the card plus PHONE pays** 1,000 sats to the faucet's return address.

   Set the address, and prepare the payment:
   ```powershell
   $faucet = "tb1p4tp4l6glyr2gs94neqcpr5gha7344nfyznfkc8szkreflscsdkgqsdent4"
   ```
   ```powershell
   & $sk --wallet-dir "$run\savings" send --to $faucet --amount 0.00001 --out "$run\1-card-phone.psbt"
   ```
   Approve with the card: check the amount and address, answer `y`, then type the PIN.
   ```powershell
   & $sk --wallet-dir "$run\savings" sign --psbt "$run\1-card-phone.psbt" --card
   ```
   It says "Added 1 signature". Now try to send it with the card's approval alone:
   ```powershell
   & $sk --wallet-dir "$run\savings" broadcast --psbt "$run\1-card-phone.psbt"
   ```
   **It must refuse,** with "not enough keys have approved this payment". **Take a screenshot.** If it prints a transaction ID instead, stop and tell me.

   Then PHONE approves (answer `y`), and it's sent:
   ```powershell
   & $sk --wallet-dir "$run\savings" sign --psbt "$run\1-card-phone.psbt" --key-file "$run\keys\phone.key"
   ```
   ```powershell
   & $sk --wallet-dir "$run\savings" broadcast --psbt "$run\1-card-phone.psbt"
   ```
   **Copy the transaction ID,** and wait for a confirmation.
6. **One wrong PIN, then the card plus HELPER pays.** Prepare the payment:
   ```powershell
   & $sk --wallet-dir "$run\savings" send --to $faucet --amount 0.00001 --out "$run\2-card-helper.psbt"
   ```
   **The one deliberate wrong PIN.** If you've already mistyped the PIN since step 1, you've seen this: skip it, and go straight to the right PIN below.

   Answer `y`, then type something **4 to 16 characters long that isn't your PIN:**
   ```powershell
   & $sk --wallet-dir "$run\savings" sign --psbt "$run\2-card-helper.psbt" --card
   ```
   It must say "wrong PIN; nothing was signed. **4 tries left** before the card blocks its PIN for good." **Take a screenshot.** If it says any other number, stop and tell me.

   **Now the right PIN, straight away,** which gives the try back. It's the same command:
   ```powershell
   & $sk --wallet-dir "$run\savings" sign --psbt "$run\2-card-helper.psbt" --card
   ```
   It says "Added 1 signature". Then HELPER approves (answer `y`), and it's sent:
   ```powershell
   & $sk --wallet-dir "$run\savings" sign --psbt "$run\2-card-helper.psbt" --key-file "$run\keys\helper.key"
   ```
   ```powershell
   & $sk --wallet-dir "$run\savings" broadcast --psbt "$run\2-card-helper.psbt"
   ```
   **Copy the transaction ID,** and wait for a confirmation.

## B. Adding a beneficiary

7. **Prepare the move** to a new wallet with HEIR. It uses short test delays: the heir path opens after 12 blocks, and check-ins come every 6.

   Only if you closed the window since step 2, get HEIR's public key back first:
   ```powershell
   $heir = Get-Content "$run\heir-public.txt"
   ```
   Then:
   ```powershell
   & $sk --wallet-dir "$run\savings" add-heir --heir $heir --heir-delay 12 --checkin-interval 6 --checkin-margin 3 --refresh-window 2 --new-wallet-dir "$run\savings-heir" --out "$run\3-move.psbt"
   ```
   - Note the address it prints as "the new wallet's first address".
   - If it refuses the network fee as too high, stop and send me a screenshot: don't add `--allow-high-fee`.
8. **Approve the move with the card and PHONE.** With the card first:
   ```powershell
   & $sk --wallet-dir "$run\savings" sign --psbt "$run\3-move.psbt" --card
   ```
   The tool shows "Move to approve", with HEIR's key and the heir delay. The address must be the one you noted in step 7. **The card has no screen, so this is the only place to check it.** Answer `y`, then type the PIN.

   Then PHONE (answer `y`), and it's sent:
   ```powershell
   & $sk --wallet-dir "$run\savings" sign --psbt "$run\3-move.psbt" --key-file "$run\keys\phone.key"
   ```
   ```powershell
   & $sk --wallet-dir "$run\savings" broadcast --psbt "$run\3-move.psbt"
   ```
   **Copy the transaction ID.** From here on, every command uses the new wallet, `savings-heir`. Wait for a confirmation there:
   ```powershell
   & $sk --wallet-dir "$run\savings-heir" balance
   ```

## C. Savings with a beneficiary

`balance` now also says how many blocks are left until the heir path opens. **If it says "CHECK-IN DUE" or "OVERDUE", carry on.** The delays are short on purpose, and the HEIR key is your own test key.

9. **The card plus PHONE pays 1,000 sats:**
   ```powershell
   & $sk --wallet-dir "$run\savings-heir" send --to $faucet --amount 0.00001 --out "$run\4-card-phone.psbt"
   ```
   Answer `y`, then type the PIN:
   ```powershell
   & $sk --wallet-dir "$run\savings-heir" sign --psbt "$run\4-card-phone.psbt" --card
   ```
   Then PHONE (answer `y`), and it's sent:
   ```powershell
   & $sk --wallet-dir "$run\savings-heir" sign --psbt "$run\4-card-phone.psbt" --key-file "$run\keys\phone.key"
   ```
   ```powershell
   & $sk --wallet-dir "$run\savings-heir" broadcast --psbt "$run\4-card-phone.psbt"
   ```
   **Copy the transaction ID,** and wait for a confirmation:
   ```powershell
   & $sk --wallet-dir "$run\savings-heir" balance
   ```
10. **The card plus HELPER pays 1,000 sats:**
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" send --to $faucet --amount 0.00001 --out "$run\5-card-helper.psbt"
    ```
    Answer `y`, then type the PIN:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" sign --psbt "$run\5-card-helper.psbt" --card
    ```
    Then HELPER (answer `y`), and it's sent:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" sign --psbt "$run\5-card-helper.psbt" --key-file "$run\keys\helper.key"
    ```
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" broadcast --psbt "$run\5-card-helper.psbt"
    ```
    **Copy the transaction ID,** and wait for a confirmation:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" balance
    ```
11. **A check-in with the card.** It moves everything to one new address in the same wallet, which restarts the heir delay:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" checkin --out "$run\6-checkin.psbt"
    ```
    Approve with the card. The tool shows "Check-in to approve", and the money goes back to Savings. Answer `y`, then type the PIN:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" sign --psbt "$run\6-checkin.psbt" --card
    ```
    Then PHONE (answer `y`), and it's sent:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" sign --psbt "$run\6-checkin.psbt" --key-file "$run\keys\phone.key"
    ```
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" broadcast --psbt "$run\6-checkin.psbt"
    ```
    **Copy the transaction ID,** and wait for a confirmation. `balance` then shows one coin, with its heir delay counting from the start again:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" balance
    ```
12. **Send what's left back to the faucet,** with the card and PHONE:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" send --to $faucet --all --out "$run\7-return.psbt"
    ```
    Answer `y`, then type the PIN:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" sign --psbt "$run\7-return.psbt" --card
    ```
    Then PHONE (answer `y`), and it's sent:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" sign --psbt "$run\7-return.psbt" --key-file "$run\keys\phone.key"
    ```
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" broadcast --psbt "$run\7-return.psbt"
    ```
    **Copy the transaction ID.** Once it confirms, `balance` shows a total of 0:
    ```powershell
    & $sk --wallet-dir "$run\savings-heir" balance
    ```
13. **Put the test card away,** apart from your other two.

## Send me

**Transaction IDs and screenshots only:**
- **The seven transaction IDs:** steps 5, 6, 8, 9, 10, 11 and 12. Copy them as text, so nothing is misread. I'll find the funding from them.
- **Screenshots:**
  - the probe's card ID (before you start, 8);
  - the card alone refused (step 5);
  - the wrong PIN (step 6);
  - the version you built (before you start, 4);
  - anything that differed from what's written here.

**Check each screenshot before sending it: the PIN must not be in it.** Never send the PIN, in any form, or anything from the `.key` files.

I'll check every transaction, script and signature on your PC's signet node, and write the results here.

## Notes

- **"no card reader found" or "no Satochip found":** plug the reader in, or put the test card on it again.
- **"the card reader is in use by another program":** close Satochip-Utils, then try again.
- **"a card PIN is 4 to 16 characters; nothing was sent to the card":** the PIN was too short or too long, and no try was used. Run the command again.
- **"is it the right card?":** the card on the reader isn't this wallet's DEVICE. Take it off and stop. The PIN was typed on that card, so tell me.
- **"not approved; nothing was signed":** something other than `y` was typed at `Approve? (y/N)`. Run the command again. If what you typed was the PIN, it's on the screen: don't send that screenshot.
- **"it must not already exist":** that payment was already prepared. Go on to its `sign` command.
- **A payment that doesn't confirm for a while** is normal on signet. On 18 December no block came for 29 minutes.
- **Nothing here touches real bitcoin.** Satkeep refuses mainnet, and asks the card only for keys on the test path, `m/87'/1'/0'`.
