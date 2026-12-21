//! The phone key's three calls, as Swift calls them, with a software P-256
//! key standing in for the secure chip. Keys are fresh in every test.
//! Nothing is printed.

use p256::elliptic_curve::sec1::ToSec1Point;
use satkeep_mobile::{
    PhoneKeyInfo, PhoneKeyRefusal, check_phone_key, locked_key_header, savings_addresses, seal_new_phone_key,
};

struct Chip(p256::SecretKey);

impl Chip {
    fn new() -> Self {
        loop {
            let mut bytes = [0u8; 32];
            getrandom_bytes(&mut bytes);
            if let Ok(key) = p256::SecretKey::from_bytes(&bytes.into()) {
                return Self(key);
            }
        }
    }

    fn public(&self) -> Vec<u8> {
        self.0.public_key().to_sec1_point(false).as_bytes().to_vec()
    }

    fn compressed(&self) -> Vec<u8> {
        self.0.public_key().to_sec1_point(true).as_bytes().to_vec()
    }

    /// What Swift does: read `E` from the header, and ask the chip.
    fn unlock(&self, locked: &[u8]) -> Vec<u8> {
        let header = locked_key_header(locked.to_vec()).unwrap();
        let e = p256::PublicKey::from_sec1_bytes(&header.one_time_key).unwrap();
        p256::ecdh::diffie_hellman(self.0.to_nonzero_scalar(), e.as_affine()).raw_secret_bytes().to_vec()
    }
}

/// What Swift does with the chip's answer: four big-endian numbers, in order.
fn check(locked: &[u8], z: &[u8], expected: PhoneKeyInfo) -> Result<PhoneKeyInfo, PhoneKeyRefusal> {
    let number = |at: usize| u64::from_be_bytes(z[at..at + 8].try_into().unwrap());
    assert_eq!(z.len(), 32);
    check_phone_key(locked.to_vec(), number(0), number(8), number(16), number(24), expected)
}

fn getrandom_bytes(out: &mut [u8]) {
    use chacha20poly1305::aead::common::getrandom::{SysRng, rand_core::TryRng};
    SysRng.try_fill_bytes(out).expect("the test machine's random source");
}

#[test]
fn make_check_and_use_the_public_keys() {
    let chip = Chip::new();
    let new = seal_new_phone_key(chip.public()).unwrap();
    let header = locked_key_header(new.locked.clone()).unwrap();
    assert_eq!(header.chip_key, chip.compressed(), "Swift checks this is its own chip key");
    assert_eq!(header.one_time_key.len(), 33);
    let checked = check(&new.locked, &chip.unlock(&new.locked), new.info.clone()).unwrap();
    assert_eq!(checked, new.info);
    // The Savings key is in the form savings_addresses takes.
    let other = || seal_new_phone_key(Chip::new().public()).unwrap().info.savings_key;
    let addresses = savings_addresses(checked.savings_key, other(), other(), None, None).unwrap();
    assert_eq!(addresses.receive.len(), 20);
}

#[test]
fn refusals_are_fixed_names() {
    let chip = Chip::new();
    let new = seal_new_phone_key(chip.public()).unwrap();
    let mut other = new.info.clone();
    other.fingerprint = "00000000".into();
    let cases = [
        (seal_new_phone_key(vec![4; 65]).err(), PhoneKeyRefusal::ChipKeyNotReadable),
        (locked_key_header(b"SKPK".to_vec()).err(), PhoneKeyRefusal::LockedKeyNotReadable),
        (locked_key_header([b"SKPK".as_slice(), &[2]].concat()).err(), PhoneKeyRefusal::LockedKeyVersion),
        (check_phone_key(new.locked.clone(), 0, 0, 0, 0, new.info.clone()).err(), PhoneKeyRefusal::DidNotOpen),
        (check(&new.locked, &chip.unlock(&new.locked), other).err(), PhoneKeyRefusal::KeyDoesNotMatch),
    ];
    for (got, expected) in cases {
        assert_eq!(got, Some(expected));
        let text = expected.to_string();
        assert_eq!(text, format!("{expected:?}"), "the message is the name and nothing else");
    }
}

#[test]
fn the_unlock_and_the_words_never_come_back() {
    // Nothing a call returns, in any case, holds Z.
    let chip = Chip::new();
    let new = seal_new_phone_key(chip.public()).unwrap();
    let unlock = chip.unlock(&new.locked);
    let header = locked_key_header(new.locked.clone()).unwrap();
    let checked = check(&new.locked, &unlock, new.info.clone()).unwrap();
    let everything =
        [new.locked.clone(), header.chip_key, header.one_time_key, format!("{checked:?}{:?}", new.info).into_bytes()]
            .concat();
    assert!(!everything.windows(unlock.len()).any(|w| w == unlock.as_slice()), "Z came back");
    assert!(!satkeep_savings::contains_recovery_phrase(&String::from_utf8_lossy(&everything)));
}
