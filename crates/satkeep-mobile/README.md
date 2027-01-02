# satkeep-mobile

The calls the Satkeep iPhone app makes into `satkeep-savings` and `satkeep-satochip`, and the Swift package that wraps them (Milestone 3, Part C, steps 2 to 4).

It has almost no rules of its own: they're those two crates'. The phone key's lock is here, and so is refusing a card with one PIN try left. It's fixed to **signet**, and no call takes a network.

**On a real iPhone:** 0.1.0's Savings rules check passed on Brent's iPhone on 20 December 2026. 0.2.0 made a phone key there with Face ID on 21 December 2026, and opened Satkeep with it. `checkAgainForTest` hasn't run on one yet.

## The calls

The list is agreed in the app's design note before any code. A new call is added there first, by pull request.

| Call | In | Out |
| --- | --- | --- |
| `library_info` | Nothing | The crate's version, and the commit it was built from |
| `savings_addresses` | The `phone`, `device` and `helper` public keys, as text; `heir` and `heir_delay`, or neither | The Savings descriptor, and its first 20 receive and 20 change addresses. Or a refusal |
| `seal_new_phone_key` | `chip_key`: the secure chip's P-256 public key, 65 bytes, uncompressed | A new phone key: the locked key, and its fingerprint and Savings public key. Or a refusal |
| `locked_key_header` | `locked`: a locked key | Its chip key `Q` and one-time key `E`, 33 bytes each, for Swift to ask the chip. Opens nothing |
| `check_phone_key` | `locked`; `unlock_0` to `unlock_3`: the chip's answer `Z`, as four 64-bit numbers, big-endian and in order; `expected`: the public keys stored when the key was made | The same public keys, only if the key opens and gives exactly `expected`. Or a refusal |
| `card_status` | A `CardLink` to a card | The card's version, such as `0.12-0.5`, and its PIN tries left. Sends no PIN. Or a refusal |
| `card_key` | A `CardLink`; `pin_0` and `pin_1`: the PIN's 4 to 16 digits as text, in two 64-bit numbers, big-endian and in order, with zeros after the last | The card's fingerprint and Savings public key, as `savings_addresses` takes it. Signs nothing. Or a refusal |

- **No call takes or returns a private key or a recovery phrase.** One pasted in a key's place is refused as `KeyNotReadable`.
- **The phone key's 12 words never leave Rust.** `seal_new_phone_key` makes them from the phone's own random source and returns them only locked. `check_phone_key` opens them, checks them and wipes them. The lock, its layout and its vectors are in [`docs/phone-key-lock.md`](../../docs/phone-key-lock.md).
- **`Z` goes in and never comes out.** It opens the locked key for good, so it's handled like a private key: no call returns it, and Rust wipes its copy. It crosses as four numbers, not bytes, because UniFFI would leave copies of the bytes in memory, unwiped.
- **A refusal is a fixed name,** plus which key it's about. It never repeats what was passed in.
- **No call stores anything, uses the network or writes a log.** The two card calls send commands to a card, over a link that Swift gives.
- `satkeep-savings` can also sign, build payments and read backups, and `satkeep-satochip` can sign with a card. No call reaches that code.

[`calls.txt`](calls.txt) is the list as Swift sees it: every call, with what goes in and comes out. `check-calls.py` fails the build if the generated Swift differs from it, or if a built library has any call that isn't in it.

### `CardLink`, and the card calls

The design is the app's note (private for now). `card_status` and `card_key` use [`satkeep-satochip`](../satkeep-satochip/README.md) for everything the card does: its commands, its secure channel, its PIN rules and the checks on each answer.

- **`CardLink` goes the other way: Swift makes it, and Rust calls it.** It has one call, `send`, which takes a command and gives the card's answer and status, or `Moved` (the card went away) or `Ended` (the session ended). It carries bytes and has no rules. Any other error from Swift counts as `Ended`.
- **Once a link breaks, nothing more is sent on it in that call,** and the refusal is `Moved` or `Ended`. Swift must not use it for another call, or for two at once.
- **The PIN is sent at most once in a call,** and only through the card's secure channel. The card's identity key must have signed every channel used; that can be checked only after the PIN is sent, and the call is refused if it fails. If the card says it has lost the channel, the PIN isn't sent again: the call is refused. Any other command is, once, through a new channel.
- **A card with one try left is refused before the PIN is sent** (`OneTryLeft`): a wrong PIN would lock it for good. That goes by what the card's status says, which isn't proven. The computer tool, `satkeep`, doesn't refuse there.
- **`card_key` reads only `m/87'/1'/0'`** and the two keys above it, for the fingerprints. The card itself would give any path.
- **An earlier answer given again can't pass for the key:** the same key for two paths is refused.
- **It doesn't check that the card is genuine.** That's needed before real bitcoin. Until then a fake card, or something between the phone and the real card that plays a fake one from the start, could learn the PIN and give its own key as the Savings key. The check alone won't protect the PIN: a set-up 0.12 card shows its certificate only after it. That would need the card's identity key remembered from before.
- **Only `SatkeepCard` uses them** ([below](#satkeepcard)). Nothing with the card has run on a real iPhone yet.
- **Published from 0.4.0.** 0.3.0 and earlier don't have it.

| Refusal | When | PIN sent? |
| --- | --- | --- |
| `PinShape` | Not 4 to 16 digits | No. Nothing is sent |
| `NotSatochip`, `TooOld`, `SecondFactor` | A card Satkeep can't use | No |
| `NotSetUp`, `NoSeed` | The same | No, if the card's status says so. Maybe, if it says so only later |
| `Blocked` | The PIN is already locked | No, or it was the last try |
| `OneTryLeft` | One wrong PIN would lock the card | No |
| `WrongPin`, with the tries left | The card refused the PIN | Yes: one try used, by what the card says |
| `Moved`, `Ended` | The link broke | Maybe |
| `BadAnswer` | An answer whose shape or signature is wrong | Maybe |
| `RandomFailed` | The phone's random source gave an error | Maybe |
| `Other` | Anything else | Maybe |

## The Swift package

[`swift/`](swift/) has what the app's thin bridge passes on: `checkSavingsRules()`, `SatkeepPhoneKey` and `SatkeepCard`.

`checkSavingsRules()` gives this build of the library the public keys in [`satkeep-savings`' reference file](../satkeep-savings/README.md#the-reference-file), and passes only if:
- all 6 descriptors and 240 addresses are exactly the file's;
- each of the 5 forbidden setups is refused, for its own reason;
- a copy of the file with one address changed doesn't match.

A missing or unreadable file is an error, never a pass. The package holds a copy of the file, which has public keys only.

### `SatkeepPhoneKey`

The phone key, for the app: made on this phone, locked to its secure chip, and opened only after Face ID or the passcode. The design is the app's note (private for now); the lock is [`docs/phone-key-lock.md`](../../docs/phone-key-lock.md).

| Call | What it does |
| --- | --- |
| `state()` | `none`, `unchecked`, `ready`, `unusable` or `cantTell`, from what's stored. Asks for nothing |
| `create(reason:)` | Makes the phone key, locks it to a new chip key, and checks it with one Face ID or passcode. For `unchecked`, checks the same key again; if that can't pass, starts again with a new one. Refuses if a key exists |
| `unlockSatkeep(reason:)` | Face ID or the passcode. Doesn't open the key |
| `publicKeys()` | The checked fingerprint and Savings public key. Only when `ready` |
| `faceIdStatus()` | Whether the phone can ask for Face ID, or only the passcode, or neither. Asks for nothing. The app shows Section 19's Face ID messages from it, and the passcode carries on |
| `forgetForTest()` | Deletes the phone key and the chip's key. The app's bridge offers it only in the test app |
| `checkAgainForTest(reason:)` | From 0.3.0. Runs `create`'s check again on a key that's already `ready`. Gives `opened`, `cancelled`, `noPasscode`, `notReady`, `chipRefused`, `didNotOpen` or `failed`. The app's bridge will offer it only in the test app |

- **The words the phone shows are the app's,** from Section 19, passed in as `reason`. The package has no wording of its own.
- **`Z` exists in one function,** read from CryptoKit's shared secret as four 64-bit numbers and handed to `checkPhoneKey` in the same scope. It's never copied into a `Data` or an array, stored, logged or returned.
- **Only the package can call the phone key's and the card's Rust calls.** UniFFI makes everything public; `internal-calls.py` makes those five calls, `CardLink` and their types internal when `build.sh` generates the Swift, and fails if it can't find each one. `calls.txt` lists them as `internal`. That's for the package's Swift. The C functions under it are in the package's binary part, `satkeep_mobileFFI`, which an app may be able to import by itself (not tried), so the app must not. The same goes for the PIN.
- **One `create` at a time.** A second while one runs, such as a double tap, is `failed`. Nothing is written as checked unless Rust gave back exactly the keys expected, and the item and the chip key are still the ones that were checked.
- **`checkAgainForTest` writes nothing and deletes nothing, whatever the result.** It shows whether the chip's key still answers after a change to Face ID or the passcode. Unless the key is `ready` and locked to this chip, it's `notReady` and nothing is asked. Otherwise it asks for a new approval, and Rust checks the key against the item's checked public keys. `chipRefused` means it was approved, but the chip's key refused or is gone. One can be a one-off, so check again, and look at `state()`. `didNotOpen` means the chip answered and Rust refused.
- **Before real bitcoin,** `forgetForTest` and `checkAgainForTest` are compiled out of any build that isn't the test app. Today every build of the package has them, and only the app's bridge keeps them to the test app.
- **The checked keys live beside the locked key,** in the same item. Whatever can rewrite that item whole can put a key of its own in place, keys and all: the design note's "What this doesn't protect against". Step 5's signing calls check against keys held elsewhere too.
- **What's left of `Z`:** copies in registers and on the stack. They can't be wiped, and they're short-lived. CryptoKit's own copy is in its `SharedSecret`, which is CryptoKit's to clear.
- **`cantTell` means not known right now.** `state()` gives it when the phone is locked, or when the Keychain gives any error but "item not found", for either item. `none` means the Keychain said "not found", and `unusable` means both reads worked, the check failed, and the items were still the same after. In `cantTell`, `create` is `failed`, and nothing is made, changed or deleted, not even a key that was just refused.
- **Each use gets its own approval:** a new LocalAuthentication context with no reuse, approved first, then given to a new handle on the chip's key for that one use, and thrown away.
- **Two Keychain items,** this phone only, while unlocked, never synced: the phone key item (the locked key, the public keys it was made with and, once checked, the checked ones, written whole) and the chip's reference to its key.
- The chip, the Keychain and Face ID are each behind a small interface. The tests put stand-ins in their place, including a P-256 key in software for the chip; that's only in the test target.

### `SatkeepCard`

The Satkeep card (a Satochip), held to the iPhone. The design is the app's note (private for now). It reads the card's status and its Savings public key, and signs nothing.

| Call | What it does |
| --- | --- |
| `available()` | Whether this phone can read cards. Starts nothing |
| `CardPinField` | The PIN field, a view (iPhone only). Says only two things, each yes or no: whether 4 or more digits are in it (`isReady`, and `onReadyChange` when that changes), and whether it has to be cleared first (`needsClearing`, and `onNeedsClearingChange`) |
| `addCard(words:)` | Takes the PIN from the field on screen, shows iOS's card sheet, and gives the card's fingerprint and Savings public key. Or a `CardFailure` |
| `checkCardForTest(words:)` | Shows the sheet, and gives the card's version and PIN tries left. Sends no PIN and leaves the field alone. The app's bridge will offer it only in the test app |
| `showRefusedSheetForTest(words:)` | The same, but the sheet then closes as it does when a card says no, so that can be seen on an iPhone without a wrong PIN. For the test app only too |

`words` are the sheet's four lines (ready, reading, done, failed), from Section 19. The package has no wording of its own, and refuses empty words.

**How the sheet closes** (brief 3.51):

| What happened | The sheet |
| --- | --- |
| It worked | The done line, with iOS's tick |
| The card was read and said no: `wrongPin`, `oneTryLeft`, `blocked`, `notSatochip`, `tooOld`, `notSetUp`, `noSeed`, `secondFactor` | No line: the app's screen says why. The failed line would be untrue, and would send the owner to try again |
| The read failed: `moved`, `ended`, `badAnswer`, `randomFailed`, `other` | The failed line, with iOS's warning sign |
| iOS ended it (`timedOut` and others), or the owner did | iOS has already closed it, its own way |
| Satkeep was left | Closed at once, with no line of its own |

- **"No line" is an empty error message,** not a plain close. After a plain close iOS shows its tick, as Apple's 2019 talk on Core NFC implies, and a tick after a wrong PIN would be untrue. So we expect the warning sign with no words.
- **Apple doesn't say what an empty message looks like,** and the tests can't see iOS's sheet. `showRefusedSheetForTest` shows it on an iPhone. If iOS shows a tick, words of its own or anything untrue, the sheet gets a short line from the brief instead.

**`CardFailure`** has a fixed name, `outcome`, and `triesLeft` for a wrong PIN. The names are Rust's refusals above, starting with a small letter, and these:

| Outcome | When |
| --- | --- |
| `cancelled` | The owner closed iOS's sheet |
| `timedOut` | iOS's time for the session ran out |
| `noNfc` | This phone can't read cards |
| `busy` | iOS is using NFC for something else |
| `left` | Satkeep went to the background before the result was settled. If iOS closed its sheet first, as with the side button, the outcome is iOS's reason instead, usually `cancelled` |
| `failed` | Anything else, including iOS ending the session for another reason, empty words, a second call while one runs, and no PIN field on screen, or more than one |

**The PIN:**
- **iOS's field never holds it.** Each digit goes straight into two numbers, and the field gets a `0` in its place, shown as a dot. So iOS has no text of the PIN to copy, offer to save, or leave in memory, beyond the one digit it passes in.
- **One digit at a time, at the end only.** Nothing can paste, drop, dictate or fill in a whole PIN. Copy, cut, paste, select, dragging and iOS's menu are refused, and the cursor stays at the end.
- **A key press is never just left out.** If the field can't take one, the whole PIN is refused: several digits at once, a letter from a hardware keyboard, a 17th digit, or a change that isn't at the end. The digits are wiped, the dots stay, and `isReady` is `false` until every dot is deleted. Otherwise what's typed next would look like the whole PIN, and sending it would use up one of the card's tries.
- **`needsClearing` says so,** from the refused key press until every dot is gone, so the app can tell the owner to delete and type again. It doesn't say which key, why, or how many dots. The words are the app's, from Section 19. The reviewer agreed the design on 23 December 2026, and brief 3.50 has the words. **The app uses it** on its screen for adding a card.
- **AutoFill:** Apple gives no setting that's promised to turn it off for a password field. This one says it's for a one-time code (`oneTimeCode`), which developers report keeps passwords from being offered. iOS might then offer a code from Messages. **On an iPhone it did, and the code went in:** see "Known problems in 0.4.0", below.
- **Used once.** `addCard` empties the field when it starts. The numbers are given to one call to Rust, then wiped, whatever happens. The field is also emptied when Satkeep goes to the background, and when its screen closes.
- **It isn't hidden from the app's own native code,** which runs in the same process: that could still find the text field inside the view, count its stand-ins, or read memory. The package gives it no way to, and the text field ignores another delegate and shows no digits when printed. JavaScript has no such way in.
- **What's left:** the one digit iOS passes in at a time, and copies of the numbers in registers and on the stack. They can't be wiped, and they're short-lived.
- **Sent at most once,** and never kept for the next tap, even after a failed read.

**The session:**
- **One call at a time.** A second while one runs is `failed`. It takes no PIN and changes nothing.
- **Going to the background gives `left`,** even if the key was already read. The session ends at once. If a result comes while Satkeep is only inactive, as when the sheet is closing, it waits up to 5 seconds to see which way it goes. iOS's sheet should only make Satkeep inactive, which isn't leaving. The iPhone check showed only that the sheet doesn't send Satkeep to the background.
- **Unless iOS closes its sheet first.** With the sheet up, the side button gave `cancelled` on an iPhone (1 January 2027): iOS closed the sheet as cancelled before Satkeep was in the background. So `left` means Satkeep was in the background before the result was settled. Otherwise the outcome is iOS's reason. The field still empties itself when Satkeep goes to the background.
- **Only a Satochip, alone.** With two cards there, or another kind, it keeps looking. It checks the card ID iOS selected, so another ID in the app's list changes nothing.
- **One session, one card, one call to Rust,** on a queue of its own. Rust waits there for each answer, and the wait ends if the session does.
- **Once the link breaks, nothing more is sent on it.** Two commands at once break it, and a late answer to an earlier command isn't taken.
- **Nothing is logged,** in any build: not a command, an answer or its length. `check-phone-key.py` refuses the usual ways to log, print or crash with a message, by name.
- **Before real bitcoin,** `checkCardForTest` and `showRefusedSheetForTest` are compiled out of any build that isn't the test app, with the phone key's two test calls.
- iOS's NFC, the PIN field and going to the background are each behind a small interface, with stand-ins in the tests only.

**Known problems in 0.4.0,** found on Brent's iPhone on 1 January 2027 (iOS 27.2.1, with the test card). Both are in the PIN field. The field is being replaced by our own number pad: the plan is in the app's note (private for now), and the fix comes in a later version.
- **A code from a text message goes in as a PIN.** With the field open, a text with a six-digit code came in. iOS offered the code above the keypad, and tapping it gave six dots, `isReady` true and `needsClearing` false. iOS put the code in one digit at a time, each at the end, which the field can't tell from typing. The simulator test played it as several digits at once, as developers report, so it didn't catch this. Pressing Add my card then would send the code as the PIN, and use one of the card's tries.
- **The keypad can't be put away.** iOS's number keypad has no return key, and the field closes it only when the PIN is taken or the field is emptied (Satkeep left, or its screen closing). So an app that doesn't make room for it can't reach what's under it. On the test screen, only leaving Satkeep closed it.

**The app must have,** or iOS refuses: the reason for reading the card (`NFCReaderUsageDescription`), the card ID `5361746F43686970`, and the NFC entitlement. They come with the app's pull request.

## Building it

Needs a Mac with Xcode and Rust. CI does it on every pull request:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin
crates/satkeep-mobile/build.sh
crates/satkeep-mobile/pack.py
crates/satkeep-mobile/test-swift.sh
```

`build.sh` compiles the library for the iPhone, its simulator and the Mac, and checks the settings each crate was compiled with ([below](#overflow-checks-and-constant-time)). Then it generates the Swift, checks the calls, and links the iPhone library to find anything missing and measure its size. What it makes isn't committed. It refuses to run with uncommitted changes, because the library names the commit it came from.

`pack.py` puts the package in one `.tar.gz`: the files git has, the parts `build.sh` made, our licence and everyone else's, and nothing else. CI unpacks a copy and tests that, so what's tested is what would be published.

`test-swift.sh` tests the package on the Mac, then on an iPhone simulator. It shows how many tests ran and fails unless all of them ran and passed in both places, so a run with no tests can't pass. The PIN field's tests, and Core NFC's, run only on the simulator: the Mac has neither.

None of them publishes anything.

CodeQL scans the package's Swift too, on every pull request, after building the library the same way: [`docs/code-scanning.md`](../../docs/code-scanning.md).

## Publishing it

[`publish-mobile.yml`](../../.github/workflows/publish-mobile.yml) publishes the `.tar.gz` as a GitHub release, with its SHA-256 and GitHub's signed record of which commit and workflow made it. The app repo pins that SHA-256.

**It's published only on Brent's word, like a merge.** Two things have to happen:
1. **A tag named `satkeep-mobile-v` and the crate's version is pushed.** Nothing else starts the workflow. It stops unless the tag is that version, on one of `main`'s own commits. A commit inside a pull request's branch doesn't count, even after merging.
2. **Brent approves the run on GitHub,** after the build and tests pass. The run's page shows the commit and the SHA-256 first.

**The card code can be published** since 24 December 2026, when Satochip gave permission to distribute the port of its `pysatochip` under the MIT licence ([`satkeep-satochip`'s README](../satkeep-satochip/README.md#where-the-code-comes-from)). `check_publish.py` stopped every release until that was settled. 0.4.0 is the first published version with the card code.

**What that stops, and what it doesn't.** It stops a release by mistake, and one from the wrong commit. It can't stop someone who has Brent's GitHub login: they could approve a run, make a release by hand, or tag a commit with a changed workflow. Tools signed in as Brent on his PC, Claude included, could too. They're held back by their instructions, not by GitHub. So the reviewer checks every file (below), and the app repo takes a new SHA-256 only by pull request.

**Once, before the first time,** Brent sets up the approval on GitHub: the repo's **Settings**, **Environments**, **New environment**, named `publish-mobile`. Tick **Required reviewers**, add only `brent472`, leave **Prevent self-review** off, and save. Without it the workflow stops before building, because GitHub would otherwise publish without asking.

**Each time,** once the version in this crate's `Cargo.toml` is new and merged:

```bash
git fetch origin
git tag satkeep-mobile-v0.1.0 origin/main
git push origin satkeep-mobile-v0.1.0
```

Then open the run under **Actions**. When `build` is green, choose **Review deployments**, tick `publish-mobile`, and **Approve and deploy**. To stop instead, choose **Reject**, and delete the tag.

A version is published once, and a change gets a new version. That's a rule, not a lock, unless **Immutable releases** is turned on in the repo's settings. The app's pinned SHA-256 catches a replaced file either way.

| Job | What it runs | What it may do |
| --- | --- | --- |
| `build` | Our code, and the crates' build scripts | `contents: read` |
| `publish`, after the approval | GitHub's own actions and command-line tool. Nothing from this repo | `contents: write` to make the release; `id-token: write` and `attestations: write` for the signed record |

### Checking a published file

The app repo's pull request gives the version, the commit and the SHA-256. With the file downloaded:

```bash
sha256sum satkeep-mobile-v0.1.0.tar.gz
gh attestation verify satkeep-mobile-v0.1.0.tar.gz --repo brent472/satkeep \
  --signer-workflow brent472/satkeep/.github/workflows/publish-mobile.yml \
  --source-ref refs/tags/satkeep-mobile-v0.1.0 --source-digest COMMIT --deny-self-hosted-runners
git log --first-parent --format=%H origin/main | grep COMMIT
```

**Don't skip the last line.** The signed record proves which commit and workflow made the file, not that the commit was on `main`. Someone who could push to this repo could tag another commit, with a changed workflow in it.

## Assumptions

- **iOS 16.4** is the lowest version, because the app's Expo version (58) needs it. Only 64-bit ARM is built: every iPhone that runs iOS 16.4 has it, and so do the simulators on Apple-silicon Macs.
- **The heir delay** must be at least `satkeep-savings`' minimum, 26,280 blocks. `SavingsPolicy::new` alone doesn't check that, so this crate also runs `HeirDelayRules::DEFAULT`. Both the minimum and the 61,320 blocks in the reference file are placeholders until the outside review.
- **The phone key's random bytes come only from the phone's own source:** `getrandom` 0.4.3, which on an iPhone calls Apple's `CCRandomGenerateBytes`. A failure is `RandomFailed`, with no fallback, and the crate's `build.rs` refuses a build that sets `getrandom_backend`, wherever it's set ([`docs/phone-key-lock.md`](../../docs/phone-key-lock.md), "Randomness").
- **The card's channel has its own random bytes,** for its session key and IVs: `getrandom` 0.2.17, `satkeep-satochip`'s, which on an iPhone calls the same `CCRandomGenerateBytes`. `getrandom_backend` doesn't change that version.
- **Copies of the PIN in memory.** Rust wipes its own, and Swift wipes the two numbers it's typed into. The PIN crosses as those two numbers, so other copies stay in registers and on the stack, as for `Z`. What crosses the link is encrypted for the card. The card channel's keys are wiped too, but not the copies inside the `bitcoin` crate's HMAC while it works.
- **The card's status isn't proven.** The card gives its version and tries left before the secure channel, with no signature. A fake card can say anything there.
- **The phone key's path is a test-only placeholder,** `m/87'/1'/0'`, as everywhere in `satkeep-savings`.
- **Copies of `Z` and the words in memory.** Rust wipes its own. `Z` crosses from Swift as four numbers, so it's never in a buffer that isn't wiped; copies in registers and on the stack can't be wiped, and are short-lived. The `bitcoin` crate's `Xpriv` can't be wiped. iOS gives no promise that no other copy remains.
- **Sums that overflow stop the call** (`overflow-checks`) instead of carrying on with a wrong number. Swift gets an error. That holds for our own crates and every dependency except the RustCrypto crates and `subtle`, which are built as their authors build them, with the checks off ([below](#overflow-checks-and-constant-time)).

## Overflow checks and constant time

**The rule.** Every RustCrypto crate in the library, plus `subtle`, is built with Cargo's release defaults, as its authors build and test it: optimized, with overflow checks and debug assertions off. Our own crates and everything else (`bitcoin`, `miniscript`, `bdk_wallet`, `secp256k1` and the rest) keep the `phone` profile's overflow checks, so a wrong sum stops the call.

**Why.**
- **`crypto-bigint`** (README, from 0.7.12, [crypto-bigint#1411](https://github.com/RustCrypto/crypto-bigint/pull/1411)) says its constant-time behaviour assumes an optimized build with `debug-assertions = false` and `overflow-checks = false`, as in Cargo's `release` profile. Either one can add branches on secret values even when no assertion fails and nothing overflows.
- **`subtle`** (README) says its `debug_assert`s branch on secrets, so it's meant for release mode, which has both settings off.
- **The same reason reaches further.** `p256` expands `primefield`'s `monty_field_element!` and has its own `field64`/`field32` code, so P-256 field and scalar arithmetic is compiled with `p256`'s setting, not `crypto-bigint`'s. The same goes for `primefield`, `primeorder`, `elliptic-curve`, `ctutils`, `cmov` and the HKDF and ChaCha20-Poly1305 chain: each is code on secrets that its authors build and test with release settings.

**The crates** (33 in all, each with its own `[profile.phone.package.…]` entry in the workspace's `Cargo.toml`):
- **P-256 and big numbers:** `p256`, `primeorder`, `primefield`, `elliptic-curve`, `crypto-bigint`, `wnaf`, `sec1`, `der`, `const-oid`, `base16ct`
- **ChaCha20-Poly1305, HKDF and SHA-256:** `chacha20poly1305`, `chacha20`, `poly1305`, `universal-hash`, `aead`, `cipher`, `inout`, `hkdf`, `hmac`, `sha2`, `digest`, `block-buffer`, `crypto-common`
- **AES-128-CBC, for the card's secure channel:** `aes`, `cbc`, `block-padding`
- **Helpers:** `ctutils`, `cmov`, `subtle`, `zeroize`, `hybrid-array`, `cpubits`, `cpufeatures`

`ff` and `group` (zkcrypto, not RustCrypto) keep overflow checks; `ff` gives no constant-time guarantees of its own. `zeroize_derive` (RustCrypto) is a proc macro: it runs while compiling, not on the phone.

**Which code a crate's setting covers.** A setting goes with the code of the crate it's written in. That includes generic code compiled where it's used and code inlined into another crate, with LTO or without. A macro's body is the exception: it takes the setting of the crate that expands it. A two-crate test showed each case (21 December 2026, Rust 1.99.1). That's why `p256` itself is on the list, and why the list is every RustCrypto crate rather than only those that state the assumption.

**The check.** `build.sh` builds each target's library from clean with `cargo -v`, and passes the log and `cargo metadata` to `check-phone-profile.py`. It reads the `rustc` command cargo really ran for each crate, for the iPhone, the simulator and the Mac. It fails the build if:
- a crate on the list isn't optimized, or has overflow checks or debug assertions on;
- a RustCrypto crate is compiled that isn't on the list, so a new one can't arrive with overflow checks unnoticed. RustCrypto is told by the package's repository (`github.com/RustCrypto/`) or its authors;
- our crates or any other crate has overflow checks off;
- a crate on the list, or one of ours, wasn't compiled, so its settings can't be checked or the list is out of date;
- a compiled file belongs to no package `cargo metadata` knows.

It runs in CI on every pull request and when the library is published, because both run `build.sh`. Cargo writes its log without colour here, and colour codes are ignored anyway. It first checks itself on 22 made-up logs, 18 of them each breaking one rule, and one of those that pass is in colour. Adding a crate to the list means an entry in `Cargo.toml` and a name in `RELEASE_DEFAULTS`; the check fails if they disagree.

**What each crate's docs say** (README and crate docs, in the versions in `Cargo.lock`, read 21 December 2026). Only `crypto-bigint` and `subtle` say anything about build settings.

| Crate | What its README and crate docs say |
| --- | --- |
| `crypto-bigint` | Constant-time behaviour assumes `debug-assertions = false` and `overflow-checks = false` (above) |
| `subtle` | Its debug checks branch on secrets; meant for release mode (above) |
| `ctutils` | Constant-time helpers that `crypto-bigint` builds on. Nothing about build settings |
| `cmov` | Its conditional moves are inline assembly, guaranteed not to become branches. Nothing about build settings |
| `p256`, `primeorder` | Operations are constant time, using `subtle` and constant-time formulas, but the generated assembly hasn't been thoroughly assessed. Nothing about build settings |
| `primefield`, `elliptic-curve`, `wnaf`, `sec1` | Nothing about constant time or build settings. `wnaf` has one check that runs only with debug assertions |
| `chacha20poly1305`, `chacha20`, `poly1305` | Constant time; `chacha20poly1305` and `poly1305` add that their portable code is constant time only on processors whose multiplication is. Nothing about build settings |
| `aes` | Designed to be constant time, from the processor's own AES instructions or a portable bitsliced version. Nothing about build settings |
| `base16ct` | "Best effort" constant time, without branches or lookup tables. Nothing about build settings |
| `aead`, `block-padding`, `cbc`, `cipher`, `universal-hash`, `inout`, `hkdf`, `hmac`, `sha2`, `digest`, `block-buffer`, `crypto-common`, `hybrid-array`, `der`, `const-oid`, `cpubits`, `cpufeatures`, `zeroize` | Nothing about build settings |

**Other profiles.**
- **`release`:** the exit drill builds `satkeep-cli` and the restore tool with it. It has overflow checks and debug assertions off for every crate, so the rule already holds there and it needs no override. Our own crates don't get overflow checks there; that's unchanged here.
- **`dev`:** used for tests and for the signet runs' `cargo build -p satkeep-cli`. It has both settings on and no optimization, so nothing is constant time there. Those builds are for test networks only and aren't shipped.
- If a profile we ship from ever turns overflow checks or debug assertions on, it needs the same 33 overrides.

## Tests

| File | What it proves |
| --- | --- |
| `tests/calls.rs` | The library gives every descriptor and address in the reference file, and refuses its five forbidden setups for the right reasons. A delay of 0 or 1 block is refused, and exactly the minimum is accepted. The wrong kind of key is refused in all four places, naming the place. A phrase, a `tprv`, an `xprv` and a WIF are refused in all four, and no part of them is in the refusal |
| `src/phone_key/tests.rs` | A new phone key opens with its chip's answer and gives its public keys. It doesn't open with another chip's answer, all zeros, or one changed byte anywhere, in the locked key or the answer. Another version is refused by name, and every malformed shape as unreadable. A whole locked key made for other words and the same chip opens, and is refused against the keys stored at creation; so is one whose label isn't its own words. A chip key that isn't a point is refused. A random source that fails, at any of its three draws, makes nothing. The locked key holds neither the 16 bytes nor the words. The published vectors are made and opened exactly, and their P-256 half is the backup format's. The vector's four numbers open it only big-endian and in order |
| `tests/phone_key.rs` | The three calls as Swift calls them, with a software chip key: the header gives the chip's key, the check gives back the keys, which `savings_addresses` takes. Each refusal is a fixed name. Nothing a call returns holds `Z` or the words |
| `src/card/tests.rs` | Only 4 to 16 digits, in order, with nothing after a gap, are a PIN. Every refusal is a fixed name. A broken link is never used again |
| `tests/card.rs` | The two card calls over a stand-in link, with `satkeep-satochip`'s simulated card. The right PIN gives exactly the key `satkeep-satochip` reads, only the test path is asked for, and nothing is signed. A wrong PIN uses one try and gives no key; the right one then gives the try back. With one try left, or none, no PIN is sent, not even the right one. The same for each card Satkeep can't use. The link breaking at each message, before or after the card gets it, is named, and nothing is sent after. The PIN is sent at most once, even if the answer to it is changed on the way to say the channel was lost. A channel the card's identity key didn't sign is refused, at the start and later. An earlier answer given again in place of a later one, in every combination, never gives another key; nor do damaged answers. The PIN is never on the link in the clear |
| `swift/Tests/SatkeepMobileTests/CardLinkTests.swift` | A link made in Swift works across the real boundary: commands, answers and status arrive whole, each way it breaks has its own name, an error nobody expected ends it, and it's let go after the call |
| `fuzz/fuzz_targets/phone_key.rs` | Reading a locked key from storage never panics, and nothing opens unless it gives exactly the keys made at the start. Run for 60 seconds on every pull request |
| `.github/scripts/test_check_publish.py` | Publishing is refused for a tag that's another version, on a branch, or on a commit from inside a pull request, and when the approval is missing or isn't Brent's alone |
| `swift/Tests/SatkeepMobileTests/PhoneKeyTests.swift` | With the real library and stand-ins for the chip, the Keychain and Face ID: a new key is checked with one approval, showing the app's words, and its keys go straight into `savingsAddresses`. Every row of the note's table: a cancel leaves it `unchecked` and the next create checks the same key; a chip key with no phone key is replaced; a second key is refused; no passcode makes nothing; a key locked to another chip key, a chip that lost its key, or a stored item that doesn't add up is `unusable`, and nothing is deleted; a whole locked key made for other words never becomes ready. Each use gets its own approval, never Unlock Satkeep's. For `cantTell`: a Keychain error on either item, or a locked phone, with nothing stored, an unchecked key and a ready one; nothing changes, and the state comes back after. A refusal while the phone is locked, a chip that fails once and a delete that fails all delete nothing, items that change while they're read aren't `unusable`, and only "item not found" reads as nothing stored. Two creates at once make one key; a key forgotten while Face ID is asked, or at the last step, isn't written back; empty words are refused before anything. Neither what's stored nor the public keys hold `Z`. CryptoKit, sharing no code with Rust, makes the published vectors' `Z`, lock key and sealed bytes exactly, and its answer opens the published key. The vector's four numbers open it only big-endian and in order. For `checkAgainForTest`: a ready key is `opened`, with a new approval each time; every other name, including a chip whose key goes while Face ID is asked, another chip's answer, and one changed character of the stored public keys; unless the key is ready, nothing is asked. Every one also checks that nothing was written, deleted or made. An item whose two sets of public keys differ shows that the checked ones are used |
| `swift/Tests/SatkeepMobileTests/CardTests.swift` | With stand-ins for NFC, the PIN field and leaving Satkeep: adding a card takes each step in order, once, and wipes the PIN. Every refusal and every way iOS ends the session has its own outcome. When the card said no, the sheet closes with no line; when the read failed, with the failed line. The test call that shows the refused sheet closes it the same way, takes no PIN, and has the real library send only what a status check sends. Empty words, a short PIN, no field or no NFC never show the sheet. Leaving gives `left` before the sheet, while looking, while reading, after the key was read, and just after iOS ended the session, and nothing more is sent. The session ending ends the wait for an answer. A second call or a second card changes nothing. Only a Satochip, alone, is usable. A broken link sends nothing more, two commands at once break it, and an earlier command's answer isn't taken. The PIN's numbers are Rust's, checked with the real library |
| `swift/Tests/SatkeepMobileTests/CardPinFieldTests.swift` | On the simulator, with the test playing iOS's part, because no keyboard is shown: digits go in one at a time at the end, and the field's own text never has them. Several at once, anything but 0 to 9, a 17th digit, and a change that isn't at the end are refused, and typing on after that is never ready until every dot is deleted. The cursor can't be moved. Paste, copy, cut and the menu do nothing, and it takes no drop or drag. Its settings are the chosen ones. The app hears only yes or no: whether it's ready, and whether it needs clearing, each told once when it changes, and never both true. It's emptied when taken, when Satkeep is left and when its screen closes, and only the one field on screen is used. An ordinary password field breaks the rules on typing, the menu, dropping and the settings; paste, copy and cut have no such comparison. Each Core NFC error has its outcome, and Core NFC takes the card's shortest commands. **What only an iPhone can show:** what iOS offers around the field, dictation included |
| `check-phone-profile.py`, run by `build.sh` | From the `rustc` commands cargo really ran, for the iPhone, the simulator and the Mac: the 32 RustCrypto crates and `subtle` are optimized, with overflow checks and debug assertions off; our crates and every other crate have overflow checks on; no RustCrypto crate is compiled that isn't on the list. A listed crate or one of ours that wasn't compiled is a failure. It first checks itself on 22 made-up logs, one in colour |
| `check-phone-key.py`, run by `test-swift.sh` | On the built package's symbol graph, the Mac's and then the iPhone's, which has the PIN field: everything public is agreed, and it takes and gives only the agreed types, text and yes/no. So nothing the bridge can see holds bytes, a key, a shared secret, `Any` or a generic, or a number but the agreed ones (two counts, the heir delay, a card's tries left in 8 bits, and Swift's own hash). The PIN field's members are declared exactly as agreed, and each says one yes or no. Text could carry `Z`, so the tests look for it in everything stored and returned. The phone key's and the card's Rust calls aren't public, and nor is `CardLink`. No source outside the tests names a P-256 private key in software. Nothing public hides from the symbol graph (`@_spi`, a `_` name, `@_documentation` outside UniFFI's conversions), `PhoneKeyPublicKeys` has only its agreed fields, and the card's types only their agreed members of any kind. Nothing in the package's own Swift names the usual ways to log or print, crash with a message, or use the clipboard. It first checks itself on 76 made-up cases, each breaking one rule, and fails if any passes |
| `swift/Tests` (the rest) | The check passes with the real library. It fails with a library that gives a wrong, missing, extra or reordered address, refuses everything, refuses nothing, or refuses for the wrong reason or key. It also fails with a file that has a case or a wallet missing. Runs on the Mac and on an iPhone simulator |

## Dependencies

| Crate | Why | Licence |
| --- | --- | --- |
| `uniffi` 0.33.0 (+ `uniffi_core`, `uniffi_macros` and others) | Mozilla's tool for calling Rust from Swift. Writing that layer by hand would mean our own unsafe code on both sides. The library includes only its small runtime | MPL-2.0 |
| `uniffi`'s generator, in [`satkeep-mobile-bindgen`](../satkeep-mobile-bindgen/) | Writes the Swift when the library is built. It's in a crate of its own so it stays out of the phone's library | MPL-2.0 |

| `p256` 0.14.0, `hkdf` 0.13.0, `chacha20poly1305` 0.11.0, `sha2` 0.11.1, `hmac` 0.13.0, `zeroize` 1.9.1 | The phone key's lock ([`docs/phone-key-lock.md`](../../docs/phone-key-lock.md)). The same RustCrypto crates and versions as `satkeep-backup`'s second phone, already in the build; none is new to it. P-256 is the only curve the iPhone's secure chip offers | Apache-2.0 OR MIT; `zeroize` too |
| `satkeep-satochip`, ours (+ `aes` 0.9.2, `cbc` 0.2.1, `block-padding` 0.4.2) | The card calls. The three outside crates are AES-128-CBC for the card's secure channel: new to the phone's library, already in the workspace and in `satkeep`. Its other features, the desktop card reader and the simulated card, stay out (`check-phone-crates.sh`) | MIT, its ported code with Satochip's permission. The three: Apache-2.0 OR MIT |

`uniffi` and its generator are pinned to exactly the same version, because the two sides must match. MPL-2.0 asks us to share any change to UniFFI's own files. We make none.

### Licence notices

The library contains other people's code, and most of their licences ask for the notice to go with every copy. So `build.sh` runs `notices.py`, and the published file has:
- **`THIRD-PARTY-NOTICES.txt`:** every outside crate compiled into the library, with its version, licence, source and the licence files it came with. That includes the C code inside `secp256k1-sys`. It also has Satochip's notice for the code ported from `pysatochip`, read from the ported files themselves. The build stops if it isn't at the top of each.
- **`RUST-LIBRARY-NOTICES.html`:** Rust's own notice for its standard library, from the toolchain that built this one.

**A crate with no licence file stops the build,** unless it's CC0, which asks for no notice. Six came without one, and their texts are in [`licences/`](licences/), tied to the exact version. BDK's and UniFFI's are from the commit each crate was made from. `hex_lit` names its licence (MITNFA) but has no text of it anywhere, so that one is SPDX's standard text.

**Left out:** crates that only run during the build, such as code generators. They aren't in the library.

The app will need to show these notices too, once it contains the library.
