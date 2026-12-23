//! Reading a Satkeep card (a Satochip) held to the iPhone: its status, and
//! its Savings public key.
//!
//! - Every rule is `satkeep-satochip`'s: the commands, the secure channel,
//!   the PIN rules and the checks on each answer. This only joins it to a
//!   link that Swift gives, [`CardLink`], and refuses a card with one PIN
//!   try left.
//! - Nothing here signs, sets up a card, changes a PIN or resets a card.
//! - The PIN goes in as numbers and never comes out. It crosses the link only
//!   inside the card's secure channel, and it's wiped when the call ends.

use std::cell::Cell;
use std::sync::Arc;

use satkeep_satochip::{Card, Error, Pin, Transport};
use zeroize::Zeroizing;

/// The longest PIN a card takes, and what two 64-bit numbers hold.
const PIN_LEN: usize = 16;
/// The shortest PIN a card takes.
const MIN_PIN_LEN: usize = 4;

/// The card's answer to one command.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CardAnswer {
    pub data: Vec<u8>,
    /// The two status bytes that end it, as one number.
    pub status: u16,
}

/// Why a command got no answer. Either way, nothing more is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum CardLinkError {
    /// The card went away.
    #[error("Moved")]
    Moved,
    /// The NFC session ended.
    #[error("Ended")]
    Ended,
}

/// Swift broke the link in a way that isn't one of the two. It can't be
/// trusted with another command, so it's over.
impl From<uniffi::UnexpectedUniFFICallbackError> for CardLinkError {
    fn from(_: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Ended
    }
}

/// A link to one card, which Swift makes and Rust calls. It carries bytes and
/// has no rules.
#[uniffi::export(foreign)]
pub trait CardLink: Send + Sync {
    /// Sends one command and waits for the card's answer.
    fn send(&self, command: Vec<u8>) -> Result<CardAnswer, CardLinkError>;
}

/// What a card says about itself before its PIN.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CardStatus {
    /// The protocol and the applet, as Satochip writes them: `0.12-0.5`.
    pub version: String,
    /// Wrong PINs left before the card locks for good. 0 is locked.
    pub tries_left: u8,
}

/// The public key a card gives for Savings.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CardKey {
    /// 8 lowercase hex digits.
    pub fingerprint: String,
    /// `[fingerprint/87'/1'/0']tpub…/<0;1>/*`, as `savings_addresses` takes
    /// it.
    pub savings_key: String,
}

/// Why a card call refused. A fixed name, never what was passed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum CardRefusal {
    /// Not 4 to 16 digits. Nothing was sent.
    #[error("PinShape")]
    PinShape,
    #[error("NotSatochip")]
    NotSatochip,
    #[error("TooOld")]
    TooOld,
    #[error("NotSetUp")]
    NotSetUp,
    #[error("NoSeed")]
    NoSeed,
    #[error("SecondFactor")]
    SecondFactor,
    #[error("Blocked")]
    Blocked,
    /// One wrong PIN would lock the card for good, so none was sent.
    #[error("OneTryLeft")]
    OneTryLeft,
    #[error("WrongPin")]
    WrongPin {
        /// `None` if the card didn't say.
        tries_left: Option<u8>,
    },
    #[error("Moved")]
    Moved,
    #[error("Ended")]
    Ended,
    #[error("BadAnswer")]
    BadAnswer,
    #[error("RandomFailed")]
    RandomFailed,
    #[error("Other")]
    Other,
}

impl From<Error> for CardRefusal {
    fn from(error: Error) -> Self {
        match error {
            Error::PinLength => Self::PinShape,
            Error::NotSatochip => Self::NotSatochip,
            Error::TooOld(..) => Self::TooOld,
            Error::NotSetUp => Self::NotSetUp,
            Error::NoSeed => Self::NoSeed,
            Error::SecondFactor => Self::SecondFactor,
            Error::Blocked | Error::WrongPin { tries_left: Some(0) } => Self::Blocked,
            Error::WrongPin { tries_left } => Self::WrongPin { tries_left },
            Error::BadAnswer(_) | Error::WrongSignature(_) => Self::BadAnswer,
            Error::Random => Self::RandomFailed,
            // With no detail: some errors carry text or numbers from the card.
            _ => Self::Other,
        }
    }
}

impl From<CardLinkError> for CardRefusal {
    fn from(error: CardLinkError) -> Self {
        match error {
            CardLinkError::Moved => Self::Moved,
            CardLinkError::Ended => Self::Ended,
        }
    }
}

/// Swift's link as `satkeep-satochip`'s transport, for one call. Once it
/// breaks it stays broken: nothing more is sent on it in that call.
struct Link<'a> {
    link: &'a dyn CardLink,
    broke: &'a Cell<Option<CardLinkError>>,
}

impl Transport for Link<'_> {
    fn transmit(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), Error> {
        // The caller reads why from `broke`, not from this.
        let over = || Error::Reader("the link broke".into());
        if self.broke.get().is_some() {
            return Err(over());
        }
        match self.link.send(apdu.to_vec()) {
            Ok(answer) => Ok((answer.data, answer.status)),
            Err(why) => {
                self.broke.set(Some(why));
                Err(over())
            }
        }
    }
}

/// Runs `call` on the card at the other end of `link`. A broken link is the
/// refusal, whatever `call` made of it.
fn with_card<R>(
    link: &dyn CardLink,
    call: impl FnOnce(&mut Card<Link>) -> Result<R, CardRefusal>,
) -> Result<R, CardRefusal> {
    let broke = Cell::new(None);
    let result = Card::open(Link { link, broke: &broke }).map_err(CardRefusal::from).and_then(|mut card| call(&mut card));
    match broke.get() {
        Some(why) => Err(why.into()),
        None => result,
    }
}

/// The PIN from two numbers: its digits as text, big-endian and in order
/// (`pin_0` is the first 8), with zeros after the last. Refuses anything but
/// 4 to 16 digits.
fn pin(pin_0: u64, pin_1: u64) -> Result<Pin, CardRefusal> {
    let mut bytes = Zeroizing::new([0u8; PIN_LEN]);
    bytes[..8].copy_from_slice(&pin_0.to_be_bytes());
    bytes[8..].copy_from_slice(&pin_1.to_be_bytes());
    let length = bytes.iter().position(|&byte| byte == 0).unwrap_or(PIN_LEN);
    let (digits, unused) = bytes.split_at(length);
    if length < MIN_PIN_LEN || !digits.iter().all(u8::is_ascii_digit) || unused.iter().any(|&byte| byte != 0) {
        return Err(CardRefusal::PinShape);
    }
    let digits = std::str::from_utf8(digits).map_err(|_| CardRefusal::PinShape)?;
    Ok(Pin::new(digits)?)
}

/// The card's version, and how many PIN tries it has left. Sends no PIN and
/// opens no secure channel.
#[uniffi::export]
pub fn card_status(link: Arc<dyn CardLink>) -> Result<CardStatus, CardRefusal> {
    with_card(&*link, |card| {
        let status = card.status();
        let ((protocol, minor), (applet, patch)) = (status.protocol, status.applet);
        Ok(CardStatus {
            version: format!("{protocol}.{minor}-{applet}.{patch}"),
            tries_left: status.pin_tries_left,
        })
    })
}

/// The card's Savings public key, at the test-only path `m/87'/1'/0'`. Sends
/// the PIN at most once, through the card's secure channel, and only to a card
/// that says it has at least 2 tries left. Signs nothing.
///
/// The PIN's digits come as two numbers, big-endian and in order, with zeros
/// after the last, because numbers cross from Swift without a buffer. As
/// text, UniFFI would leave copies of it in memory, unwiped.
#[uniffi::export]
pub fn card_key(link: Arc<dyn CardLink>, pin_0: u64, pin_1: u64) -> Result<CardKey, CardRefusal> {
    let pin = pin(pin_0, pin_1)?;
    with_card(&*link, |card| {
        match card.status().pin_tries_left {
            0 => return Err(CardRefusal::Blocked),
            1 => return Err(CardRefusal::OneTryLeft),
            _ => {}
        }
        card.unlock(&pin)?;
        let key = card.public_key()?;
        Ok(CardKey {
            fingerprint: key.master_fingerprint().to_string(),
            savings_key: key.to_string(),
        })
    })
}

#[cfg(test)]
mod tests;
