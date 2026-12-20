**Milestone 3, Part C, step 2: the library the iPhone app will use.** Our crates compile for iPhone, so the design note stands. Nothing is published, and nothing has run on a real iPhone.

## What changed

**1. `satkeep-mobile`,** a small crate with the note's two calls and nothing else:
- `library_info`: the version, and the commit it was built from.
- `savings_addresses`: public keys in; the descriptor and the first 20 receive and 20 change addresses out, or one of the note's eight refusals.
- Every rule is `satkeep-savings`'. It's fixed to signet, and it also runs the minimum heir delay check.

**2. The Swift package,** in `crates/satkeep-mobile/swift`, with `checkSavingsRules`. It compares the library with the reference file: 6 descriptors, 240 addresses, 5 refusals, and a copy with one address changed, which must fail.

**3. The Mac build,** a new CI job:
- builds the library for the iPhone, its simulator and the Mac;
- fails if the library or its Swift offers anything but the agreed calls (`calls.txt`), including a changed input or output;
- links the iPhone library, so anything missing shows now;
- tests the Swift package on the Mac, then on an iPhone simulator. It shows the count in each place, and fails unless all 12 tests ran and passed;
- compiles the package for a real iPhone.

`check-phone-crates.sh` from the last PR now covers `satkeep-mobile` too.

## Please check

- **Publishing isn't in this PR.** It needs permission to write releases, which this job doesn't have, so I'd put it in its own small PR. The app repo can't use the library until that's done.
- **A new exception in `deny.toml`: `basic-toml` is unmaintained** (RUSTSEC-2026-0374). Its author archived it; no vulnerability is known. UniFFI's generator needs it and has no option to leave it out. It runs only at build time and reads only UniFFI's own template settings. CI fails if it gets into the phone's library.
- **The MPL-2.0 exception** names the nine UniFFI crates and nothing else, as agreed.
- **The generator is a separate crate,** `satkeep-mobile-bindgen`, so that its dependencies stay out of the phone's library. It needs Rust 1.88; everything else stays at 1.87.
- **The calls check doesn't use Apple's `nm`.** `nm` fails on any static library from this Rust version: Rust's own `compiler_builtins` is in it as LLVM bitcode, in a newer format than Xcode can read. So the check reads the symbol names from the file. If it can't read a library, it finds neither agreed call, and fails.
- **The commit on a pull request's build** is GitHub's test merge, not a commit on the branch. Built from `main`, it's the real one.
- **Not settled: the package inside Expo's build.** It finds the reference file the way Swift packages do (`Bundle.module`). If Expo links it some other way, that line may need to change. Step 4 finds out.

## Tests

- **Swift, on the Mac and on an iPhone simulator:** 12 tests in each, with all 6 descriptors and 240 addresses. The counts are in the CI job's log.
- **Rust:** `cargo test --workspace --all-features` passes: 321 tests, 6 of them new, with 6 ignored (5 need the Ledger simulator, 1 mines 61,320 blocks).
- **Clippy** (`-D warnings`) and `cargo deny check` pass.
- **Size:** the library adds about 2.5 MB to the app, linked for a real iPhone and before Apple's compression.

**Broken on purpose, to see each check fail:**

| Change | Result |
|---|---|
| A third call; an object with a method; a `mainnet` setting; an extra field in an answer | `check-calls.py` fails on each, naming it |
| The minimum heir delay check removed | Two Rust tests fail |
| Receive and change addresses swapped | The reference test fails |
| An empty, garbled or missing library file | `check-calls.py` fails |
| A Swift test run with 0, 11, skipped or failed tests, or a result it can't read | `check-tests-ran.py` fails |
| In Swift: a library with a wrong, missing, extra or reordered address, one that refuses everything or nothing, or one that refuses for the wrong reason | The check doesn't pass. These are permanent tests |

## Dependencies

**`uniffi` 0.33.0** (25 November 2026), pinned exactly. It's Mozilla's tool for calling Rust from Swift, chosen in the note. The alternative is writing unsafe code by hand on both sides.

It brings 47 new entries to `Cargo.lock`. Each was at least 14 days old on 20 December, and none is yanked. Three had newer releases that were too new, so they're held back: `indexmap` 2.14.2, `rustc-hash` 2.1.4, `siphasher` 1.0.4. No version already in use changed.

## Security review

None. Findings looked for:
- **Private keys:** no call takes or returns one. A phrase, a `tprv`, an `xprv` and a WIF are refused in all four key places, and no part of them is in the refusal. The parser's own error, which can repeat its input, is dropped.
- **Mainnet:** no call takes a network, and a mainnet key is refused.
- **What's in the library:** no simulated device, card reader, node client, database or generator.
- **The CI job** has read-only permission, uses no secret and publishes nothing. Its one action is pinned by commit.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
