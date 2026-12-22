//! A Satochip in memory, for tests: the commands Satkeep sends, answered as
//! the applet (protocol 0.12) answers them, from Satochip's applet and
//! client source. Its seed is fresh random bytes for each card and never
//! leaves it. It is not the real applet: the hardware steps in the README,
//! run on a real test card, are what check Satkeep against one.
//!
//! What it does like the applet:
//! - every command but select, status and opening the channel must come
//!   through the secure channel (0x9C20 otherwise), with the right MAC
//!   (0x9C23) and IV counter (0x9C22);
//! - keys and signatures need the PIN first (0x9C06); a wrong PIN costs a
//!   try (0x63Cx, x tries left) and the last one blocks the PIN (0x9C0C);
//! - keys come back as x-coordinates signed by themselves and by the
//!   authentikey; the channel's session key too;
//! - SIGN_TRANSACTION_HASH with key 0xFF signs with the key derived last,
//!   in DER, and (optionally) high-S, as the card doesn't normalise.
//!
//! It records which commands it ran, and which paths it derived, but never
//! a command's data: that would hold the PIN.

use std::ops::Range;

use satkeep_savings::bitcoin::NetworkKind;
use satkeep_savings::bitcoin::bip32::{ChildNumber, DerivationPath, Xpriv};
use satkeep_savings::bitcoin::hashes::{Hash, sha256};
use satkeep_savings::bitcoin::secp256k1::{Message, PublicKey, Secp256k1, SecretKey, ecdsa};
use zeroize::Zeroizing;

use crate::channel::card_side::{CardChannel, Refusal};
use crate::channel::{CLA, INS_INIT, INS_PROCESS, random};
use crate::{
    AID, Error, INS_GET_AUTHENTIKEY, INS_GET_EXTENDED_KEY, INS_GET_STATUS, INS_SIGN_HASH, INS_VERIFY_PIN, OK,
    Transport,
};

/// secp256k1's group order, for making high-S signatures.
const ORDER: [u8; 32] = [
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0xBA, 0xAE, 0xDC,
    0xE6, 0xAF, 0x48, 0xA0, 0x3B, 0xBF, 0xD2, 0x5E, 0x8C, 0xD0, 0x36, 0x41, 0x41,
];

/// A simulated Satochip, set up and seeded.
pub struct SimulatedCard {
    master: Xpriv,
    authentikey: SecretKey,
    pin: Zeroizing<Vec<u8>>,
    tries_left: u8,
    unlocked: bool,
    session: Option<SecretKey>,
    channel: Option<CardChannel>,
    last_derived: Option<SecretKey>,
    high_s: bool,
    lying: bool,
    channels: usize,
    channels_signed: Range<usize>,
    commands: Vec<u8>,
    derived: Vec<DerivationPath>,
}

impl SimulatedCard {
    /// The PIN tries Satkeep's test cards are set up with.
    pub const TRIES: u8 = 5;

    /// A card set up with `pin` and a fresh random seed.
    pub fn new(pin: &str) -> Self {
        let seed = Zeroizing::new(random::<32>().expect("random bytes"));
        Self {
            master: Xpriv::new_master(NetworkKind::Test, &seed[..]).expect("a valid seed"),
            authentikey: secret(),
            pin: Zeroizing::new(pin.as_bytes().to_vec()),
            tries_left: Self::TRIES,
            unlocked: false,
            session: None,
            channel: None,
            last_derived: None,
            high_s: false,
            lying: false,
            channels: 0,
            channels_signed: 0..usize::MAX,
            commands: Vec::new(),
            derived: Vec::new(),
        }
    }

    /// Gives every signature high-S, as a real card may.
    pub fn high_s(mut self) -> Self {
        self.high_s = true;
        self
    }

    /// Signs payments with some other key than the one asked for: a card
    /// that's broken, or not what it claims.
    pub fn lying(mut self) -> Self {
        self.lying = true;
        self
    }

    /// Signs only these channels (from 0) with its identity key, and the rest
    /// with some other key: a channel that something else opened.
    pub fn signing_only_channels(mut self, which: Range<usize>) -> Self {
        self.channels_signed = which;
        self
    }

    /// How many secure channels it has opened.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Changes the card's identity key, as another card would have.
    pub fn change_identity(&mut self) {
        self.authentikey = secret();
    }

    /// Takes the card off the reader and puts it back: it forgets the
    /// channel and the PIN.
    pub fn reset(&mut self) {
        self.unlocked = false;
        self.session = None;
        self.channel = None;
        self.last_derived = None;
    }

    /// Every command the card ran, by instruction byte, in order.
    pub fn commands(&self) -> &[u8] {
        &self.commands
    }

    /// How many hashes the card signed.
    pub fn signed(&self) -> usize {
        self.commands.iter().filter(|&&ins| ins == INS_SIGN_HASH).count()
    }

    /// Every path the card derived a key for.
    pub fn derived(&self) -> &[DerivationPath] {
        &self.derived
    }

    pub fn tries_left(&self) -> u8 {
        self.tries_left
    }

    fn status(&self) -> Vec<u8> {
        // Protocol 0.12, applet 0.5, PIN/PUK tries, no 2FA, seeded, set up,
        // secure channel needed, NFC on.
        vec![0, 12, 0, 5, self.tries_left, 1, Self::TRIES, 1, 0, 1, 1, 1, 0]
    }

    fn open_channel(&mut self, data: &[u8]) -> (Vec<u8>, u16) {
        let Ok(host) = PublicKey::from_slice(data) else { return (vec![], 0x6A80) };
        let session = secret();
        self.channel = Some(CardChannel::new(&session, &host));
        let x = &PublicKey::from_secret_key(&Secp256k1::new(), &session).serialize()[1..];
        let mut answer = chunk(x);
        let signature = self.sign(&session, &answer);
        answer.extend(chunk(&signature));
        let signer = if self.channels_signed.contains(&self.channels) { self.authentikey } else { secret() };
        self.channels += 1;
        let endorsement = self.sign(&signer, &answer);
        answer.extend(chunk(&endorsement));
        self.session = Some(session);
        (answer, OK)
    }

    /// One command from inside the channel.
    fn run(&mut self, apdu: &[u8]) -> (Vec<u8>, u16) {
        let Some((&[cla, ins, p1, _p2], data)) = split(apdu) else { return (vec![], 0x6700) };
        if cla != CLA {
            return (vec![], 0x6E00);
        }
        self.commands.push(ins);
        match ins {
            INS_VERIFY_PIN => self.verify_pin(data),
            INS_GET_AUTHENTIKEY => {
                let x = &PublicKey::from_secret_key(&Secp256k1::new(), &self.authentikey).serialize()[1..];
                let mut answer = chunk(x);
                let signature = self.sign(&self.authentikey, &answer);
                answer.extend(chunk(&signature));
                (answer, OK)
            }
            _ if !self.unlocked => (vec![], 0x9C06),
            INS_GET_EXTENDED_KEY => self.derive(p1, data),
            INS_SIGN_HASH => self.sign_hash(p1, data),
            _ => (vec![], 0x6D00),
        }
    }

    fn verify_pin(&mut self, pin: &[u8]) -> (Vec<u8>, u16) {
        if self.tries_left == 0 {
            return (vec![], 0x9C0C);
        }
        if pin == &self.pin[..] {
            self.tries_left = Self::TRIES;
            self.unlocked = true;
            return (vec![], OK);
        }
        self.unlocked = false;
        self.tries_left -= 1;
        if self.tries_left == 0 { (vec![], 0x9C0C) } else { (vec![], 0x63C0 | u16::from(self.tries_left)) }
    }

    fn derive(&mut self, depth: u8, data: &[u8]) -> (Vec<u8>, u16) {
        if data.len() != 4 * usize::from(depth) {
            return (vec![], 0x6700);
        }
        let path: DerivationPath = data
            .chunks(4)
            .map(|c| ChildNumber::from(u32::from_be_bytes(c.try_into().expect("4 bytes"))))
            .collect::<Vec<_>>()
            .into();
        let secp = Secp256k1::new();
        let child = self.master.derive_priv(&secp, &path).expect("derivable");
        self.derived.push(path);
        let key = child.private_key;
        let x = &PublicKey::from_secret_key(&secp, &key).serialize()[1..];
        let mut answer = child.chain_code.to_bytes().to_vec();
        answer.extend(chunk(x));
        let signature = self.sign(&key, &answer);
        answer.extend(chunk(&signature));
        let endorsement = self.sign(&self.authentikey, &answer);
        answer.extend(chunk(&endorsement));
        self.last_derived = Some(key);
        (answer, OK)
    }

    fn sign_hash(&mut self, key_number: u8, data: &[u8]) -> (Vec<u8>, u16) {
        if key_number != 0xFF {
            return (vec![], 0x9C10);
        }
        let Some(key) = self.last_derived else { return (vec![], 0x9C13) };
        let Ok(hash) = <[u8; 32]>::try_from(data) else { return (vec![], 0x6700) };
        let key = if self.lying { secret() } else { key };
        let signature = self.sign_digest(&key, hash);
        (signature, OK)
    }

    /// The card's signature of `message`'s SHA-256, in DER.
    fn sign(&self, key: &SecretKey, message: &[u8]) -> Vec<u8> {
        self.sign_digest(key, sha256::Hash::hash(message).to_byte_array())
    }

    fn sign_digest(&self, key: &SecretKey, digest: [u8; 32]) -> Vec<u8> {
        let signature = Secp256k1::new().sign_ecdsa(&Message::from_digest(digest), key);
        if !self.high_s {
            return signature.serialize_der().to_vec();
        }
        let mut compact = signature.serialize_compact();
        let high = order_minus(&compact[32..].try_into().expect("32 bytes"));
        compact[32..].copy_from_slice(&high);
        ecdsa::Signature::from_compact(&compact).expect("s below the order").serialize_der().to_vec()
    }
}

impl Transport for SimulatedCard {
    fn transmit(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), Error> {
        let Some((&[cla, ins, _, _], data)) = split(apdu) else { return Ok((vec![], 0x6700)) };
        Ok(match (cla, ins) {
            (0x00, 0xA4) if data == AID => {
                self.reset();
                (vec![], OK)
            }
            (0x00, 0xA4) => (vec![], 0x6A82),
            (CLA, INS_GET_STATUS) => (self.status(), OK),
            (CLA, INS_INIT) => self.open_channel(data),
            (CLA, INS_PROCESS) => {
                let Some(mut channel) = self.channel.take() else { return Ok((vec![], 0x9C21)) };
                let result = match channel.open(data) {
                    Err(Refusal::WrongMac) => (vec![], 0x9C23),
                    Err(Refusal::WrongIv) => (vec![], 0x9C22),
                    Err(Refusal::Malformed) => (vec![], 0x6700),
                    Ok(inner) => match self.run(&inner) {
                        (answer, OK) if !answer.is_empty() => (channel.seal(&answer), OK),
                        (_, sw) => (vec![], sw),
                    },
                };
                self.channel = Some(channel);
                result
            }
            (CLA, _) => (vec![], 0x9C20),
            _ => (vec![], 0x6E00),
        })
    }
}

/// A command's header and its data (after Lc, if any).
fn split(apdu: &[u8]) -> Option<(&[u8; 4], &[u8])> {
    let header: &[u8; 4] = apdu.get(..4)?.try_into().ok()?;
    match apdu.len() {
        4 => Some((header, &[])),
        n if n == 5 + usize::from(apdu[4]) => Some((header, &apdu[5..])),
        _ => None,
    }
}

fn chunk(data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(data);
    out
}

fn secret() -> SecretKey {
    loop {
        let bytes = Zeroizing::new(random::<32>().expect("random bytes"));
        if let Ok(key) = SecretKey::from_slice(&bytes[..]) {
            return key;
        }
    }
}

/// The curve order minus `s`.
fn order_minus(s: &[u8; 32]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut borrow = 0i16;
    for i in (0..32).rev() {
        let mut d = i16::from(ORDER[i]) - i16::from(s[i]) - borrow;
        borrow = if d < 0 {
            d += 256;
            1
        } else {
            0
        };
        out[i] = d as u8;
    }
    out
}
