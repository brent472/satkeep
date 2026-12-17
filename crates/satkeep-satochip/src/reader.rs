//! A card on a PC/SC reader (a USB smart card reader): the operating
//! system's smart card service, through the `pcsc` crate.

use pcsc::{Context, Protocols, Scope, ShareMode};

use crate::{Card, Error, Transport};

/// A card on a reader, held for this program alone (exclusive access, so
/// no other program can send it commands mid-payment). Released when
/// dropped.
pub struct PcscReader {
    card: pcsc::Card,
}

impl Transport for PcscReader {
    fn transmit(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), Error> {
        let mut buffer = vec![0u8; pcsc::MAX_BUFFER_SIZE_EXTENDED];
        let mut answer = self.card.transmit(apdu, &mut buffer).map_err(reader_error)?.to_vec();
        loop {
            let sw = status_word(&answer)?;
            answer.truncate(answer.len() - 2);
            // 61xx: more answer waiting (T=0 cards); fetch it with GET RESPONSE.
            if sw >> 8 != 0x61 {
                return Ok((answer, sw));
            }
            let more = [0x00, 0xC0, 0x00, 0x00, (sw & 0xFF) as u8];
            let next = self.card.transmit(&more, &mut buffer).map_err(reader_error)?;
            answer.extend_from_slice(next);
        }
    }
}

fn status_word(answer: &[u8]) -> Result<u16, Error> {
    match answer {
        [.., sw1, sw2] => Ok(u16::from_be_bytes([*sw1, *sw2])),
        _ => Err(Error::BadAnswer("an answer with no status")),
    }
}

fn reader_error(error: pcsc::Error) -> Error {
    match error {
        pcsc::Error::NoSmartcard | pcsc::Error::RemovedCard | pcsc::Error::ResetCard => Error::NotFound,
        pcsc::Error::SharingViolation => Error::InUse,
        pcsc::Error::NoService | pcsc::Error::ServiceStopped | pcsc::Error::NoReadersAvailable => Error::NoReader,
        other => Error::Reader(other.to_string()),
    }
}

/// The first Satochip on any reader. Cards that aren't Satochips are
/// skipped; any other problem with a Satochip stops the search.
pub(crate) fn connect() -> Result<Card<PcscReader>, Error> {
    let context = Context::establish(Scope::User).map_err(|_| Error::NoReader)?;
    let readers = context.list_readers_owned().map_err(reader_error)?;
    if readers.is_empty() {
        return Err(Error::NoReader);
    }
    for name in readers {
        let card = match context.connect(&name, ShareMode::Exclusive, Protocols::ANY) {
            Ok(card) => card,
            Err(pcsc::Error::SharingViolation) => return Err(Error::InUse),
            // An empty reader, or one whose card doesn't answer.
            Err(_) => continue,
        };
        match Card::open(PcscReader { card }) {
            Err(Error::NotSatochip) => continue,
            result => return result,
        }
    }
    Err(Error::NotFound)
}
