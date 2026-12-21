# satkeep-mobile

The calls the Satkeep iPhone app makes into `satkeep-savings`, and the Swift package that wraps them (Milestone 3, Part C, step 2).

It has no rules of its own: every rule is `satkeep-savings`'. It's fixed to **signet**, and no call takes a network. **Nothing here has run on a real iPhone yet.**

## The calls

The list is agreed in the app's design note before any code. A new call is added there first, by pull request.

| Call | In | Out |
| --- | --- | --- |
| `library_info` | Nothing | The crate's version, and the commit it was built from |
| `savings_addresses` | The `phone`, `device` and `helper` public keys, as text; `heir` and `heir_delay`, or neither | The Savings descriptor, and its first 20 receive and 20 change addresses. Or a refusal |

- **No call takes or returns a private key or a recovery phrase.** One pasted in a key's place is refused as `KeyNotReadable`.
- **A refusal is a fixed name,** plus which key it's about. It never repeats what was passed in.
- **No call stores anything, uses the network or writes a log.** `satkeep-savings` can also sign, build payments and read backups; no call reaches that code.

[`calls.txt`](calls.txt) is the list as Swift sees it: every call, with what goes in and comes out. `check-calls.py` fails the build if the generated Swift differs from it, or if a built library has any call that isn't in it.

## The Swift package

[`swift/`](swift/) has the one call the app's thin bridge will pass on, `checkSavingsRules()`. It gives this build of the library the public keys in [`satkeep-savings`' reference file](../satkeep-savings/README.md#the-reference-file), and passes only if:
- all 6 descriptors and 240 addresses are exactly the file's;
- each of the 5 forbidden setups is refused, for its own reason;
- a copy of the file with one address changed doesn't match.

A missing or unreadable file is an error, never a pass. The package holds a copy of the file, which has public keys only.

## Building it

Needs a Mac with Xcode and Rust. CI does it on every pull request:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin
crates/satkeep-mobile/build.sh
crates/satkeep-mobile/pack.py
crates/satkeep-mobile/test-swift.sh
```

`build.sh` compiles the library for the iPhone, its simulator and the Mac. Then it generates the Swift, checks the calls, and links the iPhone library to find anything missing and measure its size. What it makes isn't committed. It refuses to run with uncommitted changes, because the library names the commit it came from.

`pack.py` puts the package in one `.tar.gz`: the files git has, the parts `build.sh` made, our licence and everyone else's, and nothing else. CI unpacks a copy and tests that, so what's tested is what would be published.

`test-swift.sh` tests the package on the Mac, then on an iPhone simulator. It shows how many tests ran and fails unless all of them ran and passed in both places, so a run with no tests can't pass.

None of them publishes anything.

CodeQL scans the package's Swift too, on every pull request, after building the library the same way: [`docs/code-scanning.md`](../../docs/code-scanning.md).

## Publishing it

[`publish-mobile.yml`](../../.github/workflows/publish-mobile.yml) publishes the `.tar.gz` as a GitHub release, with its SHA-256 and GitHub's signed record of which commit and workflow made it. The app repo pins that SHA-256.

**It's published only on Brent's word, like a merge.** Two things have to happen:
1. **A tag named `satkeep-mobile-v` and the crate's version is pushed.** Nothing else starts the workflow. It stops unless the tag is that version, on one of `main`'s own commits. A commit inside a pull request's branch doesn't count, even after merging.
2. **Brent approves the run on GitHub,** after the build and tests pass. The run's page shows the commit and the SHA-256 first.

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
- **Sums that overflow stop the call** (`overflow-checks`) instead of carrying on with a wrong number. Swift gets an error.

## Tests

| File | What it proves |
| --- | --- |
| `tests/calls.rs` | The library gives every descriptor and address in the reference file, and refuses its five forbidden setups for the right reasons. A delay of 0 or 1 block is refused, and exactly the minimum is accepted. The wrong kind of key is refused in all four places, naming the place. A phrase, a `tprv`, an `xprv` and a WIF are refused in all four, and no part of them is in the refusal |
| `.github/scripts/test_check_publish.py` | Publishing is refused for a tag that's another version, on a branch, or on a commit from inside a pull request, and when the approval is missing or isn't Brent's alone |
| `swift/Tests` | The check passes with the real library. It fails with a library that gives a wrong, missing, extra or reordered address, refuses everything, refuses nothing, or refuses for the wrong reason or key. It also fails with a file that has a case or a wallet missing. Runs on the Mac and on an iPhone simulator |

## Dependencies

| Crate | Why | Licence |
| --- | --- | --- |
| `uniffi` 0.33.0 (+ `uniffi_core`, `uniffi_macros` and others) | Mozilla's tool for calling Rust from Swift. Writing that layer by hand would mean our own unsafe code on both sides. The library includes only its small runtime | MPL-2.0 |
| `uniffi`'s generator, in [`satkeep-mobile-bindgen`](../satkeep-mobile-bindgen/) | Writes the Swift when the library is built. It's in a crate of its own so it stays out of the phone's library | MPL-2.0 |

Both are pinned to exactly the same version, because the two sides must match. MPL-2.0 asks us to share any change to UniFFI's own files. We make none.

### Licence notices

The library contains other people's code, and most of their licences ask for the notice to go with every copy. So `build.sh` runs `notices.py`, and the published file has:
- **`THIRD-PARTY-NOTICES.txt`:** every outside crate compiled into the library, with its version, licence, source and the licence files it came with. That includes the C code inside `secp256k1-sys`.
- **`RUST-LIBRARY-NOTICES.html`:** Rust's own notice for its standard library, from the toolchain that built this one.

**A crate with no licence file stops the build,** unless it's CC0, which asks for no notice. Six came without one, and their texts are in [`licences/`](licences/), tied to the exact version. BDK's and UniFFI's are from the commit each crate was made from. `hex_lit` names its licence (MITNFA) but has no text of it anywhere, so that one is SPDX's standard text.

**Left out:** crates that only run during the build, such as code generators. They aren't in the library.

The app will need to show these notices too, once it contains the library.
