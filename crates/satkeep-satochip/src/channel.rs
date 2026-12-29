// Portions ported from pysatochip (https://github.com/Toporin/pysatochip), Copyright (c) Toporin / Satochip, used under the MIT licence with permission.

//! The Satochip secure channel, the host's side: ported from pysatochip
//! 0.18.10 (`SecureChannel.py`, and `card_encrypt_secure_channel` and
//! `card_decrypt_secure_channel` in `CardConnector.py`).
//!
//! Licence: MIT, with Satochip's permission, given by email on 24 December
//! 2026. pysatochip itself stays under LGPL-3.0. The line at the top of this
//! file is Satochip's one condition, so it stays, word for word (this
//! crate's README, "Where the code comes from").
//!
//! - The host sends a fresh session key; the card answers with its own,
//!   signed (see [`crate::response::channel_key`]).
//! - Both take the x-coordinate of the ECDH point on secp256k1 as the shared
//!   secret. HMAC-SHA1 of it with `"sc_key"` gives the AES-128 key (its first
//!   16 bytes), and with `"sc_mac"` the MAC key.
//! - Each command is AES-128-CBC with PKCS#7 padding, under an IV of 12
//!   random bytes and a 4-byte counter (odd from the host, starting at 1),
//!   and HMAC-SHA1 over the IV, the ciphertext's length and the ciphertext.
//! - The card's answers are encrypted the same way but carry no MAC: the
//!   applet doesn't send one. So nothing in an answer is trusted for what it
//!   says alone. Keys come back signed, and every signature is checked
//!   against DEVICE's own key before Satkeep keeps it.

use aes::Aes128;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use satkeep_savings::bitcoin::hashes::{Hash, HashEngine, hmac, sha1};
use satkeep_savings::bitcoin::secp256k1::{PublicKey, Secp256k1, SecretKey, ecdh};
use zeroize::Zeroizing;

use crate::Error;

/// The card's instruction class, and the two secure channel instructions.
pub(crate) const CLA: u8 = 0xB0;
pub(crate) const INS_INIT: u8 = 0x81;
pub(crate) const INS_PROCESS: u8 = 0x82;

const BLOCK: usize = 16;

/// The host's half of an open channel. Its keys are wiped when dropped.
pub(crate) struct Channel {
    enc_key: Zeroizing<[u8; 16]>,
    mac_key: Zeroizing<[u8; 20]>,
    counter: u32,
}

/// A fresh session key for opening a channel. The secret is wiped when the
/// channel is made from it.
pub(crate) struct Opening {
    secret: SecretKey,
}

impl Opening {
    pub(crate) fn new() -> Result<Self, Error> {
        loop {
            let bytes = Zeroizing::new(random::<32>()?);
            // Fails only for zero or a number at least the curve's order,
            // about one chance in 2^128.
            if let Ok(secret) = SecretKey::from_slice(&bytes[..]) {
                return Ok(Self { secret });
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn from_secret(secret: SecretKey) -> Self {
        Self { secret }
    }

    /// The command that opens the channel: the session key, uncompressed.
    pub(crate) fn command(&self) -> Vec<u8> {
        let public = PublicKey::from_secret_key(&Secp256k1::signing_only(), &self.secret).serialize_uncompressed();
        let mut apdu = vec![CLA, INS_INIT, 0x00, 0x00, public.len() as u8];
        apdu.extend_from_slice(&public);
        apdu
    }

    /// The channel, from the card's session key.
    pub(crate) fn finish(mut self, card: &PublicKey) -> Channel {
        let point = Zeroizing::new(ecdh::shared_secret_point(card, &self.secret));
        self.secret.non_secure_erase();
        let shared = &point[..32];
        let mut enc_key = Zeroizing::new([0u8; 16]);
        enc_key.copy_from_slice(&hmac_sha1(shared, b"sc_key")[..16]);
        Channel { enc_key, mac_key: Zeroizing::new(*hmac_sha1(shared, b"sc_mac")), counter: 1 }
    }
}

impl Channel {
    /// `apdu`, encrypted and MACed for the card, as the command that
    /// carries it.
    pub(crate) fn wrap(&mut self, apdu: &[u8]) -> Result<Vec<u8>, Error> {
        let random = random::<12>()?;
        self.wrap_with(apdu, random)
    }

    fn wrap_with(&mut self, apdu: &[u8], random: [u8; 12]) -> Result<Vec<u8>, Error> {
        let iv = iv(&random, self.counter);
        // The host's counters are odd and the card's even, so the two never
        // share an IV in one session.
        self.counter = self.counter.checked_add(2).ok_or(Error::BadAnswer("the secure channel ran out of IVs"))?;
        let enc_key: &[u8; 16] = &self.enc_key;
        let ciphertext = cbc::Encryptor::<Aes128>::new(enc_key.into(), (&iv).into()).encrypt_padded_vec::<Pkcs7>(apdu);
        let length = (ciphertext.len() as u16).to_be_bytes();
        let mut engine = hmac::HmacEngine::<sha1::Hash>::new(&self.mac_key[..]);
        engine.input(&iv);
        engine.input(&length);
        engine.input(&ciphertext);
        let mac = hmac::Hmac::<sha1::Hash>::from_engine(engine).to_byte_array();

        let mut data = Vec::with_capacity(BLOCK + 2 + ciphertext.len() + 2 + mac.len());
        data.extend_from_slice(&iv);
        data.extend_from_slice(&length);
        data.extend_from_slice(&ciphertext);
        data.extend_from_slice(&(mac.len() as u16).to_be_bytes());
        data.extend_from_slice(&mac);
        let lc = u8::try_from(data.len()).map_err(|_| Error::BadAnswer("a command too long for the card"))?;
        let mut wrapped = vec![CLA, INS_PROCESS, 0x00, 0x00, lc];
        wrapped.extend_from_slice(&data);
        Ok(wrapped)
    }

    /// The card's answer, decrypted: `[IV (16) | length (2) | ciphertext]`.
    /// An empty answer stays empty. The answer isn't authenticated (the
    /// card sends no MAC); see the module's notes.
    pub(crate) fn unwrap(&self, response: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
        if response.is_empty() {
            return Ok(Zeroizing::new(Vec::new()));
        }
        if response.len() < BLOCK + 2 {
            return Err(Error::BadAnswer("an encrypted answer too short"));
        }
        let iv: [u8; BLOCK] = response[..BLOCK].try_into().expect("16 bytes");
        let size = usize::from(u16::from_be_bytes([response[BLOCK], response[BLOCK + 1]]));
        let ciphertext = &response[BLOCK + 2..];
        if ciphertext.len() != size {
            return Err(Error::BadAnswer("an encrypted answer of the wrong length"));
        }
        let enc_key: &[u8; 16] = &self.enc_key;
        cbc::Decryptor::<Aes128>::new(enc_key.into(), (&iv).into())
            .decrypt_padded_vec::<Pkcs7>(ciphertext)
            .map(Zeroizing::new)
            .map_err(|_| Error::BadAnswer("an encrypted answer that doesn't decrypt"))
    }
}

fn hmac_sha1(key: &[u8], message: &[u8]) -> Zeroizing<[u8; 20]> {
    let mut engine = hmac::HmacEngine::<sha1::Hash>::new(key);
    engine.input(message);
    Zeroizing::new(hmac::Hmac::<sha1::Hash>::from_engine(engine).to_byte_array())
}

/// A message's IV: 12 random bytes, then the 4-byte counter, big-endian.
/// Built straight from those, with no array filled in first, so no constant
/// ever reaches the cipher as an IV (and code scanners can see that).
fn iv(random: &[u8; 12], counter: u32) -> [u8; BLOCK] {
    let counter = counter.to_be_bytes();
    std::array::from_fn(|i| if i < 12 { random[i] } else { counter[i - 12] })
}

/// `N` bytes from the operating system's random number generator.
pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0u8; N];
    getrandom::getrandom(&mut bytes).map_err(|_| Error::Random)?;
    Ok(bytes)
}

/// The card's half, for the simulated card: the same keys from the other
/// side, checking the host's MAC and counter, and encrypting answers.
#[cfg(feature = "simulated-card")]
pub(crate) mod card_side {
    use super::*;

    pub(crate) struct CardChannel {
        enc_key: Zeroizing<[u8; 16]>,
        mac_key: Zeroizing<[u8; 20]>,
        expected: u32,
        counter: u32,
    }

    /// Why the card refused a wrapped command, as the applet's status words.
    pub(crate) enum Refusal {
        WrongIv,
        WrongMac,
        Malformed,
    }

    impl CardChannel {
        pub(crate) fn new(card_secret: &SecretKey, host: &PublicKey) -> Self {
            let point = Zeroizing::new(ecdh::shared_secret_point(host, card_secret));
            let shared = &point[..32];
            let mut enc_key = Zeroizing::new([0u8; 16]);
            enc_key.copy_from_slice(&hmac_sha1(shared, b"sc_key")[..16]);
            Self { enc_key, mac_key: Zeroizing::new(*hmac_sha1(shared, b"sc_mac")), expected: 1, counter: 2 }
        }

        /// The command inside `data` (an 0x82 command's body).
        pub(crate) fn open(&mut self, data: &[u8]) -> Result<Zeroizing<Vec<u8>>, Refusal> {
            if data.len() < BLOCK + 2 {
                return Err(Refusal::Malformed);
            }
            let iv: [u8; BLOCK] = data[..BLOCK].try_into().expect("16 bytes");
            let size = usize::from(u16::from_be_bytes([data[BLOCK], data[BLOCK + 1]]));
            let rest = &data[BLOCK + 2..];
            if rest.len() < size + 2 {
                return Err(Refusal::Malformed);
            }
            let (ciphertext, rest) = rest.split_at(size);
            let mac_size = usize::from(u16::from_be_bytes([rest[0], rest[1]]));
            let mac = &rest[2..];
            if mac.len() != mac_size {
                return Err(Refusal::Malformed);
            }
            let mut engine = hmac::HmacEngine::<sha1::Hash>::new(&self.mac_key[..]);
            engine.input(&data[..BLOCK + 2 + size]);
            let expected_mac = hmac::Hmac::<sha1::Hash>::from_engine(engine).to_byte_array();
            if mac != expected_mac {
                return Err(Refusal::WrongMac);
            }
            if u32::from_be_bytes(iv[12..].try_into().expect("4 bytes")) != self.expected {
                return Err(Refusal::WrongIv);
            }
            self.expected += 2;
            let enc_key: &[u8; 16] = &self.enc_key;
            cbc::Decryptor::<Aes128>::new(enc_key.into(), (&iv).into())
                .decrypt_padded_vec::<Pkcs7>(ciphertext)
                .map(Zeroizing::new)
                .map_err(|_| Refusal::Malformed)
        }

        /// An answer, encrypted for the host.
        pub(crate) fn seal(&mut self, answer: &[u8]) -> Vec<u8> {
            let iv = iv(&random::<12>().expect("random bytes"), self.counter);
            self.counter += 2;
            let enc_key: &[u8; 16] = &self.enc_key;
            let ciphertext =
                cbc::Encryptor::<Aes128>::new(enc_key.into(), (&iv).into()).encrypt_padded_vec::<Pkcs7>(answer);
            let mut out = iv.to_vec();
            out.extend_from_slice(&(ciphertext.len() as u16).to_be_bytes());
            out.extend_from_slice(&ciphertext);
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors::*;
    use satkeep_savings::bitcoin::hex::FromHex;

    fn bytes(hex: &str) -> Vec<u8> {
        Vec::from_hex(hex).unwrap()
    }

    fn channel() -> Channel {
        let opening = Opening::from_secret(SecretKey::from_slice(&bytes(HOST_SECRET)).unwrap());
        opening.finish(&PublicKey::from_slice(&bytes(CARD_PUBLIC)).unwrap())
    }

    #[test]
    fn the_session_keys_match_satochips_client() {
        let channel = channel();
        assert_eq!(&channel.enc_key[..], &bytes(ENC_KEY)[..]);
        assert_eq!(&channel.mac_key[..], &bytes(MAC_KEY)[..]);
    }

    #[test]
    fn commands_match_satochips_client_and_the_counter_steps_by_two() {
        let mut channel = channel();
        let random: [u8; 12] = bytes(IV_RANDOM).try_into().unwrap();
        for expected in [WRAPPED_1, WRAPPED_2] {
            let wrapped = channel.wrap_with(&bytes(PLAIN_APDU), random).unwrap();
            assert_eq!(&wrapped[..5], &[CLA, INS_PROCESS, 0, 0, (wrapped.len() - 5) as u8]);
            assert_eq!(&wrapped[5..], &bytes(expected)[..]);
        }
    }

    #[test]
    fn the_same_command_twice_gets_two_different_ivs() {
        let mut channel = channel();
        let first = channel.wrap(&bytes(PLAIN_APDU)).unwrap();
        let second = channel.wrap(&bytes(PLAIN_APDU)).unwrap();
        // After the 5-byte header: 12 random bytes, then the counter.
        let (random_1, counter_1) = (&first[5..17], u32::from_be_bytes(first[17..21].try_into().unwrap()));
        let (random_2, counter_2) = (&second[5..17], u32::from_be_bytes(second[17..21].try_into().unwrap()));
        assert_ne!(random_1, random_2, "the random part of the IV repeated");
        assert_eq!(counter_2, counter_1 + 2, "the counter steps by two");
        assert_eq!(counter_1 % 2, 1, "the host's counters are odd");
        assert_ne!(first, second, "the same command encrypted the same way twice");
    }

    #[test]
    fn the_iv_is_the_random_bytes_then_the_counter() {
        let random: [u8; 12] = std::array::from_fn(|i| i as u8 + 1);
        let iv = iv(&random, 0x0102_0304);
        assert_eq!(&iv[..12], &random);
        assert_eq!(&iv[12..], &[1, 2, 3, 4]);
    }

    #[test]
    fn answers_decrypt_as_satochips_client_does() {
        let channel = channel();
        assert_eq!(&channel.unwrap(&bytes(RESPONSE)).unwrap()[..], &bytes(ANSWER)[..]);
        assert!(channel.unwrap(&[]).unwrap().is_empty());
    }

    #[test]
    fn a_mangled_answer_is_refused_not_passed_on() {
        let channel = channel();
        let good = bytes(RESPONSE);
        // Too short, a length that doesn't match, the last block changed (bad
        // padding), and a ciphertext that isn't whole blocks.
        let mut wrong_length = good.clone();
        wrong_length[17] ^= 1;
        let mut bad_padding = good.clone();
        let last = bad_padding.len() - 1;
        bad_padding[last] ^= 0xFF;
        let mut not_blocks = good[..good.len() - 1].to_vec();
        not_blocks[17] -= 1;
        for bad in [&good[..10], &wrong_length[..], &bad_padding[..], &not_blocks[..]] {
            assert!(matches!(channel.unwrap(bad), Err(Error::BadAnswer(_))));
        }
    }

    #[test]
    fn a_fresh_opening_sends_an_uncompressed_key() {
        let opening = Opening::new().unwrap();
        let command = opening.command();
        assert_eq!(&command[..5], &[CLA, INS_INIT, 0, 0, 65]);
        assert!(PublicKey::from_slice(&command[5..]).is_ok());
    }
}
