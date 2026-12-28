// Portions ported from pysatochip (https://github.com/Toporin/pysatochip), Copyright (c) Toporin / Satochip, used under the MIT licence with permission.

//! A Satochip card as DEVICE, the second key of a Satkeep Savings wallet.
//! Test networks only. Both Savings shapes, both P2WSH and signed with ECDSA,
//! which the test cards' applet (v0.12) can do: plain Savings
//! (`wsh(sortedmulti(2,…))`) and, since brief 3.43, Savings with a
//! beneficiary (`wsh(or_d(multi(2,…),and_v(v:pkh(HEIR),older(N))))`). The
//! card signs only as DEVICE, one of the 2 of 3; never as HEIR. The Taproot
//! version of Savings with a beneficiary (unused) needs Schnorr, which these
//! cards don't have, so it's refused. See this crate's README.
//!
//! The commands sent to the card are ported from pysatochip 0.18.10's
//! `CardConnector.py` (`card_select`, `card_get_status`,
//! `card_verify_PIN_simple`, `card_bip32_get_authentikey`,
//! `card_bip32_get_extendedkey`, `card_bip32_get_xpub` and
//! `card_sign_transaction_hash`).
//!
//! Licence: MIT, with Satochip's permission, given by email on 24 December
//! 2026. pysatochip itself stays under LGPL-3.0. The line at the top of this
//! file is Satochip's one condition, so it stays, word for word (this
//! crate's README, "Where the code comes from").
//!
//! In three steps:
//!
//! 1. `Card::connect` (feature `card-reader`, over PC/SC) finds the card on a
//!    USB card reader and reads its status. Over anything else, such as a
//!    phone's NFC, [`Card::open`] does the same through a [`Transport`]. Both
//!    refuse a card that isn't a Satochip, isn't set up or has no seed.
//! 2. [`Card::unlock`] opens Satochip's secure channel and sends the PIN
//!    through it. A wrong PIN unlocks nothing and costs one of the card's
//!    tries.
//! 3. [`Card::public_key`] reads the card's key at `m/87'/1'/0'` (DEVICE's
//!    key for `satkeep create`), and [`Card::sign`] signs a Savings payment
//!    as DEVICE.
//!
//! The card has no screen: it signs whatever hash it's sent once unlocked.
//! So Satkeep checks everything first, without the card, and the person
//! approves the payment on the computer before the PIN is asked for:
//!
//! - the wallet is P2WSH Savings on a test network, with DEVICE one of the
//!   keys of its 2 of 3 and in no other part of its script;
//! - every coin is this wallet's, DEVICE's key is in it, and its script is
//!   the wallet's own (so the card signs only this wallet's coins);
//! - then the card's key at `m/87'/1'/0'` must be the wallet's DEVICE key,
//!   or nothing is sent to sign;
//! - each signature the card gives is checked against DEVICE's key before
//!   it's kept, and kept only if every coin was signed.
//!
//! The card's own signature alone moves nothing: Savings needs any 2 of
//! PHONE, DEVICE and HELPER, or, with a beneficiary, HEIR alone after the
//! heir delay, which DEVICE's signature can't stand in for.

mod channel;
#[cfg(feature = "card-reader")]
mod reader;
mod response;
#[cfg(feature = "simulated-card")]
pub mod simulator;
#[cfg(test)]
mod vectors;

use std::fmt;
use std::str::FromStr;

use satkeep_savings::bitcoin::bip32::{ChainCode, ChildNumber, DerivationPath, Fingerprint, Xpub};
use satkeep_savings::bitcoin::hashes::{Hash, hash160};
use satkeep_savings::bitcoin::psbt::Psbt;
use satkeep_savings::bitcoin::secp256k1::{Message, PublicKey, Secp256k1};
use satkeep_savings::bitcoin::sighash::{EcdsaSighashType, SighashCache};
use satkeep_savings::bitcoin::{Network, NetworkKind, ecdsa};
use satkeep_savings::miniscript::descriptor::{DescriptorPublicKey, WshInner};
use satkeep_savings::miniscript::{Descriptor, ForEachKey, Terminal};
use satkeep_savings::{Role, SavingsPolicy};
use zeroize::Zeroizing;

use channel::{CLA, Channel, Opening};
#[cfg(feature = "card-reader")]
pub use reader::PcscReader;
use response::Endorsement;

/// The path of DEVICE's key on the card: the same test-only placeholder
/// every Satkeep key uses (BIP 87 multisig, test network, account 0).
pub const KEY_PATH: &str = "m/87'/1'/0'";

/// The Satochip applet's ID, for selecting it ("SatoChip").
const AID: [u8; 8] = *b"SatoChip";

const INS_GET_STATUS: u8 = 0x3C;
const INS_VERIFY_PIN: u8 = 0x42;
const INS_GET_EXTENDED_KEY: u8 = 0x6D;
const INS_GET_AUTHENTIKEY: u8 = 0x73;
const INS_SIGN_HASH: u8 = 0x7A;

/// SIGN_TRANSACTION_HASH's key number for "the BIP32 key derived last".
const LAST_DERIVED: u8 = 0xFF;
/// BIP32_GET_EXTENDED_KEY's options: pysatochip's default (0x40), and the
/// same with the card's derivation cache emptied (0x80) when it's full.
const DERIVE: u8 = 0x40;
const DERIVE_EMPTYING_CACHE: u8 = 0xC0;

/// The oldest applet protocol this crate speaks: 0.12, the test cards'. It's
/// the first with a secure channel for every command.
const MIN_PROTOCOL: (u8, u8) = (0, 12);

/// The applet's PIN is 4 to 16 bytes.
const MIN_PIN: usize = 4;
const MAX_PIN: usize = 16;

/// Status words.
const OK: u16 = 0x9000;
const SW_WRONG_PIN_LEGACY: u16 = 0x9C02;
const SW_NO_MEMORY: u16 = 0x9C01;
const SW_SETUP_NOT_DONE: u16 = 0x9C04;
const SW_PIN_REQUIRED: u16 = 0x9C06;
const SW_BLOCKED: u16 = 0x9C0C;
const SW_NO_SEED: u16 = 0x9C14;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no card reader found: plug the reader in")]
    NoReader,
    #[error("no Satochip found: put the card on the reader")]
    NotFound,
    #[error("the card reader is in use by another program: close it and try again")]
    InUse,
    #[error("the card reader failed: {0}")]
    Reader(String),
    #[error("this card isn't a Satochip")]
    NotSatochip,
    #[error("this Satochip's applet ({0}.{1}) is older than Satkeep supports (0.12)")]
    TooOld(u8, u8),
    #[error("this Satochip isn't set up yet (no PIN)")]
    NotSetUp,
    #[error("this Satochip has no seed yet, so it has no keys")]
    NoSeed,
    #[error("this Satochip has Satochip's second-factor approval turned on, which Satkeep doesn't support")]
    SecondFactor,
    #[error("a card PIN is {MIN_PIN} to {MAX_PIN} characters; nothing was sent to the card")]
    PinLength,
    #[error("wrong PIN; nothing was signed. {}", tries_left_text(*.tries_left))]
    WrongPin { tries_left: Option<u8> },
    #[error("the card's PIN is blocked after too many wrong tries; nothing was signed")]
    Blocked,
    #[error("the card needs its PIN first")]
    Locked,
    #[error("the card was asked for a key outside Satkeep's test-network path ({0}); nothing was sent")]
    NotTestPath(DerivationPath),
    #[error("Satkeep can't use a card for this wallet: it's for test networks only")]
    Mainnet,
    #[error(
        "a card can sign only P2WSH Savings, with or without a beneficiary; this wallet is the \
         Taproot version, which needs Schnorr signing that the card doesn't have"
    )]
    NotP2wsh,
    #[error("this wallet's DEVICE key isn't one of the keys of its 2 of 3, so a card won't sign for it")]
    DeviceNotInTwoOfThree,
    #[error("this Savings wallet's DEVICE key isn't from this card (fingerprint {0}); is it the right card?")]
    NotThisCard(Fingerprint),
    #[error("coin {input} in this payment isn't one DEVICE can sign for this wallet: {why}; nothing was signed")]
    NotThisWallet { input: usize, why: &'static str },
    #[error("DEVICE has already approved this payment")]
    AlreadySigned,
    #[error("the card gave a key or signature that isn't DEVICE's for coin {0}; nothing was kept")]
    WrongSignature(usize),
    #[error("the card's answer didn't make sense ({0}); nothing was kept")]
    BadAnswer(&'static str),
    #[error("the card refused (status {0:04X}); nothing was signed")]
    Refused(u16),
    #[error("couldn't get random bytes from the operating system")]
    Random,
}

fn tries_left_text(tries_left: Option<u8>) -> String {
    match tries_left {
        Some(1) => "1 try left before the card blocks its PIN for good.".into(),
        Some(n) => format!("{n} tries left before the card blocks its PIN for good."),
        None => "Each wrong PIN uses up one of the card's tries.".into(),
    }
}

/// One command's link to a card. `PcscReader` (feature `card-reader`) talks
/// to a card on a reader; the simulated card (feature `simulated-card`) is one
/// in memory.
pub trait Transport {
    /// Sends one command and returns the card's answer and status word.
    fn transmit(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), Error>;
}

/// The card's PIN. Wiped from memory when dropped, and never shown:
/// `Debug` leaves it out.
pub struct Pin(Zeroizing<Vec<u8>>);

impl Pin {
    /// Refuses a PIN shorter or longer than the applet allows (so it can't
    /// be right) before it can cost one of the card's tries.
    pub fn new(text: &str) -> Result<Self, Error> {
        let bytes = text.as_bytes();
        if !(MIN_PIN..=MAX_PIN).contains(&bytes.len()) {
            return Err(Error::PinLength);
        }
        Ok(Self(Zeroizing::new(bytes.to_vec())))
    }
}

impl fmt::Debug for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pin(..)")
    }
}

/// What the card says about itself before it's unlocked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub protocol: (u8, u8),
    pub applet: (u8, u8),
    pub pin_tries_left: u8,
}

/// A Satochip card, found and checked.
pub struct Card<T: Transport> {
    transport: T,
    status: Status,
    channel: Option<Channel>,
    /// The authentikey's signature of every channel opened before the
    /// authentikey was known. All of them have to check, not only the last:
    /// one of them carried the PIN.
    endorsements: Vec<Endorsement>,
    /// The card's fixed identity key, read once unlocked; every key the card
    /// derives comes signed by it.
    authentikey: Option<PublicKey>,
}

#[cfg(feature = "card-reader")]
impl Card<PcscReader> {
    /// The first Satochip on any reader, held for this program alone until
    /// dropped.
    pub fn connect() -> Result<Self, Error> {
        reader::connect()
    }
}

impl<T: Transport> Card<T> {
    /// Selects the Satochip applet on `transport`'s card and reads its
    /// status. Sends no PIN and no secure channel yet.
    pub fn open(mut transport: T) -> Result<Self, Error> {
        let mut select = vec![0x00, 0xA4, 0x04, 0x00, AID.len() as u8];
        select.extend_from_slice(&AID);
        if transport.transmit(&select)?.1 != OK {
            return Err(Error::NotSatochip);
        }
        let (answer, sw) = transport.transmit(&[CLA, INS_GET_STATUS, 0x00, 0x00])?;
        match sw {
            OK => {}
            SW_SETUP_NOT_DONE => return Err(Error::NotSetUp),
            other => return Err(Error::Refused(other)),
        }
        // Protocol, applet version and tries, then (from 0.12) the flags.
        if answer.len() < 4 {
            return Err(Error::BadAnswer("a status too short"));
        }
        let protocol = (answer[0], answer[1]);
        if protocol < MIN_PROTOCOL || answer.len() < 12 {
            return Err(Error::TooOld(answer[0], answer[1]));
        }
        let status = Status { protocol, applet: (answer[2], answer[3]), pin_tries_left: answer[4] };
        let (second_factor, seeded, set_up) = (answer[8] != 0, answer[9] != 0, answer[10] != 0);
        if !set_up {
            return Err(Error::NotSetUp);
        }
        if !seeded {
            return Err(Error::NoSeed);
        }
        if second_factor {
            return Err(Error::SecondFactor);
        }
        Ok(Self { transport, status, channel: None, endorsements: vec![], authentikey: None })
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// Opens the secure channel and sends `pin` through it, once. Then reads
    /// the card's authentikey, and checks it signed each channel used. That can
    /// only be known after the PIN is sent, so this can't keep the PIN from a
    /// false card. But it never succeeds unless one identity key signed every
    /// channel, the one that carried the PIN included. It doesn't check that
    /// the key is a genuine card's.
    pub fn unlock(&mut self, pin: &Pin) -> Result<(), Error> {
        let (_, sw) = self.send(INS_VERIFY_PIN, 0x00, 0x00, &pin.0)?;
        match sw {
            OK => {}
            sw if sw & 0xFFC0 == 0x63C0 => return Err(Error::WrongPin { tries_left: Some((sw & 0x3F) as u8) }),
            SW_WRONG_PIN_LEGACY => return Err(Error::WrongPin { tries_left: None }),
            SW_BLOCKED => return Err(Error::Blocked),
            SW_SETUP_NOT_DONE => return Err(Error::NotSetUp),
            other => return Err(Error::Refused(other)),
        }
        let (answer, sw) = self.send(INS_GET_AUTHENTIKEY, 0x00, 0x00, &[])?;
        match sw {
            OK => {}
            SW_NO_SEED => return Err(Error::NoSeed),
            other => return Err(Error::Refused(other)),
        }
        let authentikey = response::authentikey(&answer)?;
        let checked = match self.authentikey {
            // Unlocked before: every channel's signature is already checked.
            Some(known) if known == authentikey => Ok(()),
            Some(_) => Err(Error::BadAnswer("another identity key than before")),
            None => self.endorsements.iter().try_for_each(|endorsement| endorsement.check(&authentikey)),
        };
        if checked.is_err() {
            // The signatures are kept, so unlocking again fails too.
            self.channel = None;
            return checked;
        }
        self.endorsements.clear();
        self.authentikey = Some(authentikey);
        Ok(())
    }

    /// The card's key for Savings, as `[fingerprint/87'/1'/0']tpub…/<0;1>/*`:
    /// DEVICE's key. Needs the card unlocked.
    pub fn public_key(&mut self) -> Result<DescriptorPublicKey, Error> {
        let path = DerivationPath::from_str(KEY_PATH).expect("valid path");
        let (master, _) = self.derive(&[])?;
        let (parent, _) = self.derive(&path[..2])?;
        let (key, chain_code) = self.derive(path.as_ref())?;
        // An answer says neither its path nor its place in the order, so an
        // earlier one could be given again. The first answer can only be the
        // master key's, and the second only that or its own, so three
        // different keys are the right three.
        if master == parent || parent == key || master == key {
            return Err(Error::BadAnswer("the same key for two paths"));
        }
        let xpub = Xpub {
            network: NetworkKind::Test,
            depth: 3,
            parent_fingerprint: fingerprint(&parent),
            child_number: path[2],
            public_key: key,
            chain_code,
        };
        let master = fingerprint(&master);
        Ok(DescriptorPublicKey::from_str(&format!("[{master}/87'/1'/0']{xpub}/<0;1>/*"))
            .expect("a well-formed descriptor key"))
    }

    /// Signs every coin of `psbt` as DEVICE, for the Savings wallet `policy`
    /// (plain, or with a beneficiary). Returns how many signatures it added.
    ///
    /// Checks the payment first (see the crate's notes), then that this
    /// card is DEVICE, before sending anything to sign. Leaves `psbt` as it
    /// was unless every coin is signed and every signature checks.
    pub fn sign(&mut self, policy: &SavingsPolicy, psbt: &mut Psbt) -> Result<usize, Error> {
        check_policy(policy)?;
        if self.authentikey.is_none() {
            return Err(Error::Locked);
        }
        let device = policy.keys().get(Role::Device).expect("DEVICE is always there");
        let plan = plan(policy, device, psbt)?;
        let ours = self.public_key()?;
        if &ours != device {
            return Err(Error::NotThisCard(ours.master_fingerprint()));
        }

        let secp = Secp256k1::verification_only();
        let mut signatures = Vec::with_capacity(plan.len());
        for step in &plan {
            let (key, _) = self.derive(step.path.as_ref())?;
            if key != step.key {
                return Err(Error::WrongSignature(step.input));
            }
            let (answer, sw) = self.send(INS_SIGN_HASH, LAST_DERIVED, 0x00, step.sighash.as_ref())?;
            match sw {
                OK => {}
                SW_PIN_REQUIRED => return Err(Error::Locked),
                other => return Err(Error::Refused(other)),
            }
            // The card's signature may be high-S; Bitcoin relays only low-S.
            let signature = response::low_s(&answer)?;
            if secp.verify_ecdsa(&step.sighash, &signature, &step.key).is_err() {
                return Err(Error::WrongSignature(step.input));
            }
            signatures.push((step.input, step.key, signature));
        }

        for (input, key, signature) in signatures {
            psbt.inputs[input].partial_sigs.insert(
                satkeep_savings::bitcoin::PublicKey::new(key),
                ecdsa::Signature { signature, sighash_type: EcdsaSighashType::All },
            );
        }
        Ok(plan.len())
    }

    /// The key and chain code at `path`, read from the card and checked
    /// against its authentikey. Refuses, before sending anything, any path
    /// outside Satkeep's test-network one.
    fn derive(&mut self, path: &[ChildNumber]) -> Result<(PublicKey, ChainCode), Error> {
        check_test_path(path)?;
        let authentikey = self.authentikey.ok_or(Error::Locked)?;
        let data: Vec<u8> = path.iter().flat_map(|c| u32::from(*c).to_be_bytes()).collect();
        let depth = path.len() as u8;
        let (mut answer, mut sw) = self.send(INS_GET_EXTENDED_KEY, depth, DERIVE, &data)?;
        if sw == SW_NO_MEMORY {
            (answer, sw) = self.send(INS_GET_EXTENDED_KEY, depth, DERIVE_EMPTYING_CACHE, &data)?;
        }
        match sw {
            OK => response::extended_key(&answer, &authentikey),
            SW_PIN_REQUIRED => Err(Error::Locked),
            SW_NO_SEED => Err(Error::NoSeed),
            other => Err(Error::Refused(other)),
        }
    }

    /// Sends one command through the secure channel, opening it first if
    /// needed, and returns the decrypted answer and the status word. If the
    /// card has lost the channel (it forgets it when reset), opens a new one
    /// and sends the command again, once, as pysatochip does. Never the PIN:
    /// the status word that says so isn't authenticated, so the card may have
    /// read it, and a second go could use a second try.
    fn send(&mut self, ins: u8, p1: u8, p2: u8, data: &[u8]) -> Result<(Zeroizing<Vec<u8>>, u16), Error> {
        let lc = u8::try_from(data.len()).map_err(|_| Error::BadAnswer("a command too long for the card"))?;
        let mut apdu = Zeroizing::new(vec![CLA, ins, p1, p2, lc]);
        apdu.extend_from_slice(data);
        let mut retried = false;
        loop {
            if self.channel.is_none() {
                self.open_channel()?;
            }
            let channel = self.channel.as_mut().expect("just opened");
            let wrapped = channel.wrap(&apdu)?;
            let (answer, sw) = self.transport.transmit(&wrapped)?;
            match sw {
                // Secure channel needed, not open, wrong IV, wrong MAC.
                0x9C20..=0x9C23 => {
                    self.channel = None;
                    if retried || ins == INS_VERIFY_PIN {
                        return Ok((Zeroizing::new(Vec::new()), sw));
                    }
                    retried = true;
                }
                OK => return Ok((channel.unwrap(&answer)?, sw)),
                _ => return Ok((Zeroizing::new(Vec::new()), sw)),
            }
        }
    }

    fn open_channel(&mut self) -> Result<(), Error> {
        let opening = Opening::new()?;
        let (answer, sw) = self.transport.transmit(&opening.command())?;
        if sw != OK {
            return Err(Error::Refused(sw));
        }
        let (card_key, endorsement) = response::channel_key(&answer)?;
        match self.authentikey {
            Some(authentikey) => endorsement.check(&authentikey)?,
            None => self.endorsements.push(endorsement),
        }
        self.channel = Some(opening.finish(&card_key));
        Ok(())
    }

    /// The transport, for tests that look at what the card was sent.
    #[cfg(feature = "simulated-card")]
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// The transport back, for tests that use the same card again.
    #[cfg(feature = "simulated-card")]
    pub fn into_transport(self) -> T {
        self.transport
    }
}

/// Refuses a wallet a card can't sign for, before looking for a card:
/// - one on mainnet (Satkeep makes none, but this doesn't rely on it);
/// - anything but P2WSH, such as the Taproot version of Savings with a
///   beneficiary, which needs Schnorr;
/// - a wallet whose DEVICE key isn't exactly one of the three keys of its
///   2 of 3 (`sortedmulti(2,…)`, or the `multi(2,…)` that `or_d` tries
///   first), or that appears anywhere else in its script, such as behind
///   the heir delay. So the card only ever signs as DEVICE, in the 2 of 3.
///
/// [`SavingsPolicy`] only ever builds these shapes, with DEVICE in the
/// 2 of 3; this checks it rather than relying on it.
pub fn check_policy(policy: &SavingsPolicy) -> Result<(), Error> {
    if policy.network() == Network::Bitcoin {
        return Err(Error::Mainnet);
    }
    let Descriptor::Wsh(wsh) = policy.descriptor() else {
        return Err(Error::NotP2wsh);
    };
    let device = policy.keys().get(Role::Device).expect("DEVICE is always there");
    let two_of_three: &[DescriptorPublicKey] = match wsh.as_inner() {
        WshInner::SortedMulti(multi) if multi.k() == 2 => multi.pks(),
        WshInner::Ms(ms) => match &ms.node {
            Terminal::OrD(first, _) => match &first.node {
                Terminal::Multi(multi) if multi.k() == 2 => multi.data(),
                _ => &[],
            },
            _ => &[],
        },
        _ => &[],
    };
    let mut times_in_script = 0;
    policy.descriptor().for_each_key(|key| {
        times_in_script += usize::from(key == device);
        true
    });
    if two_of_three.len() != 3 || !two_of_three.contains(device) || times_in_script != 1 {
        return Err(Error::DeviceNotInTwoOfThree);
    }
    Ok(())
}

/// Paths the card may be asked for: the master key and `m/87'/1'` (for
/// fingerprints), and anything under `m/87'/1'/0'`. Coin type 1' is every
/// test network's; mainnet's is 0'.
fn check_test_path(path: &[ChildNumber]) -> Result<(), Error> {
    let allowed = [hardened(87), hardened(1), hardened(0)];
    let fine = match path.len() {
        0..=2 => path == &allowed[..path.len()],
        _ => path[..3] == allowed,
    };
    if fine { Ok(()) } else { Err(Error::NotTestPath(DerivationPath::from(path.to_vec()))) }
}

fn hardened(index: u32) -> ChildNumber {
    ChildNumber::from_hardened_idx(index).expect("small index")
}

fn fingerprint(key: &PublicKey) -> Fingerprint {
    let hash = hash160::Hash::hash(&key.serialize()).to_byte_array();
    Fingerprint::from([hash[0], hash[1], hash[2], hash[3]])
}

/// One coin for the card to sign.
struct Step {
    input: usize,
    /// From the master key: `m/87'/1'/0'/{0,1}/i`.
    path: DerivationPath,
    /// DEVICE's key for this coin, from the wallet (not from the card).
    key: PublicKey,
    sighash: Message,
}

/// What the card will sign, checked without the card: each coin must be
/// one of this wallet's (its script, rebuilt from the wallet at the coin's
/// index, matches the coin and the PSBT's witness script), with DEVICE's
/// key in it, signing all (SIGHASH_ALL). The coin's amount is checked
/// against the wallet's own record by the caller (the CLI does, before
/// showing the payment).
fn plan(policy: &SavingsPolicy, device: &DescriptorPublicKey, psbt: &Psbt) -> Result<Vec<Step>, Error> {
    let DescriptorPublicKey::MultiXPub(device_xkey) = device else {
        return Err(Error::BadAnswer("DEVICE's key isn't an extended key"));
    };
    let origin = device_xkey.origin.as_ref().map(|(fp, path)| (*fp, path.clone()));
    let Some((device_fingerprint, origin_path)) = origin else {
        return Err(Error::BadAnswer("DEVICE's key has no origin"));
    };
    if origin_path != DerivationPath::from_str(KEY_PATH).expect("valid path") {
        return Err(Error::NotTestPath(origin_path));
    }
    let branches = policy.descriptor().clone().into_single_descriptors().map_err(|_| Error::NotP2wsh)?;
    if psbt.inputs.len() != psbt.unsigned_tx.input.len() {
        return Err(Error::NotThisWallet { input: 0, why: "the payment's inputs don't match its transaction" });
    }

    let secp = Secp256k1::verification_only();
    let mut cache = SighashCache::new(&psbt.unsigned_tx);
    let mut steps = Vec::with_capacity(psbt.inputs.len());
    for (input, meta) in psbt.inputs.iter().enumerate() {
        let refuse = |why| Error::NotThisWallet { input, why };
        if let Some(kind) = meta.sighash_type {
            if kind.ecdsa_hash_ty() != Ok(EcdsaSighashType::All) {
                return Err(refuse("it asks for a signature that doesn't cover the whole payment"));
            }
        }
        let utxo = meta.witness_utxo.as_ref().ok_or_else(|| refuse("its amount is missing"))?;
        let script = meta.witness_script.as_ref().ok_or_else(|| refuse("its script is missing"))?;
        // DEVICE's entry: m/87'/1'/0'/{0,1}/i under DEVICE's fingerprint.
        let entry = meta.bip32_derivation.iter().find_map(|(key, (fp, path))| {
            let tail = path.as_ref().strip_prefix(origin_path.as_ref())?;
            (*fp == device_fingerprint && tail.len() == 2).then(|| (*key, path.clone(), tail[0], tail[1]))
        });
        let (claimed, path, branch, index) = entry.ok_or_else(|| refuse("DEVICE's key isn't in it"))?;
        let (ChildNumber::Normal { index: branch }, ChildNumber::Normal { index }) = (branch, index) else {
            return Err(refuse("DEVICE's key path is wrong"));
        };
        let keychain = branches.get(branch as usize).ok_or_else(|| refuse("DEVICE's key path is wrong"))?;
        let key = device_xkey
            .xkey
            .derive_pub(&secp, &[ChildNumber::Normal { index: branch }, ChildNumber::Normal { index }])
            .map_err(|_| refuse("DEVICE's key path is wrong"))?
            .public_key;
        if key != claimed {
            return Err(refuse("the key it names for DEVICE isn't DEVICE's"));
        }
        let ours = keychain.at_derivation_index(index).map_err(|_| refuse("DEVICE's key path is wrong"))?;
        if ours.script_pubkey() != utxo.script_pubkey {
            return Err(refuse("it isn't a coin of this wallet"));
        }
        if ours.explicit_script().ok().as_ref() != Some(script) {
            return Err(refuse("its script isn't this wallet's"));
        }
        if meta.partial_sigs.contains_key(&satkeep_savings::bitcoin::PublicKey::new(key)) {
            return Err(Error::AlreadySigned);
        }
        let sighash = cache
            .p2wsh_signature_hash(input, script, utxo.value, EcdsaSighashType::All)
            .map_err(|_| refuse("it isn't in the transaction"))?;
        steps.push(Step { input, path, key, sighash: Message::from_digest(sighash.to_byte_array()) });
    }
    if steps.is_empty() {
        return Err(Error::NotThisWallet { input: 0, why: "the payment has no coins" });
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> Vec<ChildNumber> {
        DerivationPath::from_str(text).unwrap().into()
    }

    #[test]
    fn only_test_network_paths_are_allowed() {
        for fine in ["m", "m/87'", "m/87'/1'", "m/87'/1'/0'", "m/87'/1'/0'/0/7", "m/87'/1'/0'/1/0"] {
            assert!(check_test_path(&path(fine)).is_ok(), "{fine}");
        }
        for refused in ["m/87'/0'", "m/87'/0'/0'", "m/87'/0'/0'/0/0", "m/84'/1'/0'", "m/87'/1'/1'", "m/87'/1", "m/0"] {
            assert!(matches!(check_test_path(&path(refused)), Err(Error::NotTestPath(_))), "{refused}");
        }
    }

    #[test]
    fn a_pin_that_cant_be_right_is_refused_before_the_card() {
        assert!(matches!(Pin::new(""), Err(Error::PinLength)));
        assert!(matches!(Pin::new("123"), Err(Error::PinLength)));
        assert!(matches!(Pin::new(&"1".repeat(17)), Err(Error::PinLength)));
        let pin = Pin::new("1234").unwrap();
        assert_eq!(format!("{pin:?}"), "Pin(..)");
    }

    #[test]
    fn wrong_pin_messages_count_down() {
        let text = |tries_left| Error::WrongPin { tries_left }.to_string();
        assert!(text(Some(4)).contains("4 tries left"));
        assert!(text(Some(1)).contains("1 try left"));
        assert!(text(None).contains("one of the card's tries"));
    }
}
