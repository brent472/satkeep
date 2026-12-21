//! The phone key's locked key, which the app reads back from the Keychain:
//! `locked_key_header` and `check_phone_key`, with either raw bytes or a
//! real locked key (made inside the target, with a software chip key) edited
//! by the input, and either the right unlock or one from the input.
//!
//! Besides never panicking: nothing opens unless it gives exactly the keys
//! made at the start, and an edited locked key never opens. Nothing is
//! printed.

#![no_main]

use libfuzzer_sys::arbitrary::{Result as ArbResult, Unstructured};
use libfuzzer_sys::fuzz_target;
use p256::elliptic_curve::sec1::ToSec1Point;
use satkeep_mobile::{NewPhoneKey, check_phone_key, locked_key_header, seal_new_phone_key};

struct Fixture {
    new: NewPhoneKey,
    unlock: [u64; 4],
}

thread_local! {
    static FIXTURE: &'static Fixture = Box::leak(Box::new({
        // A fixed software chip key: the fuzzer needs the same one every run.
        let chip = p256::SecretKey::from_bytes(&[0x42u8; 32].into()).expect("a valid P-256 key");
        let public = chip.public_key().to_sec1_point(false).as_bytes().to_vec();
        let new = seal_new_phone_key(public).expect("a new phone key");
        let header = locked_key_header(new.locked.clone()).expect("its header");
        let e = p256::PublicKey::from_sec1_bytes(&header.one_time_key).expect("E");
        let z: [u8; 32] = (*p256::ecdh::diffie_hellman(chip.to_nonzero_scalar(), e.as_affine()).raw_secret_bytes()).into();
        let number = |at: usize| u64::from_be_bytes(z[at..at + 8].try_into().expect("8 bytes"));
        let unlock = [number(0), number(8), number(16), number(24)];
        Fixture { new, unlock }
    }));
}

fn edit(bytes: &[u8], u: &mut Unstructured) -> ArbResult<Vec<u8>> {
    let mut out = bytes.to_vec();
    for _ in 0..u.int_in_range(1..=4)? {
        match u.int_in_range(0..=3)? {
            0 if !out.is_empty() => {
                let i = u.choose_index(out.len())?;
                out[i] ^= u.int_in_range(1..=255)?;
            }
            1 => out.truncate(u.int_in_range(0..=out.len())?),
            2 => {
                let i = u.int_in_range(0..=out.len())?;
                out.insert(i, u.arbitrary()?);
            }
            _ if !out.is_empty() => {
                let i = u.choose_index(out.len())?;
                out.remove(i);
            }
            _ => {}
        }
    }
    Ok(out)
}

fuzz_target!(|data: &[u8]| {
    let fixture: &Fixture = FIXTURE.with(|f| *f);
    let mut u = Unstructured::new(data);
    let Ok(choice) = u.int_in_range(0..=2u8) else { return };
    let locked = match choice {
        0 => match edit(&fixture.new.locked, &mut u) {
            Ok(locked) => locked,
            Err(_) => return,
        },
        _ => match u.arbitrary::<Vec<u8>>() {
            Ok(locked) => locked,
            Err(_) => return,
        },
    };
    let [a, b, c, d] = if choice == 2 { u.arbitrary::<[u64; 4]>().unwrap_or_default() } else { fixture.unlock };
    let _ = locked_key_header(locked.clone());
    let edited = locked != fixture.new.locked;
    // assert!, not assert_eq!: a failure must not print a key.
    if let Ok(keys) = check_phone_key(locked, a, b, c, d, fixture.new.info.clone()) {
        assert!(keys == fixture.new.info, "opened to other keys");
        assert!(!edited, "an edited locked key opened");
    }
});
