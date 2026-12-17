## pin-project-lite 0.2.19, and its deny.toml entry removed

`pin-project-lite` moves from 0.2.17 to **0.2.19** in `Cargo.lock` and `fuzz/Cargo.lock`. The `deny.toml` entry that allowed the yanked 0.2.17 is removed, as #44 planned.

- **Why:** every release before 0.2.19 is yanked. 0.2.19 came out on 2 December 2026, so it's 14 days old today.
- **What it is:** a macro-only crate (no build script, no new dependencies). It reaches the build through `tokio` and `futures-util`, both via the Ledger code (`async-hwi`). We don't use it directly.
- **What changed upstream** (its changelog, and a diff of the two crates' `src/`): 0.2.19 only rejects more misuse in the macro's input (`project_replace` together with `PinnedDrop`, a handwritten `Drop` hidden by `cfg`, and an always-unsized type in the `Drop` check). It doesn't change what correct code expands to. Its only other manifest change is a dev-dependency.

### Checks

- `cargo deny check`: advisories, bans, licences and sources all **ok**.
- `cargo build --workspace --all-targets --locked`, `cargo test --workspace --lib --locked` and clippy on the fuzz crate all pass.

### Security review

**None.** A security review of the diff (`/security-review`): two lock-file lines in each lock file, and one ignore entry removed from `deny.toml`. Removing the entry makes `cargo deny` stricter, and the new version is from crates.io with its checksum in the lock file. The source diff from 0.2.17 adds only stricter checks on the macro's input.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
