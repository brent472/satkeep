//! The phone key's lock: the 16 bytes behind its 12 words, locked to a P-256
//! key that the iPhone's secure chip holds. The layout and every step are in
//! `docs/phone-key-lock.md`; this is that document in code.
//!
//! - Locking needs only the chip key's public half `Q`, so nothing secret
//!   crosses into Swift when a key is made.
//! - Opening needs `Z`, the x-coordinate of the chip's key times `E`, which
//!   the chip gives only after Face ID or the passcode.
//! - Every secret here is wiped when it's dropped. The bitcoin crate's
//!   `Xpriv`, inside `HolderKey`, is the one exception (see the README).

use chacha20poly1305::aead::common::getrandom::SysRng;
use chacha20poly1305::aead::rand_core::TryCryptoRng;
use chacha20poly1305::aead::{Aead, Generate, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use hkdf::Hkdf;
use p256::elliptic_curve::sec1::ToSec1Point;
use satkeep_savings::HolderKey;
use sha2::Sha256;
use zeroize::Zeroizing;

/// The first bytes of every locked key.
pub const MAGIC: &[u8; 4] = b"SKPK";
/// The only version this build reads or makes.
pub const VERSION: u8 = 1;
/// A P-256 public key in SEC1 compressed form.
pub const COMPRESSED_LEN: usize = 33;
/// A P-256 public key in SEC1 uncompressed form: what CryptoKit's
/// `x963Representation` gives.
pub const UNCOMPRESSED_LEN: usize = 65;
/// The unlock, `Z`: a P-256 x-coordinate.
pub const UNLOCK_LEN: usize = 32;
/// BIP39's entropy for 12 words.
pub const ENTROPY_LEN: usize = 16;
const FINGERPRINT_LEN: usize = 4;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
/// Magic, version, `Q`, `E`, fingerprint, the Savings key's length.
const FIXED_HEADER_LEN: usize = 4 + 1 + COMPRESSED_LEN + COMPRESSED_LEN + FINGERPRINT_LEN + 1;
/// The longest Savings key text. A real one is about 140 characters.
const MAX_SAVINGS_KEY_LEN: usize = 255;
/// How many times a one-time key is drawn before giving up. Drawing 32 bytes
/// that aren't a valid P-256 key happens about once in 2^32 draws, so a
/// second failure means the source is broken.
const ONE_TIME_KEY_TRIES: usize = 4;
/// What HKDF's info starts with. `E` and `Q` follow it.
const LOCK_INFO: &[u8] = b"satkeep/phone-key/v1/lock";

/// Why a call refused. A fixed name, never what was passed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockError {
    ChipKeyNotReadable,
    RandomFailed,
    LockedKeyNotReadable,
    LockedKeyVersion,
    DidNotOpen,
    KeyDoesNotMatch,
}

/// The public keys a phone key gives: what Savings needs from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKeys {
    /// 8 lowercase hex digits.
    pub fingerprint: String,
    /// `[fingerprint/87'/1'/0']tpub…/<0;1>/*`, as `savings_addresses` takes it.
    pub savings_key: String,
}

impl PublicKeys {
    fn of(holder: &HolderKey) -> Self {
        let key = holder.public_key(0);
        Self { fingerprint: key.master_fingerprint().to_string(), savings_key: key.to_string() }
    }
}

/// A locked key's public part, read without opening anything. Its `Q` and
/// `E` are what Swift needs to ask the chip; nothing in it is trusted.
pub struct Header<'a> {
    pub chip_key: [u8; COMPRESSED_LEN],
    pub one_time_key: [u8; COMPRESSED_LEN],
    /// The label: the public keys the key says it gives. Bound into the lock,
    /// but never used to show an address.
    pub label: PublicKeys,
    /// Everything the cipher binds in: magic to the Savings key.
    aad: &'a [u8],
    nonce: [u8; NONCE_LEN],
    sealed: &'a [u8],
}

/// Reads a locked key's layout. Refuses anything that isn't exactly one, or
/// whose `Q` or `E` isn't a P-256 point.
pub fn read(locked: &[u8]) -> Result<Header<'_>, LockError> {
    if locked.len() < MAGIC.len() + 1 || &locked[..MAGIC.len()] != MAGIC {
        return Err(LockError::LockedKeyNotReadable);
    }
    if locked[MAGIC.len()] != VERSION {
        return Err(LockError::LockedKeyVersion);
    }
    if locked.len() < FIXED_HEADER_LEN {
        return Err(LockError::LockedKeyNotReadable);
    }
    let key_len = usize::from(locked[FIXED_HEADER_LEN - 1]);
    let aad_len = FIXED_HEADER_LEN + key_len;
    if key_len == 0 || locked.len() != aad_len + NONCE_LEN + ENTROPY_LEN + TAG_LEN {
        return Err(LockError::LockedKeyNotReadable);
    }
    let field = |from: usize, len: usize| &locked[from..from + len];
    let chip_key: [u8; COMPRESSED_LEN] = field(5, COMPRESSED_LEN).try_into().expect("33 bytes");
    let one_time_key: [u8; COMPRESSED_LEN] = field(38, COMPRESSED_LEN).try_into().expect("33 bytes");
    point(&chip_key)?;
    point(&one_time_key)?;
    let fingerprint = hex(field(71, FINGERPRINT_LEN));
    let savings_key = std::str::from_utf8(field(FIXED_HEADER_LEN, key_len))
        .ok()
        .filter(|text| text.is_ascii())
        .ok_or(LockError::LockedKeyNotReadable)?
        .to_owned();
    Ok(Header {
        chip_key,
        one_time_key,
        label: PublicKeys { fingerprint, savings_key },
        aad: &locked[..aad_len],
        nonce: field(aad_len, NONCE_LEN).try_into().expect("12 bytes"),
        sealed: &locked[aad_len + NONCE_LEN..],
    })
}

/// A compressed P-256 point, checked: the prefix, and that it's on the curve.
fn point(bytes: &[u8; COMPRESSED_LEN]) -> Result<p256::PublicKey, LockError> {
    if !matches!(bytes[0], 2 | 3) {
        return Err(LockError::LockedKeyNotReadable);
    }
    p256::PublicKey::from_sec1_bytes(bytes).map_err(|_| LockError::LockedKeyNotReadable)
}

/// A new phone key, locked to the chip key `chip_key` (65 bytes,
/// uncompressed), with the phone's own random source. Returns the locked key
/// and its public keys. The 12 words never leave this function.
pub fn seal_new(chip_key: &[u8]) -> Result<(Vec<u8>, PublicKeys), LockError> {
    seal_new_with(chip_key, &mut SysRng)
}

/// [`seal_new`] with a given random source, so tests can give it one that
/// fails, or fixed bytes for the published vectors.
pub fn seal_new_with<R: TryCryptoRng + ?Sized>(
    chip_key: &[u8],
    random: &mut R,
) -> Result<(Vec<u8>, PublicKeys), LockError> {
    if chip_key.len() != UNCOMPRESSED_LEN || chip_key[0] != 4 {
        return Err(LockError::ChipKeyNotReadable);
    }
    let chip = p256::PublicKey::from_sec1_bytes(chip_key).map_err(|_| LockError::ChipKeyNotReadable)?;
    let mut entropy = Zeroizing::new([0u8; ENTROPY_LEN]);
    random.try_fill_bytes(entropy.as_mut()).map_err(|_| LockError::RandomFailed)?;
    let one_time = one_time_key(random)?;
    let nonce = <[u8; NONCE_LEN]>::try_generate_from_rng(random).map_err(|_| LockError::RandomFailed)?;
    Ok(seal(&entropy, &chip, &one_time, &nonce))
}

/// A one-time P-256 key, new for every lock.
fn one_time_key<R: TryCryptoRng + ?Sized>(random: &mut R) -> Result<p256::SecretKey, LockError> {
    for _ in 0..ONE_TIME_KEY_TRIES {
        let mut bytes = Zeroizing::new([0u8; 32]);
        random.try_fill_bytes(bytes.as_mut()).map_err(|_| LockError::RandomFailed)?;
        let candidate: Zeroizing<p256::FieldBytes> = Zeroizing::new((*bytes).into());
        if let Ok(key) = p256::SecretKey::from_bytes(&candidate) {
            return Ok(key);
        }
    }
    Err(LockError::RandomFailed)
}

/// The lock itself, from every input: `docs/phone-key-lock.md`, "Locking".
pub fn seal(
    entropy: &[u8; ENTROPY_LEN],
    chip: &p256::PublicKey,
    one_time: &p256::SecretKey,
    nonce: &[u8; NONCE_LEN],
) -> (Vec<u8>, PublicKeys) {
    let holder = HolderKey::from_entropy(entropy);
    let keys = PublicKeys::of(&holder);
    drop(holder);
    let chip_key = compressed(chip);
    let one_time_key = compressed(&one_time.public_key());
    let scalar = Zeroizing::new(one_time.to_nonzero_scalar());
    let shared = p256::ecdh::diffie_hellman(&*scalar, chip.as_affine());
    let lock_key = lock_key(shared.raw_secret_bytes().as_ref(), &one_time_key, &chip_key);

    let fingerprint = unhex_fingerprint(&keys.fingerprint);
    let savings_key = keys.savings_key.as_bytes();
    assert!(!savings_key.is_empty() && savings_key.len() <= MAX_SAVINGS_KEY_LEN, "a Savings key is 1 to 255 bytes");
    let mut out = Vec::with_capacity(FIXED_HEADER_LEN + savings_key.len() + NONCE_LEN + ENTROPY_LEN + TAG_LEN);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&chip_key);
    out.extend_from_slice(&one_time_key);
    out.extend_from_slice(&fingerprint);
    out.push(u8::try_from(savings_key.len()).expect("checked: at most 255"));
    out.extend_from_slice(savings_key);
    let sealed = cipher(&lock_key)
        .encrypt(&Nonce::from(*nonce), Payload { msg: entropy.as_slice(), aad: &out })
        .expect("ChaCha20-Poly1305 encryption of 16 bytes can't fail");
    out.extend_from_slice(nonce);
    out.extend_from_slice(&sealed);
    (out, keys)
}

/// The chip's answer `Z` from the four numbers Swift passes it as:
/// big-endian, in order, so `unlock_0` is bytes 0 to 7. Built straight into
/// a buffer that's wiped when it's dropped.
pub fn unlock_bytes(unlock_0: u64, unlock_1: u64, unlock_2: u64, unlock_3: u64) -> Zeroizing<[u8; UNLOCK_LEN]> {
    let mut unlock = Zeroizing::new([0u8; UNLOCK_LEN]);
    unlock[0..8].copy_from_slice(&unlock_0.to_be_bytes());
    unlock[8..16].copy_from_slice(&unlock_1.to_be_bytes());
    unlock[16..24].copy_from_slice(&unlock_2.to_be_bytes());
    unlock[24..32].copy_from_slice(&unlock_3.to_be_bytes());
    unlock
}

/// Opens `locked` with the chip's answer `unlock` and returns its public
/// keys, only if they're exactly `expected` and its own label.
pub fn check(locked: &[u8], unlock: &[u8; UNLOCK_LEN], expected: &PublicKeys) -> Result<PublicKeys, LockError> {
    let header = read(locked)?;
    let lock_key = lock_key(unlock, &header.one_time_key, &header.chip_key);
    let opened = Zeroizing::new(
        cipher(&lock_key)
            .decrypt(&Nonce::from(header.nonce), Payload { msg: header.sealed, aad: header.aad })
            .map_err(|_| LockError::DidNotOpen)?,
    );
    let entropy: &[u8; ENTROPY_LEN] = opened.as_slice().try_into().map_err(|_| LockError::DidNotOpen)?;
    let keys = PublicKeys::of(&HolderKey::from_entropy(entropy));
    if keys != *expected || keys != header.label {
        return Err(LockError::KeyDoesNotMatch);
    }
    Ok(keys)
}

/// HKDF-SHA256 of `Z`, with no salt, bound to `E` and `Q`.
fn lock_key(
    unlock: &[u8],
    one_time_key: &[u8; COMPRESSED_LEN],
    chip_key: &[u8; COMPRESSED_LEN],
) -> Zeroizing<[u8; 32]> {
    let mut key = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(None, unlock)
        .expand_multi_info(&[LOCK_INFO, one_time_key, chip_key], key.as_mut())
        .expect("32 bytes is a valid HKDF-SHA256 length");
    key
}

fn cipher(key: &[u8; 32]) -> ChaCha20Poly1305 {
    ChaCha20Poly1305::new_from_slice(key).expect("a 32-byte key")
}

pub fn compressed(key: &p256::PublicKey) -> [u8; COMPRESSED_LEN] {
    key.to_sec1_point(true).as_bytes().try_into().expect("a compressed P-256 point is 33 bytes")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex_fingerprint(text: &str) -> [u8; FINGERPRINT_LEN] {
    let mut out = [0u8; FINGERPRINT_LEN];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("a fingerprint is 8 hex digits");
    }
    out
}

#[cfg(test)]
mod tests;
