//! The calls the Satkeep iPhone app makes into `satkeep-savings`.
//!
//! - It has no rules of its own: every rule is `satkeep-savings`'.
//! - It's fixed to signet. No call takes a network.
//! - No call takes or returns a private key or a recovery phrase, and no
//!   refusal repeats what was passed in.
//! - No call stores anything, uses the network or writes a log.
//!
//! The list of calls is agreed before any code, and CI fails if what this
//! crate offers differs from it. See the README.

use std::str::FromStr;

use satkeep_savings::bitcoin::Network;
use satkeep_savings::checkin::HeirDelayRules;
use satkeep_savings::miniscript::Descriptor;
use satkeep_savings::miniscript::descriptor::DescriptorPublicKey;
use satkeep_savings::{Delays, Error, Role, SavingsKeys, SavingsPolicy};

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
