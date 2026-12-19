When the Ledger answers with a status Satkeep doesn't know, as a locked Ledger does, the tool now says what to do. Found in Brent's signet rerun on 18 December: the Ledger had locked itself during a wait.

**Before:**

```text
error: the Ledger refused: Device {
    command: 5,
    status: Unknown,
}
```

**After:**

```text
error: the Ledger gave an answer Satkeep doesn't know, as it does when it's locked: unlock it, open the Bitcoin Test app, and try again
```

## Code

- **`satkeep-ledger`:** a new error, `Error::UnknownAnswer`, for reading the key, registering and signing alike. The CLI shows it as it is, so `satkeep-cli` doesn't change.
- **How it's recognised:** a locked Ledger answers `0x5515` (`SWO_SEC_PIN_15` in Ledger's SDK). async-hwi doesn't list that status, so it becomes `Unknown`, and async-hwi passes it on only as debug text. So Satkeep matches that text. async-hwi is pinned exactly, and the new test fails if the text ever changes.
- **The message doesn't claim the Ledger is locked,** because any other status async-hwi doesn't list arrives the same way.
- **Not changed:** a status async-hwi does list (`SignatureFail`, `ClaNotSupported` and so on) still reads "the Ledger refused: Device { … }".
- **No new dependencies.**

## Tests

- **`crates/satkeep-ledger/tests/locked.rs`, run by a plain `cargo test`:**
  - Reading the key, registering and signing against a locked Ledger each give the new message, and the payment is unchanged.
  - Once it's unlocked, the same connection works.
  - A status async-hwi knows is still `Refused`.
- **Without the fix it fails,** with exactly the text Brent saw (`command: 5`, `status: Unknown`).
- **It isn't Speculos, because Speculos can't be locked.** Its `sys_os_global_pin_is_validated` always answers that the PIN was entered. The test uses a small stand-in on Speculos's port that speaks its protocol and answers `0x5515`, so async-hwi's real code runs.
- **The Speculos tests still run on this PR in CI** (the Ledger workflow). One checks that an altered approval code is still `Refused`.
- **Not tried on a real locked Ledger yet.**

## Checks

- **`cargo test --workspace`** with throwaway regtest nodes: 310 passed, 6 ignored (the Speculos tests, which CI runs, and the 61,320-block test).
- **`cargo clippy -D warnings`** and **`cargo deny check`** pass.

## Security review

**None.** Reviewed with the `/security-review` method. Only the wording of a failure changes:
- **No refusal becomes a success.** The new branch only picks which error is returned. `sign` still works on a copy, so the payment is unchanged, and `register` still returns nothing to save.
- **A device can't use it to show text of its own.** The match is on `Device {` and `status: Unknown,`, which async-hwi writes itself from two numbers, and the new message is fixed text. It shows less of the device's answer than before.
- **The worst a wrong match could do** is suggest unlocking the Ledger when something else is wrong.
- **The test** listens on 127.0.0.1 only, and makes its keys fresh in memory.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
