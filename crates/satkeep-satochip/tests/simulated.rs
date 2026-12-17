//! A Satochip as DEVICE for plain Savings, on regtest, against the
//! simulated card (this crate's `simulated-card` feature).
//!
//! Allowed: the card plus PHONE, or plus HELPER, spends; a card that signs
//! high-S still gives signatures the node relays. Forbidden: the card alone;
//! signing with a wrong PIN, or without one; a card that isn't the wallet's
//! DEVICE; a path outside the test network's; a wallet with a beneficiary;
//! a coin that isn't the wallet's; a card whose signature isn't DEVICE's.
//! In each forbidden case the card signs nothing, and the PSBT is left as
//! it was.
//!
//! Needs `BITCOIND_EXE`, like the other regtest tests. Keys are fresh for
//! each test, and the PINs are test PINs for simulated cards. Nothing here
//! prints a key or a PIN.

#[path = "../../satkeep-savings/tests/common/mod.rs"]
mod common;

use std::str::FromStr;

use common::{Holder, Node, Path, Savings};
use satkeep_satochip::simulator::SimulatedCard;
use satkeep_satochip::{Card, Error, Pin};
use satkeep_savings::bitcoin::bip32::DerivationPath;
use satkeep_savings::bitcoin::psbt::Psbt;
use satkeep_savings::bitcoin::{Amount, Network};
use satkeep_savings::miniscript::descriptor::DescriptorPublicKey;
use satkeep_savings::{Delays, Error as SavingsError, SavingsKeys, SavingsPolicy};

const PIN: &str = "test-pin-1";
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

#[test]
fn a_wallet_with_a_beneficiary_is_refused_for_now() {
    let node = Node::start();
    let (card, key) = key_of(SimulatedCard::new(PIN));
    let mut savings = Savings::with_device_key(key, Delays::with_heir(20).unwrap());
    savings.fund(&node, Amount::from_btc(1.0).unwrap());
    let mut psbt = savings.build(Path::TwoOfThree, &node.new_address()).unwrap();
    let unsigned = psbt.clone();
    let mut session = unlocked(card);
    let before = session.transport().commands().len();
    assert!(savings.policy.export_descriptor().starts_with("wsh(or_d("), "the P2WSH beneficiary shape");
    let err = session.sign(&savings.policy, &mut psbt).expect_err("a wallet with a beneficiary");
    assert!(matches!(err, Error::NotPlainSavings), "{err}");
    assert_eq!(psbt, unsigned);
    assert_eq!(session.transport().commands().len(), before, "nothing was sent to the card");
    assert!(matches!(satkeep_satochip::check_policy(&savings.policy), Err(Error::NotPlainSavings)));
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
