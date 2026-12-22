//! The calls the Satkeep iPhone app makes into `satkeep-savings` and
//! `satkeep-satochip`.
//!
//! - It has almost no rules of its own: they're those two crates'. The
//!   phone key's lock is here, and refusing a card with one PIN try left.
//! - It's fixed to signet. No call takes a network.
//! - No call takes or returns a private key or a recovery phrase, and no
//!   refusal repeats what was passed in. The phone key's unlock, `Z`, goes
//!   in and never comes out (`docs/phone-key-lock.md`), and so does a card's
//!   PIN.
//! - No call stores anything, uses the network or writes a log. The card
//!   calls send commands to a card, over a link that Swift gives.
//!
//! The list of calls is agreed before any code, and CI fails if what this
//! crate offers differs from it. See the README.

use std::str::FromStr;

use satkeep_savings::bitcoin::Network;
use satkeep_savings::checkin::HeirDelayRules;
use satkeep_savings::miniscript::Descriptor;
use satkeep_savings::miniscript::descriptor::DescriptorPublicKey;
use satkeep_savings::{Delays, Error, Role, SavingsKeys, SavingsPolicy};

mod card;
mod phone_key;

pub use card::{CardAnswer, CardKey, CardLink, CardLinkError, CardRefusal, CardStatus, card_key, card_status};

uniffi::setup_scaffolding!();

/// How many receive, and how many change, addresses [`savings_addresses`]
/// gives.
const ADDRESSES: u32 = 20;

/// Which build of the library this is.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LibraryInfo {
    /// This crate's version.
    pub version: String,
    /// The commit it was built from, or "unknown" if the build didn't say.
    pub commit: String,
}

/// A Savings wallet's descriptor and first addresses.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SavingsAddresses {
    /// With its checksum.
    pub descriptor: String,
    /// The first 20, in order.
    pub receive: Vec<String>,
    /// The first 20, in order.
    pub change: Vec<String>,
}

/// One of the keys passed to [`savings_addresses`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SavingsKey {
    Phone,
    Device,
    Helper,
    Heir,
}

/// Why [`savings_addresses`] refused. Says which key, never what was passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum Refusal {
    #[error("KeyNotReadable")]
    KeyNotReadable { key: SavingsKey },
    #[error("KeyShape")]
    KeyShape { key: SavingsKey },
    #[error("MainnetKey")]
    MainnetKey { key: SavingsKey },
    #[error("SameKey")]
    SameKey { first: SavingsKey, second: SavingsKey },
    #[error("HeirAndDelayMismatch")]
    HeirAndDelayMismatch,
    #[error("HeirDelayZero")]
    HeirDelayZero,
    #[error("HeirDelayTooShort")]
    HeirDelayTooShort,
    #[error("Other")]
    Other,
}

impl From<Role> for SavingsKey {
    fn from(role: Role) -> Self {
        match role {
            Role::Phone => Self::Phone,
            Role::Device => Self::Device,
            Role::Helper => Self::Helper,
            Role::Heir => Self::Heir,
        }
    }
}

impl From<Error> for Refusal {
    fn from(error: Error) -> Self {
        match error {
            Error::KeyShape(role) => Self::KeyShape { key: role.into() },
            Error::MainnetKey(role) => Self::MainnetKey { key: role.into() },
            Error::DuplicateKey(a, b) => Self::SameKey { first: a.into(), second: b.into() },
            Error::HeirAndDelayMismatch => Self::HeirAndDelayMismatch,
            Error::HeirDelayZero => Self::HeirDelayZero,
            Error::HeirDelayTooShort { .. } => Self::HeirDelayTooShort,
            // With no detail: some of satkeep-savings' errors carry text from
            // elsewhere.
            _ => Self::Other,
        }
    }
}

/// This crate's version, and the commit it was built from.
#[uniffi::export]
pub fn library_info() -> LibraryInfo {
    LibraryInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        commit: option_env!("SATKEEP_COMMIT").unwrap_or("unknown").into(),
    }
}

/// The Savings wallet these public keys make, on signet: its descriptor and
/// its first 20 receive and 20 change addresses. With `heir` and
/// `heir_delay` (in blocks), Savings with a beneficiary; with neither, plain
/// Savings.
///
/// Each key is text like `[fingerprint/87'/1'/0']tpub…/<0;1>/*`.
#[uniffi::export]
pub fn savings_addresses(
    phone: String,
    device: String,
    helper: String,
    heir: Option<String>,
    heir_delay: Option<u16>,
) -> Result<SavingsAddresses, Refusal> {
    let keys = SavingsKeys::new(
        read(&phone, SavingsKey::Phone)?,
        read(&device, SavingsKey::Device)?,
        read(&helper, SavingsKey::Helper)?,
        heir.map(|heir| read(&heir, SavingsKey::Heir)).transpose()?,
    )?;
    let delays = heir_delay.map_or(Ok(Delays::none()), Delays::with_heir)?;
    let policy = SavingsPolicy::new(keys, delays, Network::Signet)?;
    // SavingsPolicy::new alone accepts an heir delay of 1 block.
    if policy.has_heir() {
        HeirDelayRules::DEFAULT.check(delays)?;
    }
    let (receive, change) = policy.receive_and_change();
    Ok(SavingsAddresses {
        descriptor: policy.export_descriptor(),
        receive: addresses(&receive)?,
        change: addresses(&change)?,
    })
}

fn read(text: &str, key: SavingsKey) -> Result<DescriptorPublicKey, Refusal> {
    // The parser's error isn't passed on: it can repeat the text.
    DescriptorPublicKey::from_str(text).map_err(|_| Refusal::KeyNotReadable { key })
}

fn addresses(descriptor: &Descriptor<DescriptorPublicKey>) -> Result<Vec<String>, Refusal> {
    (0..ADDRESSES)
        .map(|i| {
            let script = descriptor.at_derivation_index(i).map_err(|_| Refusal::Other)?;
            Ok(script.address(Network::Signet).map_err(|_| Refusal::Other)?.to_string())
        })
        .collect()
}

// ------------------------------------------------------ the phone key ----

/// The public keys a phone key gives.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PhoneKeyInfo {
    /// 8 lowercase hex digits.
    pub fingerprint: String,
    /// `[fingerprint/87'/1'/0']tpub…/<0;1>/*`, as [`savings_addresses`]
    /// takes it.
    pub savings_key: String,
}

/// A new phone key: locked, and its public keys.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NewPhoneKey {
    /// The locked key, to keep in the Keychain. Opening it needs the chip.
    pub locked: Vec<u8>,
    pub info: PhoneKeyInfo,
}

/// What Swift needs from a locked key to ask the chip, read without opening
/// it. Not to be trusted for anything else.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LockedKeyHeader {
    /// `Q`, compressed: 33 bytes. Swift checks it's its own chip key's.
    pub chip_key: Vec<u8>,
    /// `E`, compressed: 33 bytes. The chip multiplies it by its key.
    pub one_time_key: Vec<u8>,
}

/// Why a phone key call refused. A fixed name, never what was passed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum PhoneKeyRefusal {
    #[error("ChipKeyNotReadable")]
    ChipKeyNotReadable,
    #[error("RandomFailed")]
    RandomFailed,
    #[error("LockedKeyNotReadable")]
    LockedKeyNotReadable,
    #[error("LockedKeyVersion")]
    LockedKeyVersion,
    #[error("DidNotOpen")]
    DidNotOpen,
    #[error("KeyDoesNotMatch")]
    KeyDoesNotMatch,
    #[error("Other")]
    Other,
}

impl From<phone_key::LockError> for PhoneKeyRefusal {
    fn from(error: phone_key::LockError) -> Self {
        use phone_key::LockError as E;
        match error {
            E::ChipKeyNotReadable => Self::ChipKeyNotReadable,
            E::RandomFailed => Self::RandomFailed,
            E::LockedKeyNotReadable => Self::LockedKeyNotReadable,
            E::LockedKeyVersion => Self::LockedKeyVersion,
            E::DidNotOpen => Self::DidNotOpen,
            E::KeyDoesNotMatch => Self::KeyDoesNotMatch,
        }
    }
}

impl From<phone_key::PublicKeys> for PhoneKeyInfo {
    fn from(keys: phone_key::PublicKeys) -> Self {
        Self {
            fingerprint: keys.fingerprint,
            savings_key: keys.savings_key,
        }
    }
}

/// Makes a new phone key from the phone's own random source and locks it to
/// the secure chip's public key, `chip_key`: 65 bytes, uncompressed, as
/// CryptoKit's `x963Representation` gives it. Returns the locked key and its
/// public keys. The 12 words never leave this call.
#[uniffi::export]
pub fn seal_new_phone_key(chip_key: Vec<u8>) -> Result<NewPhoneKey, PhoneKeyRefusal> {
    let (locked, keys) = phone_key::seal_new(&chip_key)?;
    Ok(NewPhoneKey {
        locked,
        info: keys.into(),
    })
}

/// The chip key `Q` and the one-time key `E` from a locked key, for Swift to
/// ask the chip. Opens nothing.
#[uniffi::export]
pub fn locked_key_header(locked: Vec<u8>) -> Result<LockedKeyHeader, PhoneKeyRefusal> {
    let header = phone_key::read(&locked)?;
    Ok(LockedKeyHeader {
        chip_key: header.chip_key.to_vec(),
        one_time_key: header.one_time_key.to_vec(),
    })
}

/// Opens `locked` with the chip's answer `Z`, and returns its public keys
/// only if they're exactly `expected`. Opens nothing for Swift: the key is
/// wiped before this returns.
///
/// `Z`'s 32 bytes come as four numbers, big-endian and in order (`unlock_0`
/// is bytes 0 to 7), because numbers cross from Swift without a buffer. As
/// bytes, UniFFI would leave two copies of `Z` in memory, unwiped.
#[uniffi::export]
pub fn check_phone_key(
    locked: Vec<u8>,
    unlock_0: u64,
    unlock_1: u64,
    unlock_2: u64,
    unlock_3: u64,
    expected: PhoneKeyInfo,
) -> Result<PhoneKeyInfo, PhoneKeyRefusal> {
    let unlock = phone_key::unlock_bytes(unlock_0, unlock_1, unlock_2, unlock_3);
    let expected = phone_key::PublicKeys {
        fingerprint: expected.fingerprint,
        savings_key: expected.savings_key,
    };
    Ok(phone_key::check(&locked, &unlock, &expected)?.into())
}
