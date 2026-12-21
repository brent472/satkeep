# Code scanning (CodeQL)

GitHub's code scanning reads the repo's code for security mistakes: secrets in logs, weak or fixed keys, unsafe use of untrusted input. It runs on every pull request, on `main`, and once a week. Its alerts are under the repo's **Security** tab.

Written 20 December 2026, when Swift was added. The Swift package will hold the phone key's Secure Enclave and Face ID code (Milestone 3, Part C, step 3), so it's scanned before any Swift handles a key.

## Why the repo has its own workflow

Until now GitHub's **default setup** scanned the repo: no workflow file, with GitHub choosing the languages and how to build them. It scanned Rust, Python and the workflows (`actions`).

After the Swift package arrived (#59), default setup tried Swift too, and couldn't build it:

> error: local binary target 'satkeep_mobileFFI' at '…/crates/satkeep-mobile/swift/build/SatkeepMobileFFI.xcframework' does not contain a binary artifact.

That's expected: the package uses the library that `build.sh` makes first, and default setup can't run `build.sh`. So GitHub turned Swift off again ([run 50673190901](https://github.com/brent472/satkeep/actions/runs/50673190901), 20 December 2026).

Default setup can't be given build steps. Only a workflow of our own (**advanced setup**) can. And GitHub doesn't take a workflow's CodeQL results while default setup is on, for any language. This PR's first run showed it:

> CodeQL analyses from advanced configurations cannot be processed when the default setup is enabled

So [`codeql.yml`](../.github/workflows/codeql.yml) scans all four languages, and default setup is turned off.

## What it scans

| Job | Runner | How |
| --- | --- | --- |
| Scan rust, Scan python, Scan actions | Ubuntu | Read from the source, with nothing built (`build-mode: none`), as default setup did |
| Scan swift | Mac (`macos-26`) | `build.sh` makes the library first, the same script as CI's Mac job. Then CodeQL watches the package compile for a real iPhone (`xcodebuild`, arm64 only, no signing), and reads every Swift file the compiler reads |

- **Every Swift file must be read.** A scan that read no Swift would pass with no alerts. A step after the scan, [`check_swift_scanned.py`](../.github/scripts/check_swift_scanned.py), fails unless every `.swift` file under the package's `Sources/` is in the scan's copy of what it read, the generated `satkeep_mobile.swift` included. Its tests run in CI's build job. Results are uploaded only after it passes: a scan that missed a file would otherwise mark that file's alerts as fixed.
- **Only what the app gets.** The tests in `swift/Tests` aren't compiled for the iPhone, so they aren't scanned. Nothing in them reaches the app.
- **The queries:** `security-extended`, for every language. Default setup used the smaller `default` set. The extended set adds lower-confidence and lower-severity checks, so the first run on `main` may raise alerts that default setup never showed, on code that hasn't changed. Each is looked at like any other alert.
- **Permissions:** each job can read the repo and write scan results (`contents: read`, `security-events: write`), nothing else. The checkout keeps no token. Nothing secret is used.
- **Cost:** none. Standard runners, the Mac included, are free for public repos.

## Settings Brent changes

### 1. Switch to advanced setup (needed, before merging)

On GitHub: the repo's **Settings**, then **Advanced Security** (under "Security"), then the **CodeQL analysis** row. Open its **⋯** menu, choose **Switch to advanced**, then **Disable CodeQL** in the window that opens.

GitHub then offers a workflow file to commit. **Don't commit it:** `codeql.yml` from this pull request replaces it.

- **Do it just before merging.** Between the two, nothing scans `main`.
- **Until it's done,** every scan job on this pull request fails at its last step, because GitHub refuses the results. That's the error quoted above, not a fault in the scan. Each job's log still shows the scan itself running.
- **After merging,** `main`'s first run becomes what pull requests are compared against. A pull request opened before that finishes shows the summary **CodeQL** check as neutral ("configuration not found"), as #4 did; push to it again once `main` has run.

### 2. Make the scans required (recommended)

On GitHub: **Settings**, then **Rules**, **Rulesets**, and **Protect main**, the ruleset that already protects `main`.

- Under **Require status checks to pass**, add **Scan swift**, beside the Mac job that's already required. Add **Scan rust**, **Scan python** and **Scan actions** the same way.
- Turn on **Require code scanning results**, with tool **CodeQL**, security alerts at **High or higher** and other alerts at **Errors**. A pull request that adds such an alert then can't merge until it's fixed or dismissed with a reason.

Both can wait until the first run on `main` has passed, so `main` isn't blocked by an old alert.

**What the rule can't do.** A pull request runs its own copy of `codeql.yml`. So one that changes the workflow can scan less, and then pass the rule. Default setup couldn't be changed that way. Results from a pull request never touch `main`'s alerts, and its token can't write to the repo, so the rule is only as strong as the review of changes under `.github/`. Every pull request is already reviewed before Brent merges it; a change to `.github/` needs the same care as a change to the wallet's rules.

### Nothing else

No secrets, tokens or environments.

## What isn't scanned

- **The app's own code** in the private repo `brent472/satkeep-private`: the TypeScript screens and the thin Expo bridge. GitHub scans private repos only with its paid Code Security, and the private repo doesn't have it. The reviewer already asked for every piece of Swift that touches a key (the Secure Enclave, Face ID and NFC code) to live here, in the package (the app repo's `docs/app-wallet-rules.md`, decision 3a), so it's built, tested and scanned here. The app repo keeps a bridge that holds no rules and no key handling.
- **Code CodeQL can't see:** what the Rust compiler and the published crates do inside the library. `cargo deny check` covers the crates' advisories and licences, and the tests cover the rules.

## Assumptions

- `github/codeql-action` is pinned by commit to v4.39.5 (24 November 2026), the newest release at least 14 days old. v4.39.6 and v4.39.7 are newer than that.
- CodeQL reads Swift 5.4 to 6.3 ([CodeQL's supported languages](https://codeql.github.com/docs/codeql-overview/supported-languages-and-frameworks/)), on a Mac only. The Swift job prints which Swift the runner has; if Xcode moves past what CodeQL reads, the scan stops reading files, and the check above fails rather than pass empty.
- The check relies on CodeQL keeping a copy of every file it read in the database's `src.zip`, under the file's full path. If a later CodeQL stops doing that, the check fails; it never passes.
