//! What ties the secure channel to one card, and what happens when it's lost,
//! with the simulated card. No node needed.

use std::cell::RefCell;
use std::rc::Rc;

use satkeep_satochip::simulator::SimulatedCard;
use satkeep_satochip::{Card, Error, Pin, Transport};

/// A card the test can reach while `Card` is using it. `loses` is the message
/// (from 0) that the card forgets its channel just before, or, with `read`,
/// that is answered "lost" though the card did read it.
struct Shared {
    card: Rc<RefCell<SimulatedCard>>,
    count: usize,
    loses: Option<(usize, bool)>,
}

impl Transport for Shared {
    fn transmit(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), Error> {
        let now = self.loses.filter(|(at, _)| *at == self.count);
        self.count += 1;
        let mut card = self.card.borrow_mut();
        if now == Some((self.count - 1, false)) {
            card.reset();
        }
        let answer = card.transmit(apdu)?;
        Ok(if now.is_some_and(|(_, read)| read) { (vec![], 0x9C21) } else { answer })
    }
}

fn open(card: SimulatedCard, loses: Option<(usize, bool)>) -> (Rc<RefCell<SimulatedCard>>, Card<Shared>) {
    let card = Rc::new(RefCell::new(card));
    let opened = Card::open(Shared { card: card.clone(), count: 0, loses }).unwrap();
    (card, opened)
}

fn pin() -> Pin {
    Pin::new("90817263").unwrap()
}

fn fresh() -> SimulatedCard {
    SimulatedCard::new("90817263")
}

/// The first messages are select, status, the channel, the PIN, the identity
/// key; then `public_key` starts.
const PIN_MESSAGE: usize = 3;
const IDENTITY_MESSAGE: usize = 4;
const FIRST_KEY_MESSAGE: usize = 5;

#[test]
fn a_channel_signed_by_another_key_is_refused() {
    let (_, mut card) = open(fresh().signing_only_channels(0..0), None);
    assert!(matches!(card.unlock(&pin()), Err(Error::BadAnswer(_))));
    // And stays refused: nothing about the card is known.
    assert!(card.unlock(&pin()).is_err());
    assert!(matches!(card.public_key(), Err(Error::Locked)));
}

#[test]
fn so_is_a_second_channel() {
    // Before the identity key is known, then after.
    let (_, mut card) = open(fresh().signing_only_channels(0..1), Some((IDENTITY_MESSAGE, true)));
    assert!(matches!(card.unlock(&pin()), Err(Error::BadAnswer(_))));

    let (sim, mut card) = open(fresh().signing_only_channels(0..1), Some((FIRST_KEY_MESSAGE, true)));
    card.unlock(&pin()).unwrap();
    assert!(matches!(card.public_key(), Err(Error::BadAnswer(_))));
    // The card refused nothing: Satkeep stopped before asking for a key again.
    assert_eq!(sim.borrow().derived().len(), 1);
}

/// Whoever opened the first channel has the PIN. A good second channel,
/// asked for by saying the first was lost, must not hide that.
#[test]
fn the_channel_that_carried_the_pin_is_checked_though_a_later_one_is_good() {
    let (_, mut card) = open(fresh().signing_only_channels(1..9), Some((IDENTITY_MESSAGE, true)));
    assert!(matches!(card.unlock(&pin()), Err(Error::BadAnswer(_))));
    assert!(matches!(card.public_key(), Err(Error::Locked)));

    // Nor may a second unlock, once the first has failed.
    let (sim, mut card) = open(fresh().signing_only_channels(1..9), None);
    for attempt in 1..=2 {
        assert!(matches!(card.unlock(&pin()), Err(Error::BadAnswer(_))));
        // The channel that failed isn't used for the PIN again.
        assert_eq!(sim.borrow().channels(), attempt);
        assert!(matches!(card.public_key(), Err(Error::Locked)));
    }
}

#[test]
fn a_second_channel_the_card_did_sign_works() {
    for at in [IDENTITY_MESSAGE, FIRST_KEY_MESSAGE] {
        let (_, mut card) = open(fresh(), Some((at, true)));
        card.unlock(&pin()).unwrap();
        card.public_key().unwrap();
    }
}

#[test]
fn unlocking_again_needs_the_same_identity_key() {
    let (sim, mut card) = open(fresh(), None);
    card.unlock(&pin()).unwrap();
    card.unlock(&pin()).unwrap();
    sim.borrow_mut().change_identity();
    assert!(matches!(card.unlock(&pin()), Err(Error::BadAnswer(_))));
}

#[test]
fn a_channel_lost_at_the_pin_is_refused_then_opened_again_next_time() {
    let (sim, mut card) = open(fresh(), Some((PIN_MESSAGE, false)));
    assert!(matches!(card.unlock(&pin()), Err(Error::Refused(0x9C21))));
    assert_eq!((sim.borrow().commands().len(), sim.borrow().tries_left()), (0, SimulatedCard::TRIES));
    card.unlock(&pin()).unwrap();
    card.public_key().unwrap();
}
