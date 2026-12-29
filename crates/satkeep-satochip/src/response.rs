// Portions ported from pysatochip (https://github.com/Toporin/pysatochip), Copyright (c) Toporin / Satochip, used under the MIT licence with permission.

//! Reading the card's signed answers: ported from pysatochip 0.18.10's
//! `CardDataParser.py` (`parse_initiate_secure_channel`,
//! `parse_bip32_get_authentikey`, `parse_bip32_get_extendedkey` and
//! `get_pubkey_from_signature`).
//!
//! Licence: MIT, with Satochip's permission, given by email on 24 December
//! 2026. pysatochip itself stays under LGPL-3.0. The line at the top of this
//! file is Satochip's one condition, so it stays, word for word (this
//! crate's README, "Where the code comes from").
//!
//! The card sends a public key as its x-coordinate only, signed by the key
//! itself: the y-coordinate is whichever of the two that makes the signature
//! valid. Keys from the BIP32 tree are signed a second time by the card's
//! authentikey, its fixed identity key.
//!
//! pysatochip recovers the key from the signature with each of the four
//! recovery ids and keeps the one with the right x-coordinate. Here the two
//! keys with that x-coordinate are tried directly: the same answer, with
//! only signature checking (no key recovery) from libsecp256k1.

use satkeep_savings::bitcoin::bip32::ChainCode;
use satkeep_savings::bitcoin::hashes::{Hash, sha256};
use satkeep_savings::bitcoin::secp256k1::{Message, PublicKey, Secp256k1, ecdsa};

use crate::Error;

/// A signed answer's parts, read in order.
struct Reader<'a> {
    answer: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(answer: &'a [u8]) -> Self {
        Self { answer, at: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self.at.checked_add(n).filter(|&end| end <= self.answer.len());
        let end = end.ok_or(Error::BadAnswer("an answer shorter than it says"))?;
        let part = &self.answer[self.at..end];
        self.at = end;
        Ok(part)
    }

    fn length(&mut self, mask: u16) -> Result<usize, Error> {
        let b = self.take(2)?;
        Ok(usize::from(u16::from_be_bytes([b[0], b[1]]) & mask))
    }

    /// A length-prefixed part.
    fn chunk(&mut self) -> Result<&'a [u8], Error> {
        let n = self.length(0xFFFF)?;
        self.take(n)
    }

    /// Everything read so far: what the next signature signs.
    fn so_far(&self) -> &'a [u8] {
        &self.answer[..self.at]
    }
}

/// The ECDSA signature in `der` (as the card sends it, perhaps high-S), in
/// low-S form. libsecp256k1 accepts only low-S signatures.
pub(crate) fn low_s(der: &[u8]) -> Result<ecdsa::Signature, Error> {
    let mut signature = ecdsa::Signature::from_der_lax(der).map_err(|_| Error::BadAnswer("a signature that isn't DER"))?;
    signature.normalize_s();
    Ok(signature)
}

fn digest(message: &[u8]) -> Message {
    Message::from_digest(sha256::Hash::hash(message).to_byte_array())
}

/// Whether `der` is `key`'s signature of `message`'s SHA-256.
fn signed_by(key: &PublicKey, message: &[u8], der: &[u8]) -> Result<bool, Error> {
    let signature = low_s(der)?;
    Ok(Secp256k1::verification_only().verify_ecdsa(&digest(message), &signature, key).is_ok())
}

/// The key with x-coordinate `x` that signed `message` with `der`.
fn self_signed(x: &[u8], message: &[u8], der: &[u8]) -> Result<PublicKey, Error> {
    if x.len() != 32 {
        return Err(Error::BadAnswer("a key that isn't 32 bytes"));
    }
    for parity in [0x02, 0x03] {
        let mut compressed = [parity; 33];
        compressed[1..].copy_from_slice(x);
        // Not a key if x isn't on the curve.
        let Ok(key) = PublicKey::from_slice(&compressed) else { continue };
        if signed_by(&key, message, der)? {
            return Ok(key);
        }
    }
    Err(Error::BadAnswer("a key whose signature doesn't check"))
}

/// The card's session key from its answer to opening the secure channel:
/// `[x | self-signature]`, then `[authentikey's signature]` of all that.
/// Returns the key, and the authentikey's signature to check once the
/// authentikey is known (it can be read only once the channel is open).
///
/// pysatochip treats the second signature as optional. Every applet Satkeep
/// takes (0.12 and later) sends it, so a missing one is refused: it would let
/// whoever carries the messages open a channel of their own.
pub(crate) fn channel_key(answer: &[u8]) -> Result<(PublicKey, Endorsement), Error> {
    let mut reader = Reader::new(answer);
    let x = reader.chunk()?;
    let message = reader.so_far();
    let key = self_signed(x, message, reader.chunk()?)?;
    let signed = reader.so_far().to_vec();
    let signature = reader.chunk()?;
    if signature.is_empty() {
        return Err(Error::BadAnswer("a secure channel the card's own key didn't sign"));
    }
    Ok((key, Endorsement { signed, signature: signature.to_vec() }))
}

/// A signature by the authentikey, kept until the authentikey is known.
pub(crate) struct Endorsement {
    signed: Vec<u8>,
    signature: Vec<u8>,
}

impl Endorsement {
    pub(crate) fn check(&self, authentikey: &PublicKey) -> Result<(), Error> {
        if signed_by(authentikey, &self.signed, &self.signature)? {
            Ok(())
        } else {
            Err(Error::BadAnswer("a secure channel the card's own key didn't sign"))
        }
    }
}

/// The authentikey from its answer: `[x | self-signature]`.
pub(crate) fn authentikey(answer: &[u8]) -> Result<PublicKey, Error> {
    let mut reader = Reader::new(answer);
    let x = reader.chunk()?;
    let message = reader.so_far();
    self_signed(x, message, reader.chunk()?)
}

/// A BIP32 key and its chain code from their answer:
/// `[chain code (32) | x | self-signature | authentikey's signature]`, the
/// last signing everything before it. The top bit of x's length is a flag
/// for an old applet's optimisation, ignored here as in pysatochip.
pub(crate) fn extended_key(answer: &[u8], authentikey: &PublicKey) -> Result<(PublicKey, ChainCode), Error> {
    let mut reader = Reader::new(answer);
    let chain_code: [u8; 32] = reader.take(32)?.try_into().expect("32 bytes");
    let n = reader.length(0x7FFF)?;
    let x = reader.take(n)?;
    let message = reader.so_far();
    let key = self_signed(x, message, reader.chunk()?)?;
    let signed = reader.so_far();
    let signature = reader.chunk()?;
    if signature.is_empty() || !signed_by(authentikey, signed, signature)? {
        return Err(Error::BadAnswer("a key the card's own key didn't sign"));
    }
    Ok((key, ChainCode::from(chain_code)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors::*;
    use satkeep_savings::bitcoin::hex::FromHex;

    fn bytes(hex: &str) -> Vec<u8> {
        Vec::from_hex(hex).unwrap()
    }

    fn key(hex: &str) -> PublicKey {
        PublicKey::from_slice(&bytes(hex)).unwrap()
    }

    #[test]
    fn keys_read_as_satochips_client_reads_them() {
        let authentikey = authentikey(&bytes(AUTHENTIKEY_RESPONSE)).unwrap();
        assert_eq!(authentikey, key(AUTHENTIKEY));

        // Its self-signature is high-S: read all the same.
        let (session, endorsement) = channel_key(&bytes(CHANNEL_RESPONSE)).unwrap();
        assert_eq!(session, key(CHANNEL_CARD_KEY));
        endorsement.check(&authentikey).unwrap();

        // One key with an odd y, one with an even y (and high-S signatures).
        for (answer, expected, code) in [
            (EXTENDED_RESPONSE_0, EXTENDED_KEY_0, EXTENDED_CHAIN_CODE_0),
            (EXTENDED_RESPONSE_1, EXTENDED_KEY_1, EXTENDED_CHAIN_CODE_1),
        ] {
            let (derived, chain_code) = extended_key(&bytes(answer), &authentikey).unwrap();
            assert_eq!(derived, key(expected));
            assert_eq!(chain_code.to_bytes()[..], bytes(code)[..]);
        }
    }

    #[test]
    fn a_key_signed_by_another_authentikey_is_refused() {
        let other = key(EXTENDED_KEY_0);
        assert!(matches!(extended_key(&bytes(EXTENDED_RESPONSE_1), &other), Err(Error::BadAnswer(_))));
        let (_, endorsement) = channel_key(&bytes(CHANNEL_RESPONSE)).unwrap();
        assert!(matches!(endorsement.check(&other), Err(Error::BadAnswer(_))));
    }

    #[test]
    fn a_channel_without_the_authentikeys_signature_is_refused() {
        let good = bytes(CHANNEL_RESPONSE);
        let first = 36 + usize::from(u16::from_be_bytes([good[34], good[35]]));
        for answer in [good[..first].to_vec(), [&good[..first], &[0, 0]].concat()] {
            assert!(matches!(channel_key(&answer), Err(Error::BadAnswer(_))));
        }
    }

    #[test]
    fn a_changed_or_cut_answer_is_refused() {
        let authentikey = key(AUTHENTIKEY);
        let good = bytes(EXTENDED_RESPONSE_0);
        for at in [0, 33, 40, good.len() - 1] {
            let mut changed = good.clone();
            changed[at] ^= 1;
            assert!(extended_key(&changed, &authentikey).is_err(), "byte {at} changed");
        }
        for len in [0, 31, 34, 66, good.len() - 1] {
            assert!(extended_key(&good[..len], &authentikey).is_err(), "cut to {len}");
        }
        // No authentikey signature at all.
        let unsigned_length = 32 + 2 + 32 + 2 + usize::from(good[67]);
        let mut unsigned = good[..unsigned_length].to_vec();
        unsigned.extend_from_slice(&[0, 0]);
        assert!(extended_key(&unsigned, &authentikey).is_err());
    }
}
