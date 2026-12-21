# The phone key's lock

How the Satkeep iPhone app keeps the phone key locked to the phone's secure chip: the steps, the byte layout and test vectors. Milestone 3, Part C, step 3. The code is `crates/satkeep-mobile/src/phone_key.rs`, and its tests check it against the vectors below.

**Status: not reviewed.** It's on the outside review's list ([`milestone-1-status.md`](milestone-1-status.md), "Open decisions", item 2), beside the backup format. The app's design note, which says how the app uses it, is in the private app repo for now. Test networks only.

## What it's for

The phone key is the owner's Savings key on their iPhone: 12 BIP39 words, from 16 random bytes. The iPhone's secure chip (the Secure Enclave) can't hold a bitcoin key: it only does P-256, and bitcoin uses secp256k1. What it can do is keep a P-256 key of its own that never leaves it, and use it only after Face ID or the passcode.

So the 16 bytes are locked to that chip key, and kept on the phone. Locking needs only the chip key's public half, so nothing secret passes through Swift when a key is made. Opening needs the chip.

- **The construction is the backup format's second phone** ([`backup-format.md`](backup-format.md), 3.4): a one-time P-256 key, ECDH with the chip's key, HKDF-SHA256, then an AEAD.
- **It's a new use of it.** A backup is opened once, at a restore. The phone key is opened at every use: every check, and from step 5, every payment.
- What the chip gives the phone after Face ID, `Z`, opens the key for good. It's treated like a private key: see "What this doesn't protect against".

## Names

| Name | What it is |
|---|---|
| `c`, `Q` | The chip's P-256 key pair. `c` never leaves the chip. `Q` is written compressed (33 bytes) in the locked key; Swift passes it to Rust uncompressed (65 bytes), as CryptoKit's `x963Representation` gives it |
| `e`, `E` | A one-time P-256 key pair, new for every lock. `e` is wiped after locking; `E` is in the locked key, compressed |
| `Z` | The ECDH shared x-coordinate, 32 bytes: x(`e`·`Q`) when locking, x(`c`·`E`) when opening |
| `K` | The lock key, 32 bytes |
| `W` | The 16 bytes behind the 12 words (BIP39's entropy) |

## Locking

`seal_new_phone_key(Q)`, in Rust:

1. **Checks `Q`:** exactly 65 bytes, starting `04`, a point on P-256. Otherwise `ChipKeyNotReadable`, before any randomness is drawn.
2. **Draws, from the phone's random source, in this order:** `W` (16 bytes), `e` (32 bytes, drawn again if it isn't a valid P-256 key, at most 4 times), and a nonce (12 bytes). Any failure is `RandomFailed`, and nothing is made (see "Randomness").
3. **Derives the public keys** from `W`'s 12 words, with an empty passphrase, at the test-only path `m/87'/1'/0'`: the fingerprint, and the Savings key as `[fingerprint/87'/1'/0']tpub…/<0;1>/*`. This is `satkeep-savings`' `HolderKey`, the same derivation as every other Satkeep key.
4. **`Z`** = x(`e`·`Q`).
5. **`K`** = HKDF-SHA256 with no salt, input `Z`, and info `satkeep/phone-key/v1/lock` ‖ `E` ‖ `Q` (both compressed, 33 bytes each), 32 bytes long.
6. **Seals `W`** with ChaCha20-Poly1305 under `K` and the nonce, with the header (below, magic to Savings key) as associated data.
7. **Wipes** `W`, the words, the seed, `e`, `Z` and `K`, and returns the locked key and the public keys.

## Opening

`check_phone_key(locked, unlock_0, unlock_1, unlock_2, unlock_3, expected)`, in Rust:

1. **Builds `Z`** from the four numbers, straight into a 32-byte buffer that wipes itself. They're 64-bit, big-endian and in order: `unlock_0` is `Z`'s bytes 0 to 7, `unlock_1` is 8 to 15, `unlock_2` is 16 to 23, and `unlock_3` is 24 to 31.
2. **Reads the locked key** (`locked_key_header` does this alone): the layout below, with `Q` and `E` checked as points on P-256.
3. **`K`** from `Z`, `E` and `Q`, as above.
4. **Opens `W`.** A wrong `Z` (another chip's, all zeros, or the numbers in the wrong byte order or the wrong place) or any changed byte fails the tag: `DidNotOpen`.
5. **Derives the public keys from `W`**, and returns them only if they're exactly `expected` and exactly the locked key's own label. Otherwise `KeyDoesNotMatch`.
6. **Wipes** `W`, the words, the seed, `Z` and `K`.

**Why four numbers:** numbers cross from Swift to Rust without a buffer. As bytes, UniFFI would copy `Z` into a Swift array and then a Rust buffer, and free both without wiping them.

**Why `expected`:** anyone with `Q` can lock words of their own to it, and their locked key opens with this phone's chip, with a label that matches its own words. The app keeps the public keys checked when the key was made, and passes them as `expected` at every use. A swapped locked key is refused, however it was made. That holds while the stored public keys are the owner's: the app keeps them in the same Keychain item as the locked key, so whatever can rewrite that item whole, keys and all, can put its own key in place (the app's design note, "What this doesn't protect against"). Checking against public keys held elsewhere, such as the Savings setup the other keys keep, is for the signing calls (step 5).

**Where `Z` comes from:** the chip computes it after Face ID or the passcode, from `E`. Swift first checks that `Q` in the locked key is its own chip key's.

## The layout

All lengths in bytes. The version is 1.

| Offset | Length | Field |
|---|---|---|
| 0 | 4 | Magic, `SKPK` (`534b504b`) |
| 4 | 1 | Version, `01` |
| 5 | 33 | `Q`, compressed |
| 38 | 33 | `E`, compressed |
| 71 | 4 | The fingerprint |
| 75 | 1 | `L`, the Savings key's length, 1 to 255 |
| 76 | `L` | The Savings key, ASCII: `[fingerprint/87'/1'/0']tpub…/<0;1>/*` |
| 76 + `L` | 12 | The nonce |
| 88 + `L` | 32 | `W` sealed: 16 bytes, then the 16-byte tag |

- **The header** is offsets 0 to 76 + `L`: everything before the nonce. It's the associated data, so a change to any of it fails the tag.
- **The fingerprint and the Savings key are a label.** The app never shows an address from them; it uses the public keys stored when the key was made (above).
- **The whole length must be exactly `120 + L`.** Anything else is `LockedKeyNotReadable`.
- **A real one is 259 bytes:** a Savings key is 139 characters.

**Reading, in order:**
1. The magic. If it's missing or the input is shorter than 5 bytes: `LockedKeyNotReadable`.
2. The version. Anything but 1: `LockedKeyVersion`, before the length is checked, since another version may be laid out differently.
3. The length, `L` and the total. Wrong: `LockedKeyNotReadable`.
4. `Q` and `E`: each must start `02` or `03` and be a point on P-256. Otherwise `LockedKeyNotReadable`.
5. The Savings key must be ASCII. Otherwise `LockedKeyNotReadable`.

## Refusals

| Refusal | When |
|---|---|
| `ChipKeyNotReadable` | `Q`, as given to locking, isn't 65 bytes, doesn't start `04`, or isn't a point on P-256 |
| `RandomFailed` | The phone's random source gave an error, or gave 4 one-time keys in a row that weren't valid. Nothing is made |
| `LockedKeyNotReadable` | The locked key isn't the layout above, or its `Q` or `E` isn't a point |
| `LockedKeyVersion` | A version other than 1 |
| `DidNotOpen` | `Z` doesn't open it: another chip's `Z`, all zeros, its numbers in the wrong byte order or place, or changed bytes |
| `KeyDoesNotMatch` | It opened, but its words don't give exactly `expected` and its own label |
| `Other` | Anything else. Not used today |

Each is a fixed name. None repeats what was passed in.

## Randomness

- **One source, the phone's own.** `W`, `e` and the nonce come from `getrandom` 0.4.3, through RustCrypto's `TryCryptoRng` (`getrandom::SysRng`). On an iPhone, `getrandom` 0.4.3 calls Apple's `CCRandomGenerateBytes` (its `src/backends/apple_other.rs`), which draws on iOS's own secure random source. The version is pinned in `Cargo.lock`.
- **It fails closed, with no fallback.** An error is `RandomFailed`, and nothing is made or stored. There's no second source, no retry with something weaker, and nothing taken from the time or the app.
- **Nothing can swap the source in.** `getrandom` uses another source only if the build sets its `getrandom_backend` option. `satkeep-mobile`'s `build.rs` fails the build if it's set, from any place Cargo reads it: Cargo passes the setting to the build script, wherever it came from. `crates/satkeep-mobile/build.sh` also checks the usual places first. CI and the publishing workflow both build through them.
- The bitcoin crates carry an older `getrandom`, 0.2.17, which on an iPhone calls the same `CCRandomGenerateBytes`. The phone key doesn't use it.

## What this doesn't protect against

- **`Z` opens the key for good.** `E` is fixed for each locked key, so `Z` is the same at every use. One leaked copy opens the key from then on, with no Face ID, while the locked key exists. In Swift it lives only in the package's `SatkeepPhoneKey` part, for one call, and is never stored, logged or returned.
- **Locking again after every use** would make each `Z` work once. The app's reviewer said not now: it means a Keychain write at every payment, where a power cut between writes needs care, and it doesn't help against malware that's on the phone at the time. It's a question for the outside review.
- **Copies in memory.**
  - Rust wipes `W`, the words, the seed, `e`, `Z` and `K`.
  - The BIP32 master key isn't wiped: the `bitcoin` crate's `Xpriv` can't be (`satkeep-savings` README).
  - `Z` crosses from Swift as four numbers, so it's never in a buffer that isn't wiped. Copies in registers and on the stack are left: they can't be wiped, and they're short-lived.
  - iOS gives no promise that no other copy remains.
- **Only Swift's choice makes `Q` the chip's.** Rust locks to whatever `Q` it's given.

## Test vectors

Every value here is public, and holds no funds:
- `W` is 16 zero bytes, BIP39's first test vector ("abandon … about").
- The chip's key and the one-time key are the backup format's second-phone vectors (6.1), so `Q`, `E` and `Z` are that section's too.
- The nonce is a simple byte run.

In real use, `e` and the nonce are random every time, and `c` never leaves the chip.

**Inputs.** The chip's secret `c`:

<!-- vector: chip-secret -->
```text
707172737475767778797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f
```

The one-time secret `e`:

<!-- vector: one-time-secret -->
```text
909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf
```

`W`:

<!-- vector: entropy -->
```text
00000000000000000000000000000000
```

The nonce:

<!-- vector: nonce -->
```text
c0c1c2c3c4c5c6c7c8c9cacb
```

**Outputs.** `Q`, as Swift passes it (uncompressed):

<!-- vector: chip-public-key -->
```text
04544bffd77cb94e5707541feed75dea06e44a57751ce22d5a7a5a7af8cc2fefe7
fc57c0024b03db164fe15e26b611b3fa74536561b6924c0660cc30dab7835c70
```

`Z`, which is the backup format's `shared-x`:

<!-- vector: unlock -->
```text
df34e088e7468038458e692af522658cef7d8b85818de34a6eeb5791235f4052
```

The same `Z`, as the four numbers `check_phone_key` takes: `unlock_0` to `unlock_3`, one a line, in hexadecimal:

<!-- vector: unlock-numbers -->
```text
df34e088e7468038
458e692af522658c
ef7d8b85818de34a
6eeb5791235f4052
```

`K`:

<!-- vector: lock-key -->
```text
c3e2a7457232b13bd7646aa717ea81cc0e12ad2ce2c056cc0c709485fd20318c
```

The fingerprint and the Savings key:

<!-- vector: fingerprint -->
```text
73c5da0a
```

<!-- vector: savings-key -->
```text
[73c5da0a/87'/1'/0']tpubDCChhoz5Qdrkn7Z7KXawq6Ad6r3A4MUkCoVTqeWxfTkA6bHNJ3CHUEtALQdkNeixNz4446PcAmw4WKcj3mV2vb29H7sg9EPzbyCU1y2merw/<0;1>/*
```

The locked key, 259 bytes:

<!-- vector: locked-key -->
```text
534b504b0102544bffd77cb94e5707541feed75dea06e44a57751ce22d5a7a5a
7af8cc2fefe703cff1393b518538ef4ce47235c606ebdf7c38765ceb662d2204
3774783dc7147173c5da0a8b5b37336335646130612f3837272f31272f30275d
7470756244434368686f7a355164726b6e375a374b5861777136416436723341
344d556b436f56547165577866546b413662484e4a334348554574414c51646b
4e6569784e7a343434365063416d7734574b636a336d56327662323948377367
3945507a627943553179326d6572772f3c303b313e2f2ac0c1c2c3c4c5c6c7c8
c9cacb2149e9ed609214913e88a3423a3ac160c06e5ce8cfc4c0bd182d10a3e0
5e3dbb
```

**Checked so far in Rust.** The Rust tests make and open exactly these bytes, and check the P-256 half against the backup format's vectors. The Swift package's tests (the next pull request) are to make `Z`, `K` and the seal again with CryptoKit's own P-256, HKDF and ChaCha20-Poly1305, an implementation that shares no code with ours.

## For the outside review

- The construction in this use: opened at every use, with `Z` the same each time.
- HKDF with no salt: `Z` is a fresh ECDH output for each lock, and `E` and `Q` are in the info. The backup format's second phone salts with the wallet id, which the phone key doesn't have.
- The label in the associated data, and refusing anything but the keys stored at creation.
- Whether to lock again after every use.
