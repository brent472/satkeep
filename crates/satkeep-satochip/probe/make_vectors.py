"""Test vectors for satkeep-satochip, made with Satochip's own client.

Runs pysatochip's secure channel and its response parsers on fixed inputs
and prints what they produce, as Rust constants, for
`crates/satkeep-satochip/src/vectors.rs`. The Rust port must give the same
bytes.

The keys here are made-up scalars (0x11 repeated and so on), never used for
bitcoin: they are session and signing keys for the vectors only. No card is
involved.

    .venv/Scripts/python make_vectors.py      (Windows)
    .venv/bin/python make_vectors.py          (macOS, Linux)
"""

from hashlib import sha256

from pysatochip import SecureChannel as sc_module
from pysatochip import aes_backend, ec_backend
from pysatochip.CardDataParser import CardDataParser

N = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141


def der(r: int, s: int) -> bytes:
    def integer(v: int) -> bytes:
        b = v.to_bytes(32, "big").lstrip(b"\x00")
        if b[0] & 0x80:
            b = b"\x00" + b
        return b"\x02" + bytes([len(b)]) + b
    body = integer(r) + integer(s)
    return b"\x30" + bytes([len(body)]) + body


def sign(priv: bytes, msg: bytes, high_s: bool = False) -> bytes:
    r, s = ec_backend.sign_digest(priv, sha256(msg).digest())
    return der(r, N - s if high_s else s)


def pub(priv: bytes, compressed: bool) -> bytes:
    return ec_backend.privkey_to_pubkey(priv, compressed=compressed)


def chunk(data: bytes) -> bytes:
    return len(data).to_bytes(2, "big") + data


def rust(name: str, value: bytes) -> None:
    print(f'pub const {name}: &str = "{value.hex()}";')


# --- Secure channel: the host's side ---------------------------------------
host_priv = bytes([0x11] * 32)
card_priv = bytes([0x22] * 32)
channel = sc_module.SecureChannel()
channel.sc_privkey = host_priv
channel.initiate_secure_channel(pub(card_priv, compressed=False))
# The IV's 12 random bytes, fixed for the vector.
sc_module.urandom = lambda n: bytes([0x33] * n)
apdu = bytes([0xB0, 0x7A, 0xFF, 0x00, 0x20]) + bytes(range(32))
iv, ciphertext, mac = channel.encrypt_secure_channel(apdu)
wrapped = iv + chunk(ciphertext) + chunk(mac)
iv2, ciphertext2, mac2 = channel.encrypt_secure_channel(apdu)
wrapped2 = iv2 + chunk(ciphertext2) + chunk(mac2)

# The card's answer, encrypted under the same session key.
answer = bytes(range(40))
card_iv = bytes([0x44] * 12) + (2).to_bytes(4, "big")
response = card_iv + chunk(aes_backend.cbc_encrypt(channel.derived_key, card_iv, answer))
assert bytes(channel.decrypt_secure_channel(response[:16], response[18:])) == answer

print("// Made by probe/make_vectors.py with pysatochip 0.18.10. Test-only scalars.")
rust("HOST_SECRET", host_priv)
rust("CARD_PUBLIC", pub(card_priv, compressed=False))
rust("ENC_KEY", channel.derived_key)
rust("MAC_KEY", channel.mac_key)
rust("IV_RANDOM", bytes([0x33] * 12))
rust("PLAIN_APDU", apdu)
rust("WRAPPED_1", wrapped)
rust("WRAPPED_2", wrapped2)
rust("RESPONSE", response)
rust("ANSWER", answer)

# --- Responses: the card's signed keys --------------------------------------
parser = CardDataParser()
auth_priv = bytes([0x55] * 32)
msg = chunk(pub(auth_priv, True)[1:])
authentikey_response = msg + chunk(sign(auth_priv, msg))
authentikey = parser.parse_bip32_get_authentikey(list(authentikey_response))

# The secure channel's opening answer: the card's session key, signed by
# itself and then by the authentikey.
session_priv = bytes([0x66] * 32)
msg = chunk(pub(session_priv, True)[1:])
part = msg + chunk(sign(session_priv, msg, high_s=True))
channel_response = part + chunk(sign(auth_priv, part))
session = parser.parse_initiate_secure_channel(list(channel_response))

rust("AUTHENTIKEY_RESPONSE", authentikey_response)
rust("AUTHENTIKEY", authentikey.get_public_key_bytes(compressed=True))
rust("CHANNEL_RESPONSE", channel_response)
rust("CHANNEL_CARD_KEY", session.get_public_key_bytes(compressed=True))

# Two derived keys, one with an even y and one odd, one signature high-S.
for i, (child, high_s) in enumerate([(bytes([0x77] * 32), False), (bytes([0x78] * 32), True)]):
    chaincode = bytes([0x88 + i] * 32)
    msg = chaincode + chunk(pub(child, True)[1:])
    part = msg + chunk(sign(child, msg, high_s))
    extended_response = part + chunk(sign(auth_priv, part, high_s))
    key, code = parser.parse_bip32_get_extendedkey(list(extended_response))
    assert bytes(code) == chaincode
    rust(f"EXTENDED_RESPONSE_{i}", extended_response)
    rust(f"EXTENDED_KEY_{i}", key.get_public_key_bytes(compressed=True))
    rust(f"EXTENDED_CHAIN_CODE_{i}", chaincode)
