# A real Ledger as DEVICE, on signet

Step-by-step instructions for testing `satkeep-ledger` (step 1, approving Savings payments) with a real Ledger, on your Windows PC. **Test bitcoin only.** The Ledger runs the **Bitcoin Test** app, which can't sign for real bitcoin.

The Ledger gets a new key on the test path, and the wallets here are new: nothing from the earlier signet run is used or changed. It takes about an hour, mostly waiting for confirmations.

**What it checks,** with your Ledger as DEVICE and fresh test keys for PHONE, HELPER and HEIR:

- **Savings with no beneficiary:**
  - the Ledger shows and gives its key, and registers the wallet;
  - the Ledger plus PHONE pays;
  - the Ledger alone is refused.
- **Adding a beneficiary:**
  - the Ledger approves the move;
  - it registers the new wallet;
  - the Ledger plus HELPER pays.
- **At the end:** what's left goes back to the faucet.

Run everything in one Windows PowerShell window, from `C:\Users\Brent\Documents\twofold`, on `main`.

**Paste one command at a time, on an empty prompt.** Pasting several at once, or onto a line that isn't empty, can run them together on one line.

## Results

**The current result is two runs:**
- **Savings with a beneficiary, in P2WSH** (brief 3.43, [`savings-segwit-heir.md`](savings-segwit-heir.md)): the December 2026 rerun, steps 8–12. It's the Ledger half of that note's Section 9.
- **Savings with no beneficiary:** the October 2026 run, steps 5–7. Plain Savings didn't change, so they stand.

October's steps 10–12 used the Taproot shape, as it was before brief 3.43. They're kept as history.

### December 2026: Savings with a beneficiary in P2WSH, passed

Run on 18 December 2026, in the evening (19 December UTC), with `satkeep` from main at `24c9d73`, a **Ledger Nano X** running **Bitcoin Test 2.5.1** over USB, and a pruned Bitcoin Core 31.1 signet node on Windows. Steps 1–5 were done again with new keys, 6–7 were skipped, and 8–12 followed.

| Step | What | Approved by | Block | Network fee | Transaction |
| --- | --- | --- | --- | --- | --- |
| 5 | Funding, from a public faucet: output 14, 1,979,901 sats | the faucet | 335,814 | — | [`c4236a96…30d0c`](https://mempool.space/signet/tx/c4236a9655a55a1c4f954021683fad805dcf4e120e2e4f97b228c1533ca30d0c) |
| 9 | The move to the wallet with HEIR: everything, 1,979,585 sats, in one payment | Ledger + PHONE | 335,816 | 316 sats (158 vB) | [`875028e1…6b592`](https://mempool.space/signet/tx/875028e17203b7c3bf0ef998344362a5b64a5ff7e07a3efcea0beabade96b592) |
| 10 | The new wallet registered on the Ledger, on the second try (below) | Ledger | — | — | — |
| 11 | The wallet with HEIR pays 1,000 sats to the faucet | Ledger + HELPER | 335,820 | 417 sats (209 vB) | [`7c0fee3a…eba32`](https://mempool.space/signet/tx/7c0fee3a835ce3226730030f63cbfaf64079cfcd10324b65a4c5ed8906ceba32) |
| 12 | The rest, 1,977,837 sats, back to the faucet | Ledger + PHONE | 335,821 | 331 sats (165 vB) | [`df85ca9d…b62c5`](https://mempool.space/signet/tx/df85ca9df2ce3d4a27b045e0242fc94a053d4348e0919c3c1e23235f38ab62c5) |

**Registering the new wallet (step 10):**
- **The first try was refused,** because the Ledger had locked itself while it waited. The tool said:
  ```text
  error: the Ledger refused: Device {
      command: 5,
      status: Unknown,
  }
  ```
- **The second try worked.** With the Ledger unlocked and Bitcoin Test open again, the same command ended with "Registered on your Ledger".
- **The Ledger showed four keys:** PHONE, DEVICE, HELPER and HEIR, with no fifth `dummy` key as in Taproot. The tool printed "HEIR alone after 12 blocks". Before the keys, the Ledger's rules screen showed the wallet's rules as one line with `older(12)` in it (confirmed by Brent on 19 December).

**Checked on the signet node.** Each transaction was found in its block by its whole ID, and each spends the one before it.
- **Who signed** was read from the signatures saved in each payment's PSBT, by key fingerprint: PHONE `8fe258ee`, DEVICE (the Ledger) `0bf8ce94`, HELPER `16f3e384`. HEIR (`51f53e52`) signed nothing.
- **The addresses** are the ones Bitcoin Core derives from the two descriptors below:
  - the funding pays the first wallet's receive address 0;
  - the move pays the new wallet's receive address 0, `tb1qczn4ntz3ecx5vl3s4nkc07pvyk6tql2drmu43grnetll9y70j4vs9huyvp`;
  - step 11's change goes to the new wallet's change address 0.
- **Steps 11 and 12 spend the P2WSH `or_d` script through its 2 of 3.** Their witness items are 0, two signatures, and the 135-byte script, as in the design note's Section 3. Step 9 spends plain Savings' 105-byte script.
- **One signature in step 11 is 72 bytes, not 71,** so that payment is 209 vB where the note measured 208. The note expects this from signers that don't pick shorter signatures.
- **Steps 11 and 12 pay the faucet's own address** (`tb1p4tp4…sdent4`), the funding's output 0.

**Also seen:**
- **The faucet changed its payment five times before it confirmed:** 0.03921516, 0.03389687, 0.02984921, 0.02352799 and 0.02020037 BTC, then the 0.01979901 that confirmed. These are from Brent's notes: replaced payments never reach the chain. Wait for the confirmation before relying on the amount.
- **Blocks can be slow.** The node got no block for 29 minutes between 335,813 and 335,814.

**The two wallets.** Public descriptors only, test keys on signet, so anyone can check the addresses. The keys are PHONE, DEVICE, HELPER and HEIR, in that order.

Savings with no beneficiary (birthday 335,813):

```
wsh(sortedmulti(2,[8fe258ee/87'/1'/0']tpubDD5Lybf5e4fgd5nPGwzzXVcDY8NGHTHdJWhMfQhqMrfDcsXVcTRPj3qQwSCdzEbYWMU1rATELQBtSUAKfkHWzs5hgF32S2nRKuSR6LFrAhH/<0;1>/*,[0bf8ce94/87'/1'/0']tpubDCTSWFS2B2osnPDFhgnz8Q8T4sGbFXcaiKum4GdampgezLqQTWFwPbJ1aPNRQHpcH7zi2LY2D71kgFhi2ctwwRee8C2UrScG6bnRsaY6uZy/<0;1>/*,[16f3e384/87'/1'/0']tpubDDaMjG7sMKGFCdkXqgrM3jiaR7qjeCoQq7We1hwq8F4q3ffYWUk8KiAHZu6bttmkQ8D7pKNPwUQwj4UCCZZm94SPxaSupSrAWZPMKZm8KYS/<0;1>/*))#es2c954e
```

Savings with a beneficiary (birthday 335,815), in P2WSH:

```
wsh(or_d(multi(2,[8fe258ee/87'/1'/0']tpubDD5Lybf5e4fgd5nPGwzzXVcDY8NGHTHdJWhMfQhqMrfDcsXVcTRPj3qQwSCdzEbYWMU1rATELQBtSUAKfkHWzs5hgF32S2nRKuSR6LFrAhH/<0;1>/*,[0bf8ce94/87'/1'/0']tpubDCTSWFS2B2osnPDFhgnz8Q8T4sGbFXcaiKum4GdampgezLqQTWFwPbJ1aPNRQHpcH7zi2LY2D71kgFhi2ctwwRee8C2UrScG6bnRsaY6uZy/<0;1>/*,[16f3e384/87'/1'/0']tpubDDaMjG7sMKGFCdkXqgrM3jiaR7qjeCoQq7We1hwq8F4q3ffYWUk8KiAHZu6bttmkQ8D7pKNPwUQwj4UCCZZm94SPxaSupSrAWZPMKZm8KYS/<0;1>/*),and_v(v:pkh([51f53e52/87'/1'/0']tpubDDCU6M6Yoc6vxheEybLVVwcx543soH4QYZ4x6tT1tUson6PQWsMGVfuPJgCEB2xC8RGQCw5WRpRJdYntraB9WhxxwJWrkgJYUbbqLre6Gck/<0;1>/*),older(12))))#qxsh4k7a
```

### October 2026: passed, with the Taproot steps kept as history

Run on 29 October 2026. **Every step worked as written,** on `main` at `91ce841`, with a real **Ledger Nano X** running **Bitcoin Test 2.5.1**, on signet (blocks 328,592–328,598). Each transaction below was checked against the signet node, and each spends the one before it.

| Step | What | Approved by | Block | Network fee | Transaction |
| --- | --- | --- | --- | --- | --- |
| 5 | Funding, from a public faucet: output 37, 2,531,619 sats | the faucet | 328,592 | — | [`12b3a861…01e9f`](https://mempool.space/signet/tx/12b3a8612fcf4a442b3603879069b7955e0b50801a2e195e771267b728a01e9f) |
| 6 | Savings with no beneficiary pays 1,000 sats to the faucet | Ledger + PHONE | 328,594 | 402 sats (201 vB) | [`40a16019…3b619`](https://mempool.space/signet/tx/40a1601992561bfcda9554502490cdd6d2a05ce37aea775a30cabccf57f3b619) |
| 7 | The Ledger alone: refused by `broadcast` with "not enough keys have approved this payment"; nothing sent | Ledger | — | — | — |
| 9 | The move to the wallet with HEIR: everything, in one payment | Ledger + PHONE | 328,596 | 316 sats (158 vB) | [`1daacb8c…35ef9`](https://mempool.space/signet/tx/1daacb8c129c1f859c8be9e394c32df8ea92c95f5200e6cdf5f70cfe50935ef9) |
| 11 | The wallet with HEIR (then Taproot) pays 1,000 sats to the faucet | Ledger + HELPER | 328,597 | 428 sats (214 vB) | [`bb9820c4…32a9b`](https://mempool.space/signet/tx/bb9820c41962315c23dc8e0501c7627c69ca5dda1c60b0e8399c1ea371332a9b) |
| 12 | The rest, 2,528,131 sats, back to the faucet | Ledger + PHONE | 328,598 | 342 sats (171 vB) | [`0f8368fc…f145e`](https://mempool.space/signet/tx/0f8368fc347fcce1a137623df170174d049b6fc0af4a949cadd5b467873f145e) |

- **The faucet sent far more than needed:** about 0.025 signet BTC, not 0.0002. Step 12 gave it all back, less the network fees.
- **The move's fee** was 0.01% of what it moved, far inside the 5% ceiling.
- **One thing to fix in these steps:** twice, pasted commands ran together onto one line in PowerShell. The guide now says to paste one command at a time, on an empty prompt.

## Before you start

1. **Start the signet node** in its own PowerShell window, pruned as in the signet run, and leave it running:
   ```powershell
   & "C:\Program Files\Bitcoin\daemon\bitcoind.exe" -signet -prune=550
   ```
   Then, in your main window, check it has caught up:
   ```powershell
   & "C:\Program Files\Bitcoin\daemon\bitcoin-cli.exe" -signet getblockchaininfo
   ```
   It must show `"initialblockdownload": false`.
2. **Update your Ledger.** In Ledger Live, update its firmware if offered.
3. **Install the Bitcoin Test app:**
   - In Ledger Live, go to **Settings**, then **Experimental features**, and turn on **Developer mode**.
   - Then, in **My Ledger**, install **Bitcoin Test** from the app catalog. It needs version 2.2.1 or later; take the latest.
   - Leave the normal Bitcoin app alone.
4. **Close Ledger Live completely,** including from the system tray. Only one program can talk to the Ledger at a time.
5. **Plug in the Ledger with its USB cable.** `satkeep` talks to a Ledger over USB only, so a Nano X's Bluetooth won't work.
6. **Get `main` and build the tool:**
   ```powershell
   cd C:\Users\Brent\Documents\twofold
   git switch main
   git pull
   cargo build -p satkeep-cli
   $sk = ".\target\debug\satkeep.exe"
   ```
7. **Open the Bitcoin Test app:** unlock the Ledger with its PIN, and open **Bitcoin Test**.

## A. Savings with no beneficiary

1. **Three fresh test keys:** PHONE, HELPER and HEIR. They go in your `.satkeep\signet\keys` folder, under new names:
   ```powershell
   $phone = (& $sk --network signet keygen --name ledger-phone | Where-Object { $_ -like "  *" }).Trim()
   $helper = (& $sk --network signet keygen --name ledger-helper | Where-Object { $_ -like "  *" }).Trim()
   $heir = (& $sk --network signet keygen --name ledger-heir | Where-Object { $_ -like "  *" }).Trim()
   $phone; $helper; $heir
   ```
   Each prints one public key, starting `[` and ending `/<0;1>/*`.
2. **Your Ledger's key, DEVICE:**
   ```powershell
   $device = (& $sk --network signet ledger-key | Where-Object { $_ -like "  *" }).Trim()
   ```
   - The Ledger shows a path, `m/87'/1'/0'`, and a public key starting `tpub`. Read through the screens with the right button, and approve with both buttons.
   - Then type:
     ```powershell
     $device
     ```
     It should start with your Ledger's fingerprint in brackets, and its `tpub` should be the one the Ledger showed.
3. **Create the wallet,** in its own folder:
   ```powershell
   $w = "$env:USERPROFILE\.satkeep\signet-ledger"
   & $sk --network signet --wallet-dir $w create --phone $phone --device $device --helper $helper --min-heir-delay 10
   ```
4. **Register it on the Ledger:**
   ```powershell
   & $sk --wallet-dir $w ledger-register
   ```
   - The tool prints the wallet's name and its three keys.
   - The Ledger shows the same: the name **Satkeep Savings**, the wallet's rules, then each key. Check each key on the Ledger against the tool's list, then approve.
   - The tool ends with "Registered on your Ledger" and saves `ledger.json` in the wallet folder.
5. **Fund it.** Get an address:
   ```powershell
   & $sk --wallet-dir $w address
   ```
   Send it about **0.0002 signet BTC** (20,000 sats) from a signet faucet. Wait for one confirmation (about 10 minutes), then check:
   ```powershell
   & $sk --wallet-dir $w balance
   ```
6. **The Ledger plus PHONE pays 1,000 sats** back to the faucet's return address:
   ```powershell
   $faucet = "tb1p4tp4l6glyr2gs94neqcpr5gha7344nfyznfkc8szkreflscsdkgqsdent4"
   & $sk --wallet-dir $w send --to $faucet --amount 0.00001 --out "$w\pay-ledger-phone.psbt"
   & $sk --wallet-dir $w sign --psbt "$w\pay-ledger-phone.psbt" --ledger
   ```
   - The tool shows the payment.
   - The Ledger shows the same payment: 0.00001 to the faucet's address, the network fee, and the wallet name. Approve it on the Ledger.
   - The tool says "Added 1 signature".

   Then PHONE approves (answer `y` at "Approve? (y/N)"), and it's sent:
   ```powershell
   & $sk --wallet-dir $w sign --psbt "$w\pay-ledger-phone.psbt" --key-file "$env:USERPROFILE\.satkeep\signet\keys\ledger-phone.key"
   & $sk --wallet-dir $w broadcast --psbt "$w\pay-ledger-phone.psbt"
   ```
   **Note the transaction ID** it prints.
7. **The Ledger alone is refused.** After the payment above confirms:
   ```powershell
   & $sk --wallet-dir $w balance
   & $sk --wallet-dir $w send --to $faucet --amount 0.00001 --out "$w\ledger-alone.psbt"
   & $sk --wallet-dir $w sign --psbt "$w\ledger-alone.psbt" --ledger
   & $sk --wallet-dir $w broadcast --psbt "$w\ledger-alone.psbt"
   ```
   Approve on the Ledger as before. The last command must refuse with "not enough keys have approved this payment", and send nothing.

## B. Adding a beneficiary

8. **Prepare the move** to a new wallet with HEIR. It uses short test delays: the heir path opens after 12 blocks, and check-ins come every 6.
   ```powershell
   $w2 = "$env:USERPROFILE\.satkeep\signet-ledger-heir"
   & $sk --wallet-dir $w add-heir --heir $heir --heir-delay 12 --checkin-interval 6 --checkin-margin 3 --refresh-window 2 --new-wallet-dir $w2 --out "$w\move.psbt"
   ```
   - Note the address it prints as "the new wallet's first address".
   - The move's network fee must be within this wallet's limit: at most 0.005 BTC and 5% of what it moves. At 2 sat/vB on about 20,000 sats it's about 2%. If it's refused as too high, stop and send me the message: don't add `--allow-high-fee`.
9. **Approve the move with the Ledger and PHONE:**
   ```powershell
   & $sk --wallet-dir $w sign --psbt "$w\move.psbt" --ledger
   ```
   - The tool shows "Move to approve", with HEIR's key and the heir delay.
   - The Ledger shows the move as one payment of everything, less the fee, to one address. That address must be the one the tool shows for the move, which `add-heir` also printed as "the new wallet's first address". Approve on the Ledger.

   Then PHONE approves (answer `y`), and it's sent:
   ```powershell
   & $sk --wallet-dir $w sign --psbt "$w\move.psbt" --key-file "$env:USERPROFILE\.satkeep\signet\keys\ledger-phone.key"
   & $sk --wallet-dir $w broadcast --psbt "$w\move.psbt"
   ```
   Note the transaction ID, and wait for one confirmation.
10. **Register the new wallet on the Ledger:**
    ```powershell
    & $sk --wallet-dir $w2 ledger-register
    ```
    - The Ledger may have locked itself during the wait: unlock it and open **Bitcoin Test** again first.
    - The Ledger shows the name, the new rules (with `older(12)`) and four keys: PHONE, DEVICE, HELPER and HEIR. (In Taproot, before brief 3.43, it showed a fifth: the internal key nobody can sign with, labelled `dummy`.)
    - Check the keys against the tool's list, and approve.
11. **The Ledger plus HELPER pays 1,000 sats:**
    ```powershell
    & $sk --wallet-dir $w2 balance
    & $sk --wallet-dir $w2 send --to $faucet --amount 0.00001 --out "$w2\pay-ledger-helper.psbt"
    & $sk --wallet-dir $w2 sign --psbt "$w2\pay-ledger-helper.psbt" --ledger
    & $sk --wallet-dir $w2 sign --psbt "$w2\pay-ledger-helper.psbt" --key-file "$env:USERPROFILE\.satkeep\signet\keys\ledger-helper.key"
    & $sk --wallet-dir $w2 broadcast --psbt "$w2\pay-ledger-helper.psbt"
    ```
    Approve on the Ledger when it asks, and answer `y` for HELPER. Note the transaction ID.
12. **Send what's left back to the faucet,** with the Ledger and PHONE (answer `y`), after the payment above confirms:
    ```powershell
    & $sk --wallet-dir $w2 balance
    & $sk --wallet-dir $w2 send --to $faucet --all --out "$w2\return.psbt"
    & $sk --wallet-dir $w2 sign --psbt "$w2\return.psbt" --ledger
    & $sk --wallet-dir $w2 sign --psbt "$w2\return.psbt" --key-file "$env:USERPROFILE\.satkeep\signet\keys\ledger-phone.key"
    & $sk --wallet-dir $w2 broadcast --psbt "$w2\return.psbt"
    ```

## Send me

- **Your Ledger:** its model, and the Bitcoin Test app's version (shown under the app's About or Version screen).
- **What worked:** whether each step did, and any message from the tool or the Ledger that differed from what's written here, word for word.
- **The transaction IDs** from steps 6, 9, 11 and 12. They're public.

**Don't send:**
- anything from the `.key` files;
- `ledger.json`;
- your Ledger's 24 words or PIN, which nothing here ever asks for.

## Notes

- **If the tool says "no Ledger found",** check that the Ledger is plugged in by USB, unlocked, with Bitcoin Test open, and that Ledger Live is fully closed. Then try again.
- **The Ledger locks itself while you wait for a confirmation.** Unlock it with its PIN and open **Bitcoin Test** again before each step that uses it (9, 10, 11 and 12 all follow a wait).
  - If it's locked, the command stops with an error and nothing is registered or signed. In December's version the error read `the Ledger refused: Device { command: 5, status: Unknown, }`, over several lines.
  - Unlock it, open Bitcoin Test, and run the same command again.
- **If you decline on the Ledger,** the tool says the Ledger refused, and the PSBT file is unchanged.
- **Nothing here touches your real bitcoin.** Bitcoin Test uses a different key tree (coin type 1') and refuses mainnet addresses.
