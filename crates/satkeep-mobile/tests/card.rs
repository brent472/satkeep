//! The two card calls as Swift calls them, with `satkeep-satochip`'s simulated
//! card behind a stand-in for Swift's link. No real card, and no wrong PIN is
//! ever sent to one. Each card has a fresh random seed.

use std::sync::{Arc, Mutex};

use satkeep_mobile::{
    CardAnswer, CardKey, CardLink, CardLinkError, CardRefusal, CardStatus, card_key, card_status, savings_addresses,
};
use satkeep_satochip::simulator::SimulatedCard;
use satkeep_satochip::{Card, Pin, Transport};

/// The PIN command, by its instruction byte.
const VERIFY_PIN: u8 = 0x42;
/// Which message carries the PIN: after select, status and the channel.
const PIN_MESSAGE: usize = 3;
const PIN: &str = "90817263";
const WRONG: &str = "11111111";

type Before = Box<dyn FnMut(usize, &mut SimulatedCard) -> Result<(), CardLinkError> + Send>;
type After = Box<dyn FnMut(usize, CardAnswer) -> Result<CardAnswer, CardLinkError> + Send>;

/// Stands in for Swift's NFC link: passes each command to the simulated card,
/// and keeps a copy of what crossed. `before` runs before a command reaches
/// the card, and `after` on the card's answer.
struct Link {
    card: Mutex<Option<SimulatedCard>>,
    sent: Mutex<Vec<Vec<u8>>>,
    before: Mutex<Before>,
    after: Mutex<After>,
}

impl Link {
    fn with(card: SimulatedCard, before: Before, after: After) -> Arc<Self> {
        Arc::new(Self {
            card: Mutex::new(Some(card)),
            sent: Mutex::default(),
            before: Mutex::new(before),
            after: Mutex::new(after),
        })
    }

    fn to(card: SimulatedCard) -> Arc<Self> {
        Self::with(card, Box::new(|_, _| Ok(())), Box::new(|_, answer| Ok(answer)))
    }

    fn answering(card: SimulatedCard, after: impl FnMut(usize, CardAnswer) -> CardAnswer + Send + 'static) -> Arc<Self> {
        let mut after = after;
        Self::with(card, Box::new(|_, _| Ok(())), Box::new(move |n, answer| Ok(after(n, answer))))
    }

    fn messages(&self) -> usize {
        self.sent.lock().unwrap().len()
    }

    /// The card back, to look at or use again.
    fn card(&self) -> SimulatedCard {
        self.card.lock().unwrap().take().unwrap()
    }
}

impl CardLink for Link {
    fn send(&self, command: Vec<u8>) -> Result<CardAnswer, CardLinkError> {
        let number = {
            let mut sent = self.sent.lock().unwrap();
            sent.push(command.clone());
            sent.len() - 1
        };
        let mut card = self.card.lock().unwrap();
        let card = card.as_mut().unwrap();
        (self.before.lock().unwrap())(number, card)?;
        let (data, status) = card.transmit(&command).unwrap();
        (self.after.lock().unwrap())(number, CardAnswer { data, status })
    }
}

fn numbers(pin: &str) -> (u64, u64) {
    let mut bytes = [0u8; 16];
    bytes[..pin.len()].copy_from_slice(pin.as_bytes());
    let half = |from: usize| u64::from_be_bytes(bytes[from..from + 8].try_into().unwrap());
    (half(0), half(8))
}

fn key(link: &Arc<Link>, pin: &str) -> Result<CardKey, CardRefusal> {
    let (pin_0, pin_1) = numbers(pin);
    card_key(link.clone(), pin_0, pin_1)
}

fn pins_run(card: &SimulatedCard) -> usize {
    card.commands().iter().filter(|&&ins| ins == VERIFY_PIN).count()
}

/// The card's key as `satkeep-satochip` reads it, without this crate.
fn read_directly(card: SimulatedCard, pin: &str) -> (CardKey, SimulatedCard) {
    let mut card = Card::open(card).unwrap();
    card.unlock(&Pin::new(pin).unwrap()).unwrap();
    let key = card.public_key().unwrap();
    let key = CardKey { fingerprint: key.master_fingerprint().to_string(), savings_key: key.to_string() };
    (key, card.into_transport())
}

/// Uses up tries on a simulated card until `left` remain.
fn spend_tries(card: SimulatedCard, left: u8) -> SimulatedCard {
    let mut card = Card::open(card).unwrap();
    for _ in left..card.status().pin_tries_left {
        assert!(card.unlock(&Pin::new(WRONG).unwrap()).is_err());
    }
    let card = card.into_transport();
    assert_eq!(card.tries_left(), left);
    card
}

#[test]
fn the_right_pin_gives_the_cards_own_key_and_signs_nothing() {
    let (expected, card) = read_directly(SimulatedCard::new(PIN), PIN);
    let link = Link::to(card);
    let got = key(&link, PIN).unwrap();
    assert_eq!(got, expected);
    // It goes straight in as Savings' second key.
    let another = || read_directly(SimulatedCard::new(PIN), PIN).0.savings_key;
    savings_addresses(another(), got.savings_key, another(), None, None).unwrap();

    let card = link.card();
    assert_eq!((card.signed(), card.tries_left()), (0, SimulatedCard::TRIES));
    // Only the key's own path and the two above it, once by each reading.
    // Never mainnet's m/87'/0'.
    let derived: Vec<String> = card.derived().iter().map(ToString::to_string).collect();
    assert_eq!(derived, ["", "87'/1'", "87'/1'/0'"].repeat(2));
}

#[test]
fn a_pin_of_every_length_arrives_whole_and_in_order() {
    for length in 4..=16 {
        let pin = &"9081726354637281"[..length];
        let link = Link::to(SimulatedCard::new(pin));
        assert!(key(&link, pin).is_ok(), "{length} digits");
    }
}

#[test]
fn the_status_needs_no_pin_and_sends_none() {
    let link = Link::to(spend_tries(SimulatedCard::new(PIN), 3));
    let ran = link.card.lock().unwrap().as_ref().unwrap().commands().len();
    let status = card_status(link.clone()).unwrap();
    assert_eq!(status, CardStatus { version: "0.12-0.5".into(), tries_left: 3 });
    assert_eq!(link.messages(), 2);
    let card = link.card();
    assert_eq!((card.commands().len(), card.tries_left()), (ran, 3));
}

#[test]
fn a_locked_card_says_so_and_gets_no_pin() {
    let link = Link::to(spend_tries(SimulatedCard::new(PIN), 0));
    assert_eq!(card_status(link.clone()).unwrap().tries_left, 0);
    let ran = pins_run(link.card.lock().unwrap().as_ref().unwrap());
    assert_eq!(key(&link, PIN), Err(CardRefusal::Blocked));
    assert_eq!(pins_run(&link.card()), ran);
}

#[test]
fn a_wrong_pin_gives_no_key_and_the_right_one_gives_the_try_back() {
    let link = Link::to(SimulatedCard::new(PIN));
    assert_eq!(key(&link, WRONG), Err(CardRefusal::WrongPin { tries_left: Some(4) }));
    let card = link.card();
    assert_eq!((card.tries_left(), pins_run(&card), card.derived().len()), (4, 1, 0));
    let link = Link::to(card);
    assert!(key(&link, PIN).is_ok());
    assert_eq!(link.card().tries_left(), SimulatedCard::TRIES);
}

#[test]
fn with_one_try_left_even_the_right_pin_isnt_sent() {
    let mut card = SimulatedCard::new(PIN);
    for left in [4, 3, 2, 1] {
        let link = Link::to(card);
        assert_eq!(key(&link, WRONG), Err(CardRefusal::WrongPin { tries_left: Some(left) }));
        card = link.card();
    }
    let ran = pins_run(&card);
    let link = Link::to(card);
    for pin in [WRONG, PIN] {
        assert_eq!(key(&link, pin), Err(CardRefusal::OneTryLeft));
    }
    assert_eq!(card_status(link.clone()).unwrap().tries_left, 1);
    let card = link.card();
    assert_eq!((card.tries_left(), pins_run(&card)), (1, ran));
}

#[test]
fn a_card_satkeep_cant_use_gets_no_pin() {
    // How each card differs: which message (0 is select, 1 the status), and
    // what it answers instead.
    type Change = fn(&mut CardAnswer);
    let cases: [(usize, Change, CardRefusal); 7] = [
        (0, |a| a.status = 0x6A82, CardRefusal::NotSatochip),
        (1, |a| a.data[1] = 11, CardRefusal::TooOld),
        (1, |a| a.status = 0x9C04, CardRefusal::NotSetUp),
        (1, |a| a.data[10] = 0, CardRefusal::NotSetUp),
        (1, |a| a.data[9] = 0, CardRefusal::NoSeed),
        (1, |a| a.data[8] = 1, CardRefusal::SecondFactor),
        (1, |a| a.data.truncate(3), CardRefusal::BadAnswer),
    ];
    for (which, change, refusal) in cases {
        let link = Link::answering(SimulatedCard::new(PIN), move |n, mut answer| {
            if n == which {
                change(&mut answer);
            }
            answer
        });
        assert_eq!(key(&link, PIN), Err(refusal), "{refusal}");
        assert_eq!(link.messages(), which + 1, "{refusal}");
        let card = link.card();
        assert!(card.commands().is_empty(), "{refusal}");
        assert_eq!(card.tries_left(), SimulatedCard::TRIES);
    }
}

#[test]
fn a_pin_of_the_wrong_shape_never_reaches_the_link() {
    let link = Link::to(SimulatedCard::new(PIN));
    for pin in ["", "123", "12a4", "1234\x005", "\x001234"] {
        assert_eq!(key(&link, pin), Err(CardRefusal::PinShape), "{pin:?}");
    }
    assert_eq!(link.messages(), 0);
}

/// The link breaks at each message in turn, before the card gets it or on the
/// way back. Nothing is sent after, and the PIN never runs twice.
#[test]
fn a_broken_link_is_named_and_nothing_more_is_sent() {
    let whole = Link::to(SimulatedCard::new(PIN));
    key(&whole, PIN).unwrap();
    let messages = whole.messages();
    assert!(messages > PIN_MESSAGE + 1);

    for at in 0..messages {
        for (why, refusal) in [(CardLinkError::Moved, CardRefusal::Moved), (CardLinkError::Ended, CardRefusal::Ended)] {
            for arrives in [false, true] {
                let breaks = move |n: usize, here: bool| if n == at && here { Err(why) } else { Ok(()) };
                let link = Link::with(
                    SimulatedCard::new(PIN),
                    Box::new(move |n, _| breaks(n, !arrives)),
                    Box::new(move |n, answer| breaks(n, arrives).map(|()| answer)),
                );
                assert_eq!(key(&link, PIN), Err(refusal), "message {at}, arrives: {arrives}");
                assert_eq!(link.messages(), at + 1);
                let ran = at > PIN_MESSAGE || (at == PIN_MESSAGE && arrives);
                assert_eq!(pins_run(&link.card()), usize::from(ran), "message {at}, arrives: {arrives}");
            }
        }
    }
    for at in 0..2 {
        let link = Link::with(
            SimulatedCard::new(PIN),
            Box::new(move |n, _| if n == at { Err(CardLinkError::Moved) } else { Ok(()) }),
            Box::new(|_, answer| Ok(answer)),
        );
        assert_eq!(card_status(link.clone()), Err(CardRefusal::Moved));
        assert_eq!(link.messages(), at + 1);
    }
}

/// `satkeep-satochip` sends one command again if the card says it lost the
/// secure channel. The card says so before reading what's inside, so for the
/// PIN that uses no try.
#[test]
fn a_lost_channel_costs_no_pin_try() {
    let losing = |times: usize| {
        let mut lost = 0;
        Link::with(
            SimulatedCard::new(PIN),
            Box::new(move |n, card| {
                // The PIN's message, then its second go after a new channel.
                if n >= PIN_MESSAGE && (n - PIN_MESSAGE).is_multiple_of(2) && lost < times {
                    lost += 1;
                    card.reset();
                }
                Ok(())
            }),
            Box::new(|_, answer| Ok(answer)),
        )
    };
    let link = losing(1);
    assert!(key(&link, PIN).is_ok());
    let card = link.card();
    assert_eq!((pins_run(&card), card.tries_left()), (1, SimulatedCard::TRIES));

    let link = losing(1);
    assert_eq!(key(&link, WRONG), Err(CardRefusal::WrongPin { tries_left: Some(4) }));
    let card = link.card();
    assert_eq!((pins_run(&card), card.tries_left()), (1, 4));

    // Lost both times: it stops there, and the card never read the PIN.
    let link = losing(2);
    assert_eq!(key(&link, WRONG), Err(CardRefusal::Other));
    assert_eq!(link.messages(), PIN_MESSAGE + 3);
    let card = link.card();
    assert_eq!((pins_run(&card), card.tries_left()), (0, SimulatedCard::TRIES));
}

fn holds(sent: &[Vec<u8>], secret: &[u8]) -> bool {
    sent.iter().any(|command| command.windows(secret.len()).any(|part| part == secret))
}

#[test]
fn the_pin_never_crosses_the_link_in_the_clear() {
    for pin in [PIN, WRONG] {
        let link = Link::to(SimulatedCard::new(PIN));
        let result = key(&link, pin);
        let mut sent = link.sent.lock().unwrap().clone();
        assert!(sent.len() > PIN_MESSAGE);
        assert!(!holds(&sent, pin.as_bytes()));
        assert!(!format!("{result:?}").contains(pin));
        // The search does find one sent in the clear.
        sent.push([&[0xB0, 0x42, 0, 0, 8], pin.as_bytes()].concat());
        assert!(holds(&sent, pin.as_bytes()));
    }
}

/// Each answer cut short, lengthened or with one byte changed: never a panic,
/// and never a key that isn't the card's own.
#[test]
fn a_changed_answer_never_gives_another_key() {
    let (expected, mut card) = read_directly(SimulatedCard::new(PIN), PIN);
    let lengths = {
        let lengths = Arc::new(Mutex::new(Vec::new()));
        let kept = lengths.clone();
        let link = Link::answering(card, move |_, answer| {
            kept.lock().unwrap().push(answer.data.len());
            answer
        });
        key(&link, PIN).unwrap();
        card = link.card();
        lengths.lock().unwrap().clone()
    };
    let mut refused = 0;
    for (which, &length) in lengths.iter().enumerate() {
        let cuts = [0, 1, length / 2, length.saturating_sub(1), length + 1].map(|cut| (Some(cut), 0));
        let flips = (0..length).step_by(11).map(|at| (None, at));
        for (cut, flip) in cuts.into_iter().chain(flips) {
            let link = Link::answering(card, move |n, mut answer| {
                if n == which {
                    match cut {
                        Some(cut) => answer.data.resize(cut, 0),
                        None => answer.data[flip] ^= 0x01,
                    }
                }
                answer
            });
            match key(&link, PIN) {
                Ok(got) => assert_eq!(got, expected, "message {which}, cut {cut:?}, byte {flip}"),
                Err(_) => refused += 1,
            }
            card = link.card();
            assert_eq!(card.signed(), 0);
        }
    }
    assert!(refused > 50, "only {refused} changed answers were refused");
}
