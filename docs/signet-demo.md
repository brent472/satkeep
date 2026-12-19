# Signet demo

One transaction for each allowed Savings path, in both shapes, on the public signet test network, made with the project's command-line tool. It ticks the Milestone 1 box "Signet demo transaction for each allowed path". Regtest covers the same paths and every forbidden case in the test suites; this run shows them on a public network with real block times.

**Test bitcoin only.** Signet coins have no value. The four keys were fresh test keys made by `satkeep keygen` for each run, kept outside the repo, and never printed.

**The current result is two runs:**
- **Savings with a beneficiary, in P2WSH** (brief 3.43, [`savings-segwit-heir.md`](savings-segwit-heir.md)): the December 2026 rerun, rows 4–8 below. It's the signet half of that note's Section 9. The Ledger half ([`ledger-signet.md`](ledger-signet.md), steps 8–12) was done on 18 December.
- **Savings with no beneficiary:** the October 2026 run, rows S and 1–3. Plain Savings didn't change, so they stand.

October's rows 4–8 made Savings with a beneficiary in Taproot, as it was before brief 3.43. They're kept as history.

## December 2026: Savings with a beneficiary in P2WSH

Run on 17 December 2026, in the evening (18 December UTC), blocks 335,668 to 335,686.
- **Build:** `satkeep` from main at `24c9d73`, which includes #47 (Savings with a beneficiary in P2WSH), in a fresh clone.
- **Node:** Bitcoin Core 31.1 on signet, pruned, on Windows.
- **Steps:** `setup`, `move`, `beneficiary` and `heir`. `plain` was skipped, as the design note's Section 9 allows.
- **Payments** went to the same unspendable address as in October.

| # | Path | Approved by | Block | Network fee | Transaction |
| --- | --- | --- | --- | --- | --- |
| 0 | Funding, from a public faucet: output 14, 0.04877979 signet BTC | the faucet | 335,668 | | [`6ac372cd…9cc94`](https://mempool.space/signet/tx/6ac372cd5f927fe6eff5fd1a58db45f6807a9543f361e2ce6bd431730d49cc94) |
| R | Savings with no beneficiary: 2 of 3, 0.048 BTC back to the faucet | PHONE + DEVICE | 335,669 | 402 sats | [`e92442e3…4c4eb`](https://mempool.space/signet/tx/e92442e318206f52d29d8ea6237384b5d14c6d9842c5c44eb8ed8a0731d4c4eb) |
| 4 | Adding a beneficiary: the move, in one payment | PHONE + DEVICE | 335,670 | 316 sats | [`4177b016…6fadd`](https://mempool.space/signet/tx/4177b016657ebc439b5b77daad5d7f9343c36652be39ff75755b9b8f6646fadd) |
| 5 | Savings with a beneficiary: 2 of 3 | DEVICE + HELPER | 335,671 | 417 sats | [`3b1ae537…d3db9`](https://mempool.space/signet/tx/3b1ae53787a266a2d3d804089d21a0d0b58bd72ee0344c27e297cb3d5aed3db9) |
| 6 | Savings with a beneficiary: 2 of 3 | PHONE + DEVICE | 335,672 | 417 sats | [`2116f3da…aab2b`](https://mempool.space/signet/tx/2116f3dac7de9c4cd6aaddc4da7cfb5ebd817b39a479f1fe6da8ade1b48aab2b) |
| 7 | Savings with a beneficiary: the check-in | PHONE + HELPER | 335,673 | 331 sats | [`18b817e1…3f515`](https://mempool.space/signet/tx/18b817e1a3c62d09f60370a769841b72e0453b6f63fbd0d64ce54dfa7f03f515) |
| 8 | Savings with a beneficiary: HEIR alone, after the heir delay (0.00073765 BTC) | HEIR | 335,686 | 331 sats | [`1ba059d2…fffcc`](https://mempool.space/signet/tx/1ba059d2518a8d414309f9e9bba889cc0e846758f578e6820a10300213afffcc) |

**Who signed which payment** was read from the signatures saved in each payment's PSBT, by key fingerprint, as in October.

**Refused on the way:** before transaction 8, `satkeep send --path heir` refused HEIR alone while the check-in's coin (7, block 335,673) was younger than the heir delay.
- **The first refusal** read "input 0 needs 12 confirmations before it can be spent this way, and has 2".
- **It kept refusing,** 17 times by Brent's count, at 2 to 11 confirmations. The earliest block HEIR alone could go in was 335,685, 12 blocks after the check-in. Transaction 8 was mined one block later, in 335,686, as in October.

### Checked on the node

Every transaction was read back from a pruned Bitcoin Core 31.1 signet node, from the blocks themselves (`getblock` with full transactions, blocks 335,660–335,689). Each was found by its whole transaction ID, so the funding and return IDs match character for character. The checks below were all made there:

- **R and 4** spend the plain P2WSH `sortedmulti` script (`OP_2 <key> <key> <key> OP_3 OP_CHECKMULTISIG`). Their witness items are 0, 71, 71 and 105 bytes (the script): two signatures, as for plain Savings in the design note's Section 3.
- **5, 6 and 7** spend the P2WSH `or_d` script, through its 2 of 3: `OP_2 <key> <key> <key> OP_3 OP_CHECKMULTISIG OP_IFDUP OP_NOTIF OP_DUP OP_HASH160 <HEIR's key hash> OP_EQUALVERIFY OP_CHECKSIGVERIFY OP_12 OP_CHECKSEQUENCEVERIFY OP_ENDIF`.
  - Their witness items are 0, 71, 71 and 135 bytes (the script), as in Section 3.
  - Their inputs' `nSequence` is `0xfffffffd`: no relative timelock.
- **8** spends the same script through the heir path.
  - Its witness items are 71 (HEIR's signature), 33 (HEIR's key), 0, 0, 0 and 135 bytes (the script), as in Section 3.
  - Its input's `nSequence` is 12, and the script's delay is `OP_12`.
- **The sizes match Section 3's regtest measurements:** 158 vB for the move (plain Savings, 1 output), 201 for R, 208 for 5 and 6, 165 for the check-in and 156 for the heir's spend.
- **4** has one output, the new wallet's first address, `tb1q6v7hyzw5a4kmr5jzjah94lvmqlt8aj4agvs7cwfklcg28r3dtsusejapnt`.
  - Bitcoin Core derives the same address from the new wallet's descriptor, at receive index 0.
  - The change of 5, 6 and 7 goes to its change addresses 0, 1 and 2.
  - The funding's output 14 is the plain wallet's receive address 0, and R's change is its change address 0.
- **Each payment spends the one before it,** from R to 8: R spends the funding's output 14, and 8 spends the check-in's only output.
- **R pays the faucet's address** (`tb1p4tp4…sdent4`). The funding transaction sends the faucet's own change there, as its output 0.
- **5 and 6 each paid 1,000 sats** to the unspendable address, and 8 sent it the rest, 73,765 sats.
- **The faucet's first offer never confirmed.** The faucet first showed an unconfirmed 0.05555486 BTC (`0326b2b9…f463`), then replaced it with the payment in row 0. No transaction starting `0326b2b9` is in blocks 335,660–335,689.

### The two wallets

Public descriptors only, test keys on signet, so anyone can check the addresses above. The keys are PHONE, DEVICE, HELPER and HEIR, in that order (fingerprints `02532b6b`, `26cd4a8b`, `9d253a0d`, `573373f9`).

**Savings with no beneficiary** (birthday 335,666):

```
wsh(sortedmulti(2,[02532b6b/87'/1'/0']tpubDCbrnNaLvi9yeZGyEnGKmYn3LVsvpHmsdkUnTP2NhjUGNbJKjEn7Vw6oEbyM1C3H2DXsF7ZDDPVkiQyA9jMhAfTLQzHT7qk1GePpDpfaMbz/<0;1>/*,[26cd4a8b/87'/1'/0']tpubDDGPG9KSnzuRMCKKrjwm7ywDozW9co4SQQZLBxQUHK7ENAr8DfsG7etnSS3G8TdrKfBuN38ECqEAni6R3iDbJRB2YuNJk9zxRPTPGbE96Zi/<0;1>/*,[9d253a0d/87'/1'/0']tpubDCxRzcJkd68RWurjQaXVEw2FqvAVbQypuSekJ5MWPzTtqAQZocCL4JFKiiSw1Sk9sYQdR93MTrwLfYp27KMyYmjqsj7HvTjMHFtu77mN5wq/<0;1>/*))#s06v7270
```

**Savings with a beneficiary** (birthday 335,669), in P2WSH:

```
wsh(or_d(multi(2,[02532b6b/87'/1'/0']tpubDCbrnNaLvi9yeZGyEnGKmYn3LVsvpHmsdkUnTP2NhjUGNbJKjEn7Vw6oEbyM1C3H2DXsF7ZDDPVkiQyA9jMhAfTLQzHT7qk1GePpDpfaMbz/<0;1>/*,[26cd4a8b/87'/1'/0']tpubDDGPG9KSnzuRMCKKrjwm7ywDozW9co4SQQZLBxQUHK7ENAr8DfsG7etnSS3G8TdrKfBuN38ECqEAni6R3iDbJRB2YuNJk9zxRPTPGbE96Zi/<0;1>/*,[9d253a0d/87'/1'/0']tpubDCxRzcJkd68RWurjQaXVEw2FqvAVbQypuSekJ5MWPzTtqAQZocCL4JFKiiSw1Sk9sYQdR93MTrwLfYp27KMyYmjqsj7HvTjMHFtu77mN5wq/<0;1>/*),and_v(v:pkh([573373f9/87'/1'/0']tpubDDs6CiRAYbbfYipEyJHC8ZCN7jmxJsxPvbqm9a6pjd7WAW9n8FuhZ9wTvG7FY4hZcKDZjLUvbbUiSDdjwFa7Ru2ahhiXQWapQs43eHsGLsX/<0;1>/*),older(12))))#y0hz0fk6
```

## October 2026: plain Savings, and the Taproot rows kept as history

Run on 25 October 2026, blocks 327,923 to 327,965, with `satkeep` built from main at `4133904` and Bitcoin Core 31.1 on signet, pruned (`-prune=550`), on Windows. Payments went to an address nobody can spend from (a Taproot output to the NUMS point, `tb1p2zffkaxp…tqqeygjde`).

The run also took in two extra transactions:
- **The Sparrow import by hand** (row S): Sparrow 2.5.5 signed a 2-of-3 payment with no Satkeep code.
- **The faucet's coins, given back** (row R): the faucet sent about 0.06 signet BTC, far more than the run needs. Most of it went back to the faucet before the move, so only about 55,000 sats were spent to the unspendable address.

| # | Path | Approved by | Block | Transaction |
| --- | --- | --- | --- | --- |
| 0 | Funding, from a public faucet | the faucet | 327,923 | [`9ef5fd3c…20f35`](https://mempool.space/signet/tx/9ef5fd3c53305447c755f4d0cb63b79ac0e6b4a20bc8634e3164fc8ab4220f35) |
| S | Savings with no beneficiary: 2 of 3, **signed in Sparrow 2.5.5**, back to Savings | PHONE + DEVICE | 327,928 | [`8622625d…851da`](https://mempool.space/signet/tx/8622625da9060835a29c62182ac95612b16c93a15620c6d2c7aa4324b50851da) |
| 1 | Savings with no beneficiary: 2 of 3 | PHONE + DEVICE | 327,932 | [`d56deb5d…ed987`](https://mempool.space/signet/tx/d56deb5d6b6e3c03e5cbe063b9add929b8d77fe9ccfa14185b9215c8711ed987) |
| 2 | Savings with no beneficiary: 2 of 3 | PHONE + HELPER | 327,934 | [`47336a91…d098a`](https://mempool.space/signet/tx/47336a9197f955ca01fdd7bbb9f2e90b52b285b33eaec95ee4da3f25d5cd098a) |
| 3 | Savings with no beneficiary: 2 of 3 | DEVICE + HELPER | 327,935 | [`e375d47c…b24e0`](https://mempool.space/signet/tx/e375d47cfe95138b814f944be5b6a66fbdc1db3fb6f0fb8fa20472aa56bb24e0) |
| R | Savings with no beneficiary: 2 of 3, 0.06 BTC back to the faucet | PHONE + DEVICE | 327,947 | [`09ebb298…96cac`](https://mempool.space/signet/tx/09ebb298787098474a99264f41b91d68320de96ef449f40231a754edbc896cac) |
| 4 | Adding a beneficiary: the move, in one payment | PHONE + DEVICE | 327,948 | [`99a16c65…de845`](https://mempool.space/signet/tx/99a16c6542b5be7b07d8edf54571b47869538e5ed1967200d655ca12561de845) |
| 5 | Savings with a beneficiary: 2 of 3 | DEVICE + HELPER | 327,949 | [`03d89f51…c2e8e`](https://mempool.space/signet/tx/03d89f515f3a4345ae157d879d8dc1dd64ce1a853b4d0a2823a884caa75c2e8e) |
| 6 | Savings with a beneficiary: 2 of 3 | PHONE + DEVICE | 327,951 | [`a9d33a9e…b1f26`](https://mempool.space/signet/tx/a9d33a9e4c1aa7aeddf135d7adcf41759562616e6c2eed9605ebac7a911b1f26) |
| 7 | Savings with a beneficiary: the check-in | PHONE + HELPER | 327,952 | [`d9381aa6…761f5`](https://mempool.space/signet/tx/d9381aa6b482605dc43352007887b900bf11ea869ff87b5c334a0035c5e761f5) |
| 8 | Savings with a beneficiary: HEIR alone, after the heir delay | HEIR | 327,965 | [`e71d82cd…18678`](https://mempool.space/signet/tx/e71d82cd9e35f33a3f36ffd13fd3cfbc2dfd19af6ac3744e6c0236e933018678) |

**Who signed which payment** was read from the signatures saved in each payment's PSBT, by key fingerprint. The DEVICE + HELPER pair with a beneficiary (5) is the pair with no phone: the 2-of-3 path never needs the phone.

**Refused on the way:** before transaction 8, `satkeep send --path heir` refused HEIR alone while the check-in's coin (7, block 327,952) was younger than the heir delay.
- **The first refusal** read "input 0 needs 12 confirmations before it can be spent this way, and has 1".
- **It kept refusing,** every 5 minutes, through 10 confirmations. The earliest block HEIR alone could go in was 327,964, 12 blocks after the check-in. Transaction 8 was mined one block later, in 327,965, because the script only tries every 5 minutes and signet mined several blocks in a row.
- **This refusal is Satkeep's own check,** made before it builds anything. The network's refusal of an early heir spend (`non-BIP68-final`) is shown on regtest, in the test suites and the exit drill.

### Checked on the node

Each transaction was read back from the node (`getrawtransaction` with its block hash) to confirm how it was spent:

- **S, 1–3, R and 4** spend the P2WSH `sortedmulti` script (`OP_2 <key> <key> <key> OP_3 OP_CHECKMULTISIG`) with two signatures.
  - S was signed by Sparrow alone.
  - 4 spends two coins, each with two signatures.
- **5–7** (Taproot, before brief 3.43) spend the `multi_a` leaf (ending `OP_CHECKSIGADD OP_2 OP_NUMEQUAL`) with two signatures.
- **8** (Taproot, before brief 3.43) spends the heir leaf (`<HEIR> OP_CHECKSIGVERIFY OP_12 OP_CHECKSEQUENCEVERIFY`) with one signature, and its input's `nSequence` is 12.
- **4** has one output, the new wallet's first address (`tb1pv7kfpc96…lqzx7mmn`). Bitcoin Core derives the same address from the new wallet's descriptor. The move check in `sign` and `broadcast` compared it with the beneficiary and heir delay set up in the old wallet's settings.
- **S** has two outputs, receive address 1 and change address 0 of the same wallet, which Bitcoin Core also derives from the descriptor.
- **R** pays the faucet's address: the funding transaction (0) sends the faucet's own change there.

### The two wallets

Public descriptors only, test keys on signet, so anyone can check the addresses above.

**Savings with no beneficiary** (birthday 327,922):

```
wsh(sortedmulti(2,[e54c53b1/87'/1'/0']tpubDChvZNVMps14g7P2zZQU6xQHGCMn8tKqiEyDXqLDEAjmQr71X8dze3phJ7W3hSLjtFMEiaZQ6DRY68oa455SEtHxcWUBRsWYdzdH4eJE7zY/<0;1>/*,[535d6969/87'/1'/0']tpubDCnBpxTnoXR6biicw9U6gvwzuNBQcm7NMzWy1V65bPs5PjVwUViWvGtQK7xcvTHiBnYdLdHrqL6rrZetNVpp3vwKwZqvVhAAkhsRM1iSFtX/<0;1>/*,[9dd0ab86/87'/1'/0']tpubDCjTGz2DSBFW9NP3FDqzAhPtDhqbVXgYAr299pqcLZa8v5Y5s1gaA8Yaz4wH9QszsVf3uYe25DRmAQZad9YKQtJPKJmayNJ42YLF4uyQgC2/<0;1>/*))#0nd9aqa3
```

**Savings with a beneficiary** (birthday 327,947), in Taproot as it was before brief 3.43:

```
tr(tpubD6NzVbkrYhZ4YsjtrAJMZjXpsQJ6ht9VFpTukjDh418s5stNHaDnT7X2vnUB1YjztD6zue6ZjFqR6px4X4NMxrp77Jq445z8hUX2fyXyKWu/<0;1>/*,{multi_a(2,[e54c53b1/87'/1'/0']tpubDChvZNVMps14g7P2zZQU6xQHGCMn8tKqiEyDXqLDEAjmQr71X8dze3phJ7W3hSLjtFMEiaZQ6DRY68oa455SEtHxcWUBRsWYdzdH4eJE7zY/<0;1>/*,[535d6969/87'/1'/0']tpubDCnBpxTnoXR6biicw9U6gvwzuNBQcm7NMzWy1V65bPs5PjVwUViWvGtQK7xcvTHiBnYdLdHrqL6rrZetNVpp3vwKwZqvVhAAkhsRM1iSFtX/<0;1>/*,[9dd0ab86/87'/1'/0']tpubDCjTGz2DSBFW9NP3FDqzAhPtDhqbVXgYAr299pqcLZa8v5Y5s1gaA8Yaz4wH9QszsVf3uYe25DRmAQZad9YKQtJPKJmayNJ42YLF4uyQgC2/<0;1>/*),and_v(v:pk([10bb64cc/87'/1'/0']tpubDDSvDRiUVjNpLopxWhyyLxDfko8VXWP52HXRx9QmdC8H93xyibVrwJxrSTB6bbHKmYJbEUMFZ79U2QsgxaEvw2uPRs5G1brthCCpEA6c3qA/<0;1>/*),older(12))})#mwh3fgnm
```

The keys are PHONE, DEVICE, HELPER and HEIR, in that order (fingerprints `e54c53b1`, `535d6969`, `9dd0ab86`, `10bb64cc`).

## Assumptions and limits

- **Short test delays, in both runs.** Heir delay 12 blocks (about 2 hours), check-in every 6 blocks with a 3-block margin, refresh window 2 blocks, minimum heir delay lowered to 10. The placeholders (61,320, 52,560 and 8,760 blocks; minimum 26,280) would take over a year on signet. Satkeep's regtest tests cover the full-length heir delay.
- **Network fee:** the CLI's default, 2 sat/vB.
  - **In December the heir's spend paid 331 sats for 156 vB,** about 2.1 sat/vB. That's the same fee as the check-in, which is 165 vB, so the fee looks to have been set for the 2-of-3 witness, which is 9 vB bigger. The heir's claim overpaid by about 18 sats.
  - Sparrow chose its own for S: 163 sats for 201 vbytes, about 0.8 sat/vB, below the old 1 sat/vB floor. Bitcoin Core 29.1 and later relay it, and signet mined it in the next block.
- **The payment rule didn't fire.** Payments 5 and 6 spent coins with one or two confirmations, below the 4-confirmation refresh age, so nothing extra was refreshed. That was true in both runs. The rule is covered by the regtest tests.
- **Forbidden cases ran on regtest, not here,** apart from HEIR before the delay. One key alone, HELPER alone and a stranger's key are refused by the CLI and library tests. A refused transaction can't be put on a public chain anyway.
- **Signed by the project's own tool,** except S, which Sparrow signed. Leaving through Liana or Bitcoin Core on signet is still listed in the [exit drill](exit-drill.md).

## The earlier run, before the rename

The first run, on 23–24 October 2026, blocks 327,707 to 327,726, made the same paths with the tool still called `twofold` (files under `%USERPROFILE%\.twofold`, fingerprints `db6fe03c`, `ba7e4bd0`, `9f2f0163`, `d9c7f941`). It also found that a new wallet couldn't sync from a pruned node, fixed on the same branch (see the CLI README).

| # | Path | Approved by | Block | Transaction |
| --- | --- | --- | --- | --- |
| 0 | Funding | the faucet | 327,707 | [`29a00622…d0473`](https://mempool.space/signet/tx/29a006226ec9d616ca57c186acca177122a23fd2cb6aef31e40070b9b89d0473) |
| 1 | No beneficiary: 2 of 3 | PHONE + DEVICE | 327,708 | [`85a14c8b…49323`](https://mempool.space/signet/tx/85a14c8b19ebd2024b1369de07ccf40966a4024d1d5d772625dbf8a32eb49323) |
| 2 | No beneficiary: 2 of 3 | PHONE + HELPER | 327,709 | [`c9e72f24…d2f77`](https://mempool.space/signet/tx/c9e72f24f71e6989f102865cb526b39b9aa6158fed013af9f17ded3eb2ed2f77) |
| 3 | No beneficiary: 2 of 3 | DEVICE + HELPER | 327,710 | [`e813fc2c…b6c26`](https://mempool.space/signet/tx/e813fc2c5c3942ca6b7111fda284333fc8e32b23adbc0526adf093aa412b6c26) |
| 4 | The move | PHONE + DEVICE | 327,711 | [`8a76a44e…0d861`](https://mempool.space/signet/tx/8a76a44e0b9d8577cc382941dfef2f1775cbd10ae9b20027fb72a2fad040d861) |
| 5 | With a beneficiary: 2 of 3 | DEVICE + HELPER | 327,712 | [`c7ad74d1…af266`](https://mempool.space/signet/tx/c7ad74d1ba8a026b772668bc3d0fd8dcebce7037d0011508189924192b3af266) |
| 6 | With a beneficiary: 2 of 3 | PHONE + DEVICE | 327,713 | [`d4e02a2d…d0007`](https://mempool.space/signet/tx/d4e02a2d2d8ec1382392f2052903f5f54eb27858676584a9e9553271727d0007) |
| 7 | The check-in | PHONE + HELPER | 327,714 | [`3f8c86c7…b391c`](https://mempool.space/signet/tx/3f8c86c705f26a4589b6ed5ff11160e0598c73d8e503948beceb6edeef0b391c) |
| 8 | HEIR alone, after the heir delay | HEIR | 327,726 | [`12c56933…9d245`](https://mempool.space/signet/tx/12c56933c34cb2c4c90e8068d0aa263b7e6b6c9844f5b0e8b5532eb465c9d245) |

## Running it again

From the repo root, with a signet node running and synced, in Windows PowerShell:

```
.\contrib\signet-demo\demo.ps1 setup     # fresh keys, Savings with no beneficiary, a funding address
.\contrib\signet-demo\demo.ps1 plain     # 2 of 3, once per pair of keys
.\contrib\signet-demo\demo.ps1 move      # add a beneficiary: the move
.\contrib\signet-demo\demo.ps1 beneficiary   # 2 of 3 with the heir path in place, and a check-in
.\contrib\signet-demo\demo.ps1 heir      # HEIR alone, once the heir delay has passed
```

`setup` prints an address to fund from a signet faucet (about 0.0005 signet BTC is plenty). Each step waits for its transactions to confirm. The whole run takes about three hours, mostly waiting out the heir delay. Wallets and keys go under `%USERPROFILE%\.satkeep` (`signet`, `signet-heir`), and the transaction IDs into `signet-demo-txids.txt` there. `setup` refuses to run twice, so remove those to start over.

**If a faucet sends far more than needed,** send the excess back before `move`: `heir` spends everything left to the unspendable address. Run `satkeep send` to the faucet's return address, `satkeep sign` with two keys and `satkeep broadcast`, as for row R above.

**Wait for the faucet's payment to confirm, then check the balance (`satkeep balance`) before working out the excess.** A faucet can replace its payment with a different amount before it confirms. In December the faucet first showed an unconfirmed 0.05555486 BTC, then replaced it with 0.04877979, which is what confirmed. Its About page says it sends a random amount and changes it on every replacement. An amount read before confirmation can be more than the wallet ends up holding.
