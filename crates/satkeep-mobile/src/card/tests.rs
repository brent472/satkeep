use super::*;

/// Up to 16 characters as the two numbers Swift passes.
fn numbers(text: &[u8]) -> (u64, u64) {
    let mut bytes = [0u8; PIN_LEN];
    bytes[..text.len()].copy_from_slice(text);
    let half = |from: usize| u64::from_be_bytes(bytes[from..from + 8].try_into().unwrap());
    (half(0), half(8))
}

#[test]
fn only_4_to_16_digits_are_a_pin() {
    for length in MIN_PIN_LEN..=PIN_LEN {
        let (pin_0, pin_1) = numbers(&b"1234567890123456"[..length]);
        assert!(pin(pin_0, pin_1).is_ok(), "{length} digits");
    }
    // 17 digits don't fit in the two numbers, so they can't get this far.
    let refused: [&[u8]; 12] = [
        b"",
        b"1",
        b"123",
        b"12a4",
        b"12 4",
        b"123/",
        b"123:",
        b"\x001234",
        b"1234\x005",
        b"1234567\x009",
        b"12345678\x000",
        b"123\xff",
    ];
    for text in refused {
        let (pin_0, pin_1) = numbers(text);
        assert_eq!(pin(pin_0, pin_1).unwrap_err(), CardRefusal::PinShape, "{text:?}");
    }
}

#[test]
fn every_refusal_is_a_fixed_name() {
    let cases = [
        (Error::PinLength, CardRefusal::PinShape),
        (Error::NotSatochip, CardRefusal::NotSatochip),
        (Error::TooOld(0, 11), CardRefusal::TooOld),
        (Error::NotSetUp, CardRefusal::NotSetUp),
        (Error::NoSeed, CardRefusal::NoSeed),
        (Error::SecondFactor, CardRefusal::SecondFactor),
        (Error::Blocked, CardRefusal::Blocked),
        (Error::WrongPin { tries_left: Some(4) }, CardRefusal::WrongPin { tries_left: Some(4) }),
        (Error::WrongPin { tries_left: None }, CardRefusal::WrongPin { tries_left: None }),
        // No tries left is a locked card, however it's said.
        (Error::WrongPin { tries_left: Some(0) }, CardRefusal::Blocked),
        (Error::BadAnswer("detail"), CardRefusal::BadAnswer),
        (Error::WrongSignature(3), CardRefusal::BadAnswer),
        (Error::Random, CardRefusal::RandomFailed),
        (Error::Refused(0x6F00), CardRefusal::Other),
        (Error::Reader("detail".into()), CardRefusal::Other),
        (Error::Locked, CardRefusal::Other),
    ];
    for (error, refusal) in cases {
        let said = format!("{error:?}");
        assert_eq!(CardRefusal::from(error), refusal, "{said}");
        assert!(refusal.to_string().chars().all(|c| c.is_ascii_alphabetic()), "{refusal}");
    }
}

struct Gone(std::sync::atomic::AtomicUsize);

impl CardLink for Gone {
    fn send(&self, _: Vec<u8>) -> Result<CardAnswer, CardLinkError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Err(CardLinkError::Moved)
    }
}

#[test]
fn a_broken_link_stays_broken() {
    let (gone, broke) = (Gone(0.into()), Cell::new(None));
    let mut link = Link { link: &gone, broke: &broke };
    for _ in 0..3 {
        assert!(link.transmit(&[0xB0, 0x3C, 0, 0]).is_err());
    }
    assert_eq!((gone.0.into_inner(), broke.get()), (1, Some(CardLinkError::Moved)));
}

#[test]
fn an_unexpected_error_from_swift_ends_the_link() {
    let unexpected = uniffi::UnexpectedUniFFICallbackError::new("detail");
    assert_eq!(CardLinkError::from(unexpected), CardLinkError::Ended);
}
