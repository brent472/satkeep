//! The phone key's lock: every allowed path works, and every forbidden one
//! is refused. Keys are made fresh in each test, except the published
//! vectors in docs/phone-key-lock.md, whose words are BIP39's public
//! "abandon … about". Nothing is printed, and failures use assert!, not
//! assert_eq!, wherever a value is secret.

use super::*;
use chacha20poly1305::aead::rand_core::TryRng;
use p256::elliptic_curve::sec1::ToSec1Point;
use satkeep_savings::contains_recovery_phrase;

/// A software P-256 key standing in for the secure chip's.
struct Chip(p256::SecretKey);

impl Chip {
    fn new() -> Self {
        Self(fresh_key())
    }

    /// `Q` as CryptoKit gives it: 65 bytes, uncompressed.
    fn public(&self) -> Vec<u8> {
        self.0.public_key().to_sec1_point(false).as_bytes().to_vec()
    }

    /// What the chip gives after Face ID: the x-coordinate of its key times
    /// `E`.
    fn unlock(&self, locked: &[u8]) -> Zeroizing<[u8; UNLOCK_LEN]> {
        let header = read(locked).unwrap();
        let e = p256::PublicKey::from_sec1_bytes(&header.one_time_key).unwrap();
        let shared = p256::ecdh::diffie_hellman(self.0.to_nonzero_scalar(), e.as_affine());
        Zeroizing::new((*shared.raw_secret_bytes()).into())
    }
}

fn fresh_nonce() -> [u8; NONCE_LEN] {
    <[u8; NONCE_LEN]>::generate()
}

fn fresh_key() -> p256::SecretKey {
    one_time_key(&mut SysRng).unwrap()
}

fn new_key(chip: &Chip) -> (Vec<u8>, PublicKeys) {
    seal_new(&chip.public()).unwrap()
}

/// A random source that always fails.
struct Broken;

#[derive(Debug)]
struct BrokenError;

impl std::fmt::Display for BrokenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("broken")
    }
}

impl std::error::Error for BrokenError {}

impl TryRng for Broken {
    type Error = BrokenError;
    fn try_next_u32(&mut self) -> Result<u32, BrokenError> {
        Err(BrokenError)
    }
    fn try_next_u64(&mut self) -> Result<u64, BrokenError> {
        Err(BrokenError)
    }
    fn try_fill_bytes(&mut self, _: &mut [u8]) -> Result<(), BrokenError> {
        Err(BrokenError)
    }
}

impl TryCryptoRng for Broken {}

/// A source that gives fixed bytes, then fails: for the published vectors,
/// and to fail partway through.
struct Fixed(Vec<u8>);

impl TryRng for Fixed {
    type Error = BrokenError;
    fn try_next_u32(&mut self) -> Result<u32, BrokenError> {
        Err(BrokenError)
    }
    fn try_next_u64(&mut self) -> Result<u64, BrokenError> {
        Err(BrokenError)
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), BrokenError> {
        if self.0.len() < dst.len() {
            return Err(BrokenError);
        }
        let rest = self.0.split_off(dst.len());
        dst.copy_from_slice(&self.0);
        self.0 = rest;
        Ok(())
    }
}

impl TryCryptoRng for Fixed {}

/// The phone's own source, except that one draw fails: the first, second
/// or third (the words, the one-time key, the nonce).
struct FailsOnce {
    draw: usize,
    fail_at: usize,
}

impl TryRng for FailsOnce {
    type Error = BrokenError;
    fn try_next_u32(&mut self) -> Result<u32, BrokenError> {
        Err(BrokenError)
    }
    fn try_next_u64(&mut self) -> Result<u64, BrokenError> {
        Err(BrokenError)
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), BrokenError> {
        self.draw += 1;
        if self.draw - 1 == self.fail_at {
            return Err(BrokenError);
        }
        SysRng.try_fill_bytes(dst).map_err(|_| BrokenError)
    }
}

impl TryCryptoRng for FailsOnce {}

// ------------------------------------------------------ allowed paths ----

#[test]
fn a_new_key_opens_with_its_chips_answer_and_gives_its_public_keys() {
    let chip = Chip::new();
    let (locked, keys) = new_key(&chip);
    assert_eq!(check(&locked, &chip.unlock(&locked), &keys), Ok(keys.clone()));
    assert_eq!(keys.fingerprint.len(), 8);
    assert!(keys.savings_key.starts_with(&format!("[{}/87'/1'/0']tpub", keys.fingerprint)), "{}", keys.savings_key);
    assert!(keys.savings_key.ends_with("/<0;1>/*"));
}

#[test]
fn the_header_gives_the_chips_key_and_the_one_time_key() {
    let chip = Chip::new();
    let (locked, keys) = new_key(&chip);
    let header = read(&locked).unwrap();
    assert_eq!(header.chip_key, compressed(&chip.0.public_key()));
    assert!(matches!(header.one_time_key[0], 2 | 3));
    assert_eq!(header.label, keys);
}

#[test]
fn every_lock_has_its_own_one_time_key_and_nonce() {
    let chip = Chip::new();
    let (first, _) = new_key(&chip);
    let (second, _) = new_key(&chip);
    let (a, b) = (read(&first).unwrap(), read(&second).unwrap());
    assert_ne!(a.one_time_key, b.one_time_key);
    assert_ne!(a.nonce, b.nonce);
    assert_ne!(a.label, b.label, "two new keys are two different keys");
}

#[test]
fn the_same_words_locked_twice_share_no_one_time_key_or_nonce() {
    let chip = Chip::new();
    let entropy = [7u8; ENTROPY_LEN];
    let public = chip.0.public_key();
    let (first, keys) = seal(&entropy, &public, &fresh_key(), &fresh_nonce());
    let (second, again) = seal(&entropy, &public, &fresh_key(), &fresh_nonce());
    assert_eq!(keys, again);
    assert_ne!(read(&first).unwrap().one_time_key, read(&second).unwrap().one_time_key);
    assert_eq!(check(&second, &chip.unlock(&second), &keys), Ok(keys));
}

// ---------------------------------------------------- forbidden paths ----

#[test]
fn another_chips_answer_does_not_open_it() {
    let (chip, other) = (Chip::new(), Chip::new());
    let (locked, keys) = new_key(&chip);
    let (other_locked, _) = new_key(&other);
    // The other chip's answer for this key's E, and for its own key.
    let header = read(&locked).unwrap();
    let e = p256::PublicKey::from_sec1_bytes(&header.one_time_key).unwrap();
    let wrong = p256::ecdh::diffie_hellman(other.0.to_nonzero_scalar(), e.as_affine());
    assert_eq!(check(&locked, &(*wrong.raw_secret_bytes()).into(), &keys), Err(LockError::DidNotOpen));
    assert_eq!(check(&locked, &other.unlock(&other_locked), &keys), Err(LockError::DidNotOpen));
}

#[test]
fn an_answer_of_all_zeros_or_with_one_changed_bit_does_not_open_it() {
    let chip = Chip::new();
    let (locked, keys) = new_key(&chip);
    let right = chip.unlock(&locked);
    assert_eq!(check(&locked, &unlock_bytes(0, 0, 0, 0), &keys), Err(LockError::DidNotOpen));
    for i in 0..UNLOCK_LEN {
        let mut wrong = right.clone();
        wrong[i] ^= 1;
        assert_eq!(check(&locked, &wrong, &keys), Err(LockError::DidNotOpen), "byte {i}");
    }
}

#[test]
fn one_changed_byte_anywhere_is_refused() {
    let chip = Chip::new();
    let (locked, keys) = new_key(&chip);
    let unlock = chip.unlock(&locked);
    for i in 0..locked.len() {
        for flip in [0x01u8, 0x80] {
            let mut changed = locked.clone();
            changed[i] ^= flip;
            // With the answer the chip gives for the changed E, too: a
            // changed E is a different lock.
            let result = check(&changed, &unlock, &keys);
            assert!(result.is_err(), "byte {i} changed by {flip:#x} was accepted");
        }
    }
}

#[test]
fn a_changed_label_is_refused_even_with_the_right_answer() {
    let chip = Chip::new();
    let (locked, keys) = new_key(&chip);
    let unlock = chip.unlock(&locked);
    let header = read(&locked).unwrap();
    let at = header.aad.len() - 1;
    let mut changed = locked.clone();
    changed[at] = if changed[at] == b'*' { b'+' } else { b'*' };
    assert_eq!(check(&changed, &unlock, &keys), Err(LockError::DidNotOpen));
}

#[test]
fn a_whole_key_made_for_other_words_and_this_chip_opens_but_is_refused() {
    // Someone with the chip's public key can lock their own words to it.
    // It opens, and its own label matches its own words: only the keys
    // stored at creation catch it.
    let chip = Chip::new();
    let (_, ours) = new_key(&chip);
    let (theirs, their_keys) = new_key(&chip);
    assert_ne!(ours, their_keys);
    assert_eq!(check(&theirs, &chip.unlock(&theirs), &ours), Err(LockError::KeyDoesNotMatch));
    assert_eq!(check(&theirs, &chip.unlock(&theirs), &their_keys), Ok(their_keys));
}

#[test]
fn a_label_that_isnt_its_own_words_is_refused() {
    // The right words, sealed properly under a label that's another key's:
    // built by hand, with the right answer. Only the label is wrong.
    let chip = Chip::new();
    let (_, other) = new_key(&chip);
    let entropy = Zeroizing::new([9u8; ENTROPY_LEN]);
    let (locked, ours) = seal(&entropy, &chip.0.public_key(), &fresh_key(), &fresh_nonce());
    let header = read(&locked).unwrap();
    let mut forged = header.aad[..FIXED_HEADER_LEN - 1 - FINGERPRINT_LEN].to_vec();
    forged.extend_from_slice(&unhex_fingerprint(&other.fingerprint));
    forged.push(other.savings_key.len() as u8);
    forged.extend_from_slice(other.savings_key.as_bytes());
    let one_time_key = header.one_time_key;
    let shared = chip.unlock(&locked);
    let key = lock_key(shared.as_slice(), &one_time_key, &header.chip_key);
    let sealed =
        cipher(&key).encrypt(&Nonce::from([4; NONCE_LEN]), Payload { msg: entropy.as_slice(), aad: &forged }).unwrap();
    forged.extend_from_slice(&[4; NONCE_LEN]);
    forged.extend_from_slice(&sealed);
    assert_eq!(check(&forged, &shared, &ours), Err(LockError::KeyDoesNotMatch));
}

#[test]
fn another_version_is_refused_by_name() {
    let chip = Chip::new();
    let (mut locked, keys) = new_key(&chip);
    for version in [0u8, 2, 255] {
        locked[4] = version;
        assert!(matches!(read(&locked), Err(LockError::LockedKeyVersion)));
        assert_eq!(check(&locked, &UNLOCK_ANY, &keys), Err(LockError::LockedKeyVersion));
    }
}

/// Any 32 bytes: for refusals that come before the unlock is used.
const UNLOCK_ANY: [u8; UNLOCK_LEN] = [0x55; UNLOCK_LEN];

#[test]
fn locked_keys_of_the_wrong_shape_are_refused() {
    let chip = Chip::new();
    let (locked, keys) = new_key(&chip);
    let mut cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"SKP".to_vec(),
        b"SKPK".to_vec(),
        locked[..locked.len() - 1].to_vec(),
        [locked.as_slice(), &[0]].concat(),
        [b"SKPX".as_slice(), &locked[4..]].concat(),
    ];
    // A Savings key length of 0, and one longer than what's there.
    for length in [0u8, 255] {
        let mut changed = locked.clone();
        changed[FIXED_HEADER_LEN - 1] = length;
        cases.push(changed);
    }
    // Q and E that aren't points: an uncompressed prefix, an x with no
    // point on the curve, and the point at infinity's 0 padded out.
    for at in [5, 38] {
        for bad in [[4u8; 33], not_on_curve(), [0u8; 33]] {
            let mut changed = locked.clone();
            changed[at..at + 33].copy_from_slice(&bad);
            cases.push(changed);
        }
    }
    for case in cases {
        assert!(matches!(read(&case), Err(LockError::LockedKeyNotReadable)), "{} bytes read", case.len());
        assert_eq!(check(&case, &UNLOCK_ANY, &keys), Err(LockError::LockedKeyNotReadable));
    }
}

/// A compressed encoding whose x has no point on P-256.
fn not_on_curve() -> [u8; 33] {
    (0u8..=255)
        .map(|x| {
            let mut bytes = [0u8; 33];
            bytes[0] = 2;
            bytes[32] = x;
            bytes
        })
        .find(|bytes| p256::PublicKey::from_sec1_bytes(bytes).is_err())
        .expect("about half of all x have no point")
}

#[test]
fn a_chip_key_that_isnt_a_point_is_refused() {
    let chip = Chip::new();
    let good = chip.public();
    let mut not_on_curve = good.clone();
    not_on_curve[64] ^= 1;
    let compressed_form = compressed(&chip.0.public_key()).to_vec();
    let mut wrong_prefix = good.clone();
    wrong_prefix[0] = 2;
    for bad in [
        Vec::new(),
        vec![0u8],
        vec![0u8; 65],
        vec![4u8; 65],
        not_on_curve,
        compressed_form,
        wrong_prefix,
        good[..64].to_vec(),
    ] {
        assert!(matches!(seal_new(&bad), Err(LockError::ChipKeyNotReadable)), "{} bytes accepted", bad.len());
    }
}

#[test]
fn a_random_source_that_fails_makes_nothing() {
    let chip = Chip::new();
    assert!(matches!(seal_new_with(&chip.public(), &mut Broken), Err(LockError::RandomFailed)));
    // Failing after the words, and after the one-time key.
    for given in [ENTROPY_LEN, ENTROPY_LEN + 32] {
        let mut source = Fixed(vec![0x42; given]);
        assert!(matches!(seal_new_with(&chip.public(), &mut source), Err(LockError::RandomFailed)));
    }
    // One failed draw, with every other one fine, is enough.
    for fail_at in 0..3 {
        let mut source = FailsOnce { draw: 0, fail_at };
        assert!(matches!(seal_new_with(&chip.public(), &mut source), Err(LockError::RandomFailed)), "draw {fail_at}");
    }
    // A source that only ever gives bytes that aren't a P-256 key.
    let mut source = Fixed([vec![0x42; ENTROPY_LEN], vec![0xff; 32 * ONE_TIME_KEY_TRIES], vec![0; NONCE_LEN]].concat());
    assert!(matches!(seal_new_with(&chip.public(), &mut source), Err(LockError::RandomFailed)));
    // The chip key is checked first, so a bad one never draws randomness.
    assert!(matches!(seal_new_with(&[0u8; 65], &mut Broken), Err(LockError::ChipKeyNotReadable)));
}

#[test]
fn the_locked_key_holds_neither_the_bytes_nor_the_words() {
    let chip = Chip::new();
    let entropy = [0x5au8; ENTROPY_LEN];
    let (locked, keys) = seal(&entropy, &chip.0.public_key(), &fresh_key(), &fresh_nonce());
    assert!(!locked.windows(ENTROPY_LEN).any(|w| w == entropy), "the 16 bytes are in the locked key");
    assert!(!contains_recovery_phrase(&String::from_utf8_lossy(&locked)));
    assert!(!contains_recovery_phrase(&format!("{keys:?}")));
}

// ------------------------------------------------- published vectors ----

fn spec() -> String {
    include_str!("../../../../docs/phone-key-lock.md").replace("\r\n", "\n")
}

/// The hex in the code block after `<!-- vector: name -->`, spaces and
/// line breaks removed.
fn vector(spec: &str, name: &str) -> Vec<u8> {
    let marker = format!("<!-- vector: {name} -->");
    let after = &spec[spec.find(&marker).unwrap_or_else(|| panic!("no vector {name}")) + marker.len()..];
    let start = after.find("```text\n").unwrap() + "```text\n".len();
    let text: String = after[start..start + after[start..].find("```").unwrap()].split_whitespace().collect();
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

/// The four numbers `Z` crosses as, from the block's four lines.
fn vector_numbers(spec: &str) -> [u64; 4] {
    let lines: Vec<u64> =
        vector_text(spec, "unlock-numbers").lines().map(|line| u64::from_str_radix(line, 16).unwrap()).collect();
    lines.try_into().unwrap()
}

fn vector_text(spec: &str, name: &str) -> String {
    let marker = format!("<!-- vector: {name} -->");
    let after = &spec[spec.find(&marker).unwrap_or_else(|| panic!("no vector {name}")) + marker.len()..];
    let start = after.find("```text\n").unwrap() + "```text\n".len();
    after[start..start + after[start..].find("```").unwrap()].trim().to_owned()
}

#[test]
fn the_published_vectors_are_made_and_opened_exactly() {
    let spec = &spec();
    let chip =
        Chip(p256::SecretKey::from_bytes(&<[u8; 32]>::try_from(vector(spec, "chip-secret")).unwrap().into()).unwrap());
    let entropy: [u8; ENTROPY_LEN] = vector(spec, "entropy").try_into().unwrap();
    let one_time =
        p256::SecretKey::from_bytes(&<[u8; 32]>::try_from(vector(spec, "one-time-secret")).unwrap().into()).unwrap();
    let nonce: [u8; NONCE_LEN] = vector(spec, "nonce").try_into().unwrap();

    // The P-256 half is the backup format's second-phone vectors: the same
    // two secrets give the same Q, E and Z (docs/backup-format.md, 6.1).
    let backup = include_str!("../../../../docs/backup-format.md").replace("\r\n", "\n");
    let backup_vector = |name: &str| vector(&backup, name);
    assert!(chip.public() == vector(spec, "chip-public-key"), "Q, uncompressed, isn't the spec's");
    assert!(
        compressed(&chip.0.public_key()).to_vec() == backup_vector("phone-public-key"),
        "Q isn't the backup format's"
    );
    assert!(
        compressed(&one_time.public_key()).to_vec() == backup_vector("ephemeral-key"),
        "E isn't the backup format's"
    );
    let shared = p256::ecdh::diffie_hellman(one_time.to_nonzero_scalar(), chip.0.public_key().as_affine());
    assert!(shared.raw_secret_bytes().to_vec() == backup_vector("shared-x"), "Z isn't the backup format's");
    assert!(shared.raw_secret_bytes().to_vec() == vector(spec, "unlock"), "Z isn't the spec's");

    let key = lock_key(&vector(spec, "unlock"), &compressed(&one_time.public_key()), &compressed(&chip.0.public_key()));
    assert!(key.to_vec() == vector(spec, "lock-key"), "the lock key isn't the spec's");

    // Through the call's own path: the source gives the words' bytes, the
    // one-time key and the nonce, in that order.
    let mut source = Fixed([entropy.as_slice(), &vector(spec, "one-time-secret"), &nonce].concat());
    let (locked, keys) = seal_new_with(&chip.public(), &mut source).unwrap();
    assert!(locked == vector(spec, "locked-key"), "the locked key isn't the spec's bytes");
    assert_eq!(keys.fingerprint, vector_text(spec, "fingerprint"));
    assert_eq!(keys.savings_key, vector_text(spec, "savings-key"));
    assert_eq!(check(&vector(spec, "locked-key"), &chip.unlock(&locked), &keys), Ok(keys));
}

#[test]
fn the_vectors_four_numbers_open_it_only_big_endian_and_in_order() {
    let spec = &spec();
    let locked = vector(spec, "locked-key");
    let keys =
        PublicKeys { fingerprint: vector_text(spec, "fingerprint"), savings_key: vector_text(spec, "savings-key") };
    let [a, b, c, d] = vector_numbers(spec);
    let right = unlock_bytes(a, b, c, d);
    assert!(right.to_vec() == vector(spec, "unlock"), "the four numbers aren't Z");
    assert_eq!(check(&locked, &right, &keys), Ok(keys.clone()));

    // Little-endian numbers, the numbers back to front, and both at once,
    // which is Z's 32 bytes reversed.
    let swapped = [a, b, c, d].map(u64::swap_bytes);
    for [a, b, c, d] in [swapped, [d, c, b, a], [swapped[3], swapped[2], swapped[1], swapped[0]]] {
        assert_eq!(check(&locked, &unlock_bytes(a, b, c, d), &keys), Err(LockError::DidNotOpen));
    }
    // Any two numbers in each other's place.
    let numbers = [a, b, c, d];
    for i in 0..4 {
        for j in i + 1..4 {
            let mut wrong = numbers;
            wrong.swap(i, j);
            let wrong = unlock_bytes(wrong[0], wrong[1], wrong[2], wrong[3]);
            assert_eq!(check(&locked, &wrong, &keys), Err(LockError::DidNotOpen), "numbers {i} and {j} swapped");
        }
    }
}
