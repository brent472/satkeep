//! A Satochip as DEVICE, on regtest, against the simulated card (this
//! crate's `simulated-card` feature), in both Savings shapes: plain, and
//! with a beneficiary (P2WSH, `wsh(or_d(multi(2,…),and_v(v:pkh(HEIR),older(N))))`).
//!
//! Allowed: the card plus PHONE, or plus HELPER, spends, in either shape; a
//! card that signs high-S still gives signatures the node relays; the card
//! signs the yearly check-in. Forbidden: the card alone, and with a
//! beneficiary also after the heir delay; signing with a wrong PIN, or
//! without one; a card that isn't the wallet's DEVICE, including one that
//! holds the wallet's HEIR key; the Taproot version of Savings with a
//! beneficiary; a path outside the test network's; a coin that isn't the
//! wallet's, including one whose script has another HEIR or another delay;
//! a card whose signature isn't DEVICE's. In each forbidden case the card
//! signs nothing, and the PSBT is left as it was.
//!
//! Needs `BITCOIND_EXE`, like the other regtest tests. Keys are fresh for
//! each test, and the PINs are test PINs for simulated cards. Nothing here
//! prints a key or a PIN.

#[path = "../../satkeep-savings/tests/common/mod.rs"]
mod common;

use std::str::FromStr;

use common::{FEE_RATE, Holder, Node, Path, Savings};
use satkeep_satochip::simulator::SimulatedCard;
use satkeep_satochip::{Card, Error, Pin};
use satkeep_savings::bitcoin::bip32::DerivationPath;
use satkeep_savings::bitcoin::psbt::Psbt;
use satkeep_savings::bitcoin::{Amount, Network};
use satkeep_savings::miniscript::descriptor::DescriptorPublicKey;
use satkeep_savings::checkin::{build_checkin, check_checkin};
use satkeep_savings::spend::FeeCeiling;
use satkeep_savings::{Delays, Error as SavingsError, HeirShape, SavingsKeys, SavingsPolicy};

const PIN: &str = "test-pin-1";
/// The heir delay of the test wallets with a beneficiary, in blocks.
const HEIR_DELAY: u16 = 20;
const TOO_EARLY: &str = "non-BIP68-final";
const SCRIPT_FAILED: &str = "script-verify-flag-failed";

fn pin(text: &str) -> Pin {
    Pin::new(text).unwrap()
}

/// A card unlocked with the right PIN.
fn unlocked(card: SimulatedCard) -> Card<SimulatedCard> {
    let mut card = Card::open(card).expect("a Satochip");
    card.unlock(&pin(PIN)).expect("the right PIN");
    card
}

/// The card's DEVICE key, read in its own session; the card comes back
/// reset (off the reader and on again).
fn key_of(card: SimulatedCard) -> (SimulatedCard, DescriptorPublicKey) {
    let mut session = unlocked(card);
    let key = session.public_key().expect("the card's key");
    let mut card = session.into_transport();
    card.reset();
    (card, key)
}

/// Plain Savings with the card as DEVICE, funded with one coin, and a
/// payment of all of it.
fn payment(node: &Node, key: &DescriptorPublicKey) -> (Savings, Psbt) {
    let mut savings = Savings::with_device_key(key.clone(), Delays::none());
    savings.fund(node, Amount::from_btc(1.0).unwrap());
    let psbt = savings.build(Path::TwoOfThree, &node.new_address()).unwrap();
    (savings, psbt)
}

/// Savings with a beneficiary, with the card as DEVICE, funded with one coin.
/// Returns the block its coin confirmed in.
fn with_beneficiary(node: &Node, key: &DescriptorPublicKey) -> (Savings, u32) {
    let mut savings = Savings::with_device_key(key.clone(), Delays::with_heir(HEIR_DELAY).unwrap());
    assert!(savings.policy.export_descriptor().starts_with("wsh(or_d(multi(2,"), "the P2WSH beneficiary shape");
    let funded_at = savings.fund(node, Amount::from_btc(1.0).unwrap());
    (savings, funded_at)
}

/// Signing `psbt` with `card`, unlocked, is refused with `expected`, the
/// PSBT is left as it was, and no signing command reached the card. Gives
/// the card back, reset.
fn refused(card: SimulatedCard, policy: &SavingsPolicy, psbt: &mut Psbt, expected: fn(&Error) -> bool) -> SimulatedCard {
    let unsigned = psbt.clone();
    let mut session = unlocked(card);
    let err = session.sign(policy, psbt).expect_err("the card must not sign");
    assert!(expected(&err), "{err}");
    assert_eq!(*psbt, unsigned);
    assert_eq!(session.transport().signed(), 0, "the card was asked to sign");
    let mut card = session.into_transport();
    card.reset();
    card
}

#[test]
fn the_cards_key_is_a_test_network_key_at_the_savings_path() {
    let (card, key) = key_of(SimulatedCard::new(PIN));
    assert!(key.to_string().contains("/87'/1'/0']tpub"), "a test-network key at m/87'/1'/0'");
    assert!(key.to_string().ends_with("/<0;1>/*"));
    // Only the master key and m/87'/1' (for fingerprints), and the key.
    let paths = ["m", "m/87'/1'", "m/87'/1'/0'"].map(|p| DerivationPath::from_str(p).unwrap());
    assert_eq!(card.derived(), &paths[..]);
    assert_eq!(card.signed(), 0);
    // The same key every time.
    let (_, again) = key_of(card);
    assert_eq!(again, key);
}

#[test]
fn the_card_and_phone_or_helper_spend_even_when_the_card_signs_high_s() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN).high_s());
    let mut card = Some(card);
    for other in [Holder::Phone, Holder::Helper] {
        let (savings, mut psbt) = payment(&node, &key);
        let mut session = unlocked(card.take().unwrap());
        let added = session.sign(&savings.policy, &mut psbt).expect("the card signs");
        assert_eq!(added, psbt.inputs.len(), "one signature per coin");
        savings.sign(&mut psbt, &[other]);
        let tx = savings.finalize(&psbt).expect("the card and one more key are enough");
        // The node relays only low-S signatures: the card's were high-S.
        node.broadcast_and_confirm(&tx);
        let mut back = session.into_transport();
        back.reset();
        card = Some(back);
    }
}

#[test]
fn the_card_alone_cant_spend() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (savings, mut psbt) = payment(&node, &key);
    unlocked(card).sign(&savings.policy, &mut psbt).expect("the card signs");
    let err = savings.finalize(&psbt).expect_err("the card alone");
    assert!(matches!(err, SavingsError::NotEnoughApprovals), "{err}");
    let reason = node.accepts(&savings.forced(&psbt, Path::TwoOfThree)).expect_err("the node refuses the card alone");
    assert!(reason.contains(SCRIPT_FAILED), "{reason}");
}

#[test]
fn a_wrong_pin_signs_nothing_and_counts_down() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (savings, mut psbt) = payment(&node, &key);
    let unsigned = psbt.clone();

    let mut session = Card::open(card).unwrap();
    let err = session.unlock(&pin("not-the-pin")).expect_err("a wrong PIN");
    assert!(matches!(err, Error::WrongPin { tries_left: Some(4) }), "{err}");
    assert!(err.to_string().contains("4 tries left"), "{err}");
    // Signing anyway: refused before the card is asked.
    let err = session.sign(&savings.policy, &mut psbt).expect_err("locked");
    assert!(matches!(err, Error::Locked), "{err}");
    assert_eq!(psbt, unsigned);
    assert_eq!(session.transport().signed(), 0);

    // Four more wrong PINs block it; then even the right one does nothing.
    for left in [3, 2, 1] {
        let err = session.unlock(&pin("not-the-pin")).unwrap_err();
        assert!(matches!(err, Error::WrongPin { tries_left: Some(l) } if l == left), "{err}");
    }
    assert!(matches!(session.unlock(&pin("not-the-pin")), Err(Error::Blocked)));
    assert!(matches!(session.unlock(&pin(PIN)), Err(Error::Blocked)));
    assert!(matches!(session.sign(&savings.policy, &mut psbt), Err(Error::Locked)));
    assert_eq!(psbt, unsigned);
    assert_eq!(session.transport().signed(), 0);
    assert_eq!(session.transport().tries_left(), 0);
}

#[test]
fn a_card_that_isnt_device_signs_nothing() {
    let node = Node::start();
    let (_, key) = key_of(SimulatedCard::new(PIN));
    let (savings, mut psbt) = payment(&node, &key);
    let unsigned = psbt.clone();
    let mut other = unlocked(SimulatedCard::new(PIN));
    let err = other.sign(&savings.policy, &mut psbt).expect_err("another card");
    assert!(matches!(err, Error::NotThisCard(_)), "{err}");
    assert_eq!(psbt, unsigned);
    assert_eq!(other.transport().signed(), 0);
}

#[test]
fn a_mainnet_path_is_never_asked_for() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (savings, mut psbt) = payment(&node, &key);
    let unsigned = psbt.clone();

    // A payment that names DEVICE's key at mainnet's path, m/87'/0'/0'/0/0.
    for input in &mut psbt.inputs {
        for (_, path) in input.bip32_derivation.values_mut() {
            if path.as_ref().starts_with(DerivationPath::from_str("m/87'/1'/0'").unwrap().as_ref()) {
                let tail: Vec<_> = path.as_ref()[3..].to_vec();
                let mut mainnet: Vec<_> = DerivationPath::from_str("m/87'/0'/0'").unwrap().into();
                mainnet.extend(tail);
                *path = mainnet.into();
            }
        }
    }
    let mut session = unlocked(card);
    let err = session.sign(&savings.policy, &mut psbt).expect_err("a mainnet path");
    assert!(matches!(err, Error::NotThisWallet { .. }), "{err}");
    assert_eq!(session.transport().signed(), 0);

    // A real payment: every path the card derives is on the test network.
    psbt = unsigned;
    session.sign(&savings.policy, &mut psbt).expect("the card signs");
    let mainnet = DerivationPath::from_str("m/87'/0'").unwrap();
    for path in session.transport().derived() {
        assert!(!path.as_ref().starts_with(mainnet.as_ref()), "{path}");
    }
}

// ------------------------------------------- Savings with a beneficiary ----

#[test]
fn the_card_and_phone_or_helper_spend_savings_with_a_beneficiary() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN).high_s());
    let mut card = Some(card);
    for other in [Holder::Phone, Holder::Helper] {
        let (mut savings, _) = with_beneficiary(&node, &key);
        satkeep_satochip::check_policy(&savings.policy).expect("the card can sign this shape");
        let mut psbt = savings.build(Path::TwoOfThree, &node.new_address()).unwrap();
        let mut session = unlocked(card.take().unwrap());
        let added = session.sign(&savings.policy, &mut psbt).expect("the card signs");
        assert_eq!(added, psbt.inputs.len(), "one signature per coin");
        savings.sign(&mut psbt, &[other]);
        let tx = savings.finalize(&psbt).expect("the card and one more key are enough");
        assert_eq!(savings.path_used(&tx), Path::TwoOfThree);
        node.broadcast_and_confirm(&tx);
        let mut back = session.into_transport();
        back.reset();
        card = Some(back);
    }
}

#[test]
fn the_card_signs_the_yearly_check_in() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (mut savings, _) = with_beneficiary(&node, &key);
    let delays = savings.delays();
    let mut psbt = build_checkin(&mut savings.wallet, delays, FEE_RATE, FeeCeiling::DEFAULT).expect("a check-in");
    unlocked(card).sign(&savings.policy, &mut psbt).expect("the card signs the check-in");
    savings.sign(&mut psbt, &[Holder::Phone]);
    check_checkin(&savings.wallet, &psbt, delays, FeeCeiling::DEFAULT).expect("still a valid check-in");
    let tx = savings.finalize(&psbt).expect("the card and PHONE are enough");
    assert_eq!(savings.path_used(&tx), Path::TwoOfThree);
    node.broadcast_and_confirm(&tx);
}

#[test]
fn the_card_alone_cant_spend_savings_with_a_beneficiary_before_or_after_the_heir_delay() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (mut savings, funded_at) = with_beneficiary(&node, &key);
    let mut card = Some(card);
    // Before: through 2 of 3, and through the heir path one block early.
    // After: through either path. The card's signature is DEVICE's, so it
    // counts once in the 2 of 3 and not at all for HEIR.
    for (age, too_early) in [(u32::from(HEIR_DELAY) - 1, true), (u32::from(HEIR_DELAY) + 5, false)] {
        savings.age_to(&node, funded_at, age);
        for path in [Path::TwoOfThree, Path::Heir] {
            let mut psbt = savings.build_unchecked(path, &node.new_address());
            let mut session = unlocked(card.take().unwrap());
            session.sign(&savings.policy, &mut psbt).expect("the card signs as DEVICE");
            let err = savings.finalize(&psbt).expect_err("the card alone");
            match (path, too_early) {
                (Path::Heir, true) => assert!(matches!(err, SavingsError::TooEarly { .. }), "{err}"),
                _ => assert!(matches!(err, SavingsError::NotEnoughApprovals), "{path:?} at {age}: {err}"),
            }
            let reason = node.accepts(&savings.forced(&psbt, path)).expect_err("the node refuses the card alone");
            let expected = if path == Path::Heir && too_early { TOO_EARLY } else { SCRIPT_FAILED };
            assert!(reason.contains(expected), "{path:?} at {age}: {reason}");
            let mut back = session.into_transport();
            back.reset();
            card = Some(back);
        }
    }
}

#[test]
fn a_card_holding_the_heirs_key_signs_nothing() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    // The card's key is HEIR here, not DEVICE.
    let mut savings = Savings::with_heir_key(key, HEIR_DELAY);
    savings.fund(&node, Amount::from_btc(1.0).unwrap());
    let mut psbt = savings.build(Path::TwoOfThree, &node.new_address()).unwrap();
    // The card's key is read and compared with DEVICE's before any coin is
    // signed, so no signing command reaches it.
    refused(card, &savings.policy, &mut psbt, |e| matches!(e, Error::NotThisCard(_)));
}

#[test]
fn the_taproot_version_is_refused_before_the_card_is_asked_anything() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let mut savings = Savings::with_device_key_in(HeirShape::Taproot, key, Delays::with_heir(HEIR_DELAY).unwrap());
    savings.fund(&node, Amount::from_btc(1.0).unwrap());
    let mut psbt = savings.build(Path::TwoOfThree, &node.new_address()).unwrap();
    assert!(matches!(satkeep_satochip::check_policy(&savings.policy), Err(Error::NotP2wsh)));
    let unsigned = psbt.clone();
    let mut session = unlocked(card);
    let before = session.transport().commands().len();
    let err = session.sign(&savings.policy, &mut psbt).expect_err("the Taproot version");
    assert!(matches!(err, Error::NotP2wsh), "{err}");
    assert_eq!(psbt, unsigned);
    assert_eq!(session.transport().commands().len(), before, "nothing was sent to the card");
}

#[test]
fn a_coin_whose_script_has_another_heir_or_another_delay_is_refused() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (mut savings, _) = with_beneficiary(&node, &key);
    let mut card = card;
    let not_this_wallet = |e: &Error| matches!(e, Error::NotThisWallet { input: 0, .. });
    // The same PHONE, DEVICE (the card) and HELPER, with a different HEIR, or
    // the same HEIR with a different heir delay.
    for mut other in [savings.with_stranger_as_heir(HEIR_DELAY), savings.with_heir_added(HEIR_DELAY + 1)] {
        assert_eq!(other.policy.keys().get(satkeep_savings::Role::Device), Some(&key), "the card is DEVICE in both");
        assert_ne!(other.policy.export_descriptor(), savings.policy.export_descriptor());
        other.fund(&node, Amount::from_btc(1.0).unwrap());
        savings.sync(&node);

        // The other wallet's coin, signed for under this wallet's settings.
        let mut theirs = other.build(Path::TwoOfThree, &node.new_address()).unwrap();
        card = refused(card, &savings.policy, &mut theirs, not_this_wallet);
        // This wallet's coin, with the other wallet's script put in its place.
        let mut ours = savings.build(Path::TwoOfThree, &node.new_address()).unwrap();
        ours.inputs[0].witness_script = theirs.inputs[0].witness_script.clone();
        card = refused(card, &savings.policy, &mut ours, not_this_wallet);
    }
}

#[test]
fn a_wrong_pin_signs_nothing_for_savings_with_a_beneficiary() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (mut savings, _) = with_beneficiary(&node, &key);
    let mut psbt = savings.build(Path::TwoOfThree, &node.new_address()).unwrap();
    let unsigned = psbt.clone();
    let mut session = Card::open(card).unwrap();
    let err = session.unlock(&pin("not-the-pin")).expect_err("a wrong PIN");
    assert!(matches!(err, Error::WrongPin { tries_left: Some(4) }), "{err}");
    let err = session.sign(&savings.policy, &mut psbt).expect_err("locked");
    assert!(matches!(err, Error::Locked), "{err}");
    assert_eq!(psbt, unsigned);
    assert_eq!(session.transport().signed(), 0);
}

#[test]
fn a_coin_from_another_wallet_is_refused() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (savings, mut psbt) = payment(&node, &key);
    // Another wallet with the same DEVICE: its script for the same coin.
    let (other, other_psbt) = payment(&node, &key);
    psbt.inputs[0].witness_script = other_psbt.inputs[0].witness_script.clone();
    let unsigned = psbt.clone();
    let mut session = unlocked(card);
    let err = session.sign(&savings.policy, &mut psbt).expect_err("another wallet's script");
    assert!(matches!(err, Error::NotThisWallet { input: 0, .. }), "{err}");
    assert_eq!(psbt, unsigned);
    assert_eq!(session.transport().signed(), 0);
    drop(other);
}

#[test]
fn a_card_whose_signature_isnt_devices_is_refused() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN).lying());
    let (savings, mut psbt) = payment(&node, &key);
    let unsigned = psbt.clone();
    let err = unlocked(card).sign(&savings.policy, &mut psbt).expect_err("a wrong signature");
    assert!(matches!(err, Error::WrongSignature(0)), "{err}");
    assert_eq!(psbt, unsigned);
}

#[test]
fn signing_twice_is_refused() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let (savings, mut psbt) = payment(&node, &key);
    let mut session = unlocked(card);
    session.sign(&savings.policy, &mut psbt).unwrap();
    let signed = psbt.clone();
    assert!(matches!(session.sign(&savings.policy, &mut psbt), Err(Error::AlreadySigned)));
    assert_eq!(psbt, signed);
}

#[test]
fn a_mainnet_wallet_cant_be_made_for_the_card() {
    // Satkeep refuses a mainnet wallet outright; check_policy would refuse
    // one too, but SavingsPolicy never lets it exist.
    let (_, key) = key_of(SimulatedCard::new(PIN));
    let others = [(); 2].map(|_| satkeep_savings::HolderKey::generate().public_key(0));
    let keys = SavingsKeys::new(others[0].clone(), key, others[1].clone(), None).unwrap();
    assert!(SavingsPolicy::new(keys, Delays::none(), Network::Bitcoin).is_err());
}
