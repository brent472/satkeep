"""Satkeep's Satochip probe: Milestone 3, Part A, step 1 (findings only).

Reads what a Satochip card is and what it can sign, through a PC/SC (USB)
reader, using Satochip's own client library, pysatochip. Test cards and test
networks only. See ../README.md for the steps and what each result means.

    python satochip_probe.py selftest   # no card: checks this script's verifiers
    python satochip_probe.py status     # any card, no PIN: version, flags, authenticity
    python satochip_probe.py test       # ONE fresh card: setup with a test PIN, then signing

Rules this script keeps (CLAUDE.md, docs/milestone-3.md):
- The PIN is typed by the owner (getpass: not shown), passed to the card, and
  never printed, logged or written anywhere. The PUK and the second PIN are
  random and thrown away, as Satochip's own `satochip-cli common-initial-setup`
  does.
- The card's seed is 32 random bytes made here and handed to the card once.
  It's never printed or kept: nobody can ever see it (Satochip can't make a
  seed on the card; see the README).
- Only public data is printed: versions, flags, public keys, test messages
  and signatures. The messages are fixed test strings, never a transaction.
- The signature checks here only *verify* what the card made: this script
  never signs anything itself.
"""

import getpass
import hashlib
import logging
import secrets
import sys

# Keep pysatochip quiet: at DEBUG it logs the card's certificate and serial.
logging.basicConfig(level=logging.WARNING)

DEVICE_PATH = "87'/1'/0'"  # m/87'/1'/0', the test-only path of every Satkeep key
MAINNET_PATH = "87'/0'/0'"  # the same on mainnet, to see whether the card refuses it
ECDSA_MESSAGE = hashlib.sha256(b"satkeep-satochip probe: ECDSA test, not a transaction").digest()
SCHNORR_MESSAGE = hashlib.sha256(b"satkeep-satochip probe: Schnorr test, not a transaction").digest()

# The values Satochip's own CLI uses for a new card (satochip_cli.py, initial_setup).
PIN_TRIES = 5
PUK_TRIES = 1


# ---------------------------------------------------------------------------
# Verifying, only: secp256k1 and BIP340, following BIP340's reference code
# (bitcoin/bips, bip-0340/reference.py). Used to check the card's signatures,
# never to make one. `selftest` runs BIP340's official test vectors on it.
# ---------------------------------------------------------------------------

P = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEFFFFFC2F
N = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
G = (
    0x79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798,
    0x483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8,
)


def point_add(p1, p2):
    if p1 is None:
        return p2
    if p2 is None:
        return p1
    if p1[0] == p2[0] and p1[1] != p2[1]:
        return None
    if p1 == p2:
        lam = (3 * p1[0] * p1[0] * pow(2 * p1[1], P - 2, P)) % P
    else:
        lam = ((p2[1] - p1[1]) * pow(p2[0] - p1[0], P - 2, P)) % P
    x3 = (lam * lam - p1[0] - p2[0]) % P
    return (x3, (lam * (p1[0] - x3) - p1[1]) % P)


def point_mul(point, n):
    result = None
    for i in range(256):
        if (n >> i) & 1:
            result = point_add(result, point)
        point = point_add(point, point)
    return result


def tagged_hash(tag, msg):
    tag_hash = hashlib.sha256(tag.encode()).digest()
    return hashlib.sha256(tag_hash + tag_hash + msg).digest()


def lift_x(x):
    if x >= P:
        return None
    y_sq = (pow(x, 3, P) + 7) % P
    y = pow(y_sq, (P + 1) // 4, P)
    if pow(y, 2, P) != y_sq:
        return None
    return (x, y if y & 1 == 0 else P - y)


def schnorr_verify(msg, pubkey, sig):
    """BIP340 verification: msg 32 bytes, pubkey 32 bytes (x-only), sig 64 bytes."""
    if len(msg) != 32 or len(pubkey) != 32 or len(sig) != 64:
        return False
    point = lift_x(int.from_bytes(pubkey, "big"))
    r = int.from_bytes(sig[:32], "big")
    s = int.from_bytes(sig[32:], "big")
    if point is None or r >= P or s >= N:
        return False
    e = int.from_bytes(tagged_hash("BIP0340/challenge", sig[:32] + pubkey + msg), "big") % N
    big_r = point_add(point_mul(G, s), point_mul(point, N - e))
    return big_r is not None and big_r[1] % 2 == 0 and big_r[0] == r


def bip341_output_key(internal_xonly, merkle_root=b""):
    """The Taproot output key for an internal key (BIP341 taproot_tweak_pubkey)."""
    point = lift_x(int.from_bytes(internal_xonly, "big"))
    t = int.from_bytes(tagged_hash("TapTweak", internal_xonly + merkle_root), "big")
    if point is None or t >= N:
        return None
    q = point_add(point, point_mul(G, t))
    return q[0].to_bytes(32, "big")


def selftest():
    """BIP340's official test vectors (bip-0340/test-vectors.csv, rows 0, 1, 4, 5, 6)."""
    vectors = [
        ("F9308A019258C31049344F85F89D5229B531C845836F99B08601F113BCE036F9",
         "0000000000000000000000000000000000000000000000000000000000000000",
         "E907831F80848D1069A5371B402410364BDF1C5F8307B0084C55F1CE2DCA821525F66A4A85EA8B71E482A74F382D2CE5EBEEE8FDB2172F477DF4900D310536C0",
         True),
        ("DFF1D77F2A671C5F36183726DB2341BE58FEAE1DA2DECED843240F7B502BA659",
         "243F6A8885A308D313198A2E03707344A4093822299F31D0082EFA98EC4E6C89",
         "6896BD60EEAE296DB48A229FF71DFE071BDE413E6D43F917DC8DCF8C78DE33418906D11AC976ABCCB20B091292BFF4EA897EFCB639EA871CFA95F6DE339E4B0A",
         True),
        ("D69C3509BB99E412E68B0FE8544E72837DFA30746D8BE2AA65975F29D22DC7B9",
         "4DF3C3F68FCC83B27E9D42C90431A72499F17875C81A599B566C9889B9696703",
         "00000000000000000000003B78CE563F89A0ED9414F5AA28AD0D96D6795F9C6376AFB1548AF603B3EB45C9F8207DEE1060CB71C04E80F593060B07D28308D7F4",
         True),
        ("EEFDEA4CDB677750A420FEE807EACF21EB9898AE79B9768766E4FAA04A2D4A34",
         "243F6A8885A308D313198A2E03707344A4093822299F31D0082EFA98EC4E6C89",
         "6CFF5C3BA86C69EA4B7376F31A9BCB4F74C1976089B2D9963DA2E5543E17776969E89B4C5564D00349106B8497785DD7D1D713A8AE82B32FA79D5F7FC407D39B",
         False),
        ("DFF1D77F2A671C5F36183726DB2341BE58FEAE1DA2DECED843240F7B502BA659",
         "243F6A8885A308D313198A2E03707344A4093822299F31D0082EFA98EC4E6C89",
         "FFF97BD5755EEEA420453A14355235D382F6472F8568A18B2F057A14602975563CC27944640AC607CD107AE10923D9EF7A73C643E166BE5EBEAFA34B1AC553E2",
         False),
    ]
    ok = True
    for pubkey, msg, sig, expected in vectors:
        got = schnorr_verify(bytes.fromhex(msg), bytes.fromhex(pubkey), bytes.fromhex(sig))
        ok &= got == expected
    # A signature must not verify for another message.
    pubkey, msg, sig, _ = vectors[1]
    ok &= not schnorr_verify(bytes(32), bytes.fromhex(pubkey), bytes.fromhex(sig))
    # BIP86's first receiving address: internal key -> output key (bip-0086 test vectors).
    internal = bytes.fromhex("cc8a4bc64d897bddc5fbc2f670f7a8ba0b386779106cf1223c6fc5d7cd6fc115")
    ok &= bip341_output_key(internal) == bytes.fromhex("a60869f0dbcf1dc659c9cecbaf8050135ea9e8cdc487053f1dc6880949dc684c")
    print("selftest: the BIP340 verifier and the BIP341 tweak", "PASS" if ok else "FAIL", "the official vectors")
    return ok


def ecdsa_check(pubkey33, digest, der):
    """Verify the card's ECDSA signature with `cryptography`; report whether s is low."""
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.asymmetric.utils import Prehashed, decode_dss_signature

    key = ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256K1(), pubkey33)
    try:
        key.verify(der, digest, ec.ECDSA(Prehashed(hashes.SHA256())))
        valid = True
    except InvalidSignature:
        valid = False
    _, s = decode_dss_signature(der)
    return valid, s <= N // 2


# ---------------------------------------------------------------------------
# The card, through pysatochip.
# ---------------------------------------------------------------------------

CONNECT_TIMEOUT_S = 10


def connect():
    # pysatochip connects to the card, selects the applet and reads its status
    # in its card-monitor observer (RemovalObserver.update), which can run in
    # pyscard's monitor thread after CardConnector() has returned. Sending a
    # command before then reaches an unconnected connection. So wait until the
    # observer has selected the Satochip applet and read its status (it sets
    # card_type, then setup_done), as Satochip's own CLI waits (it sleeps 1 s).
    import time

    from pysatochip.CardConnector import CardConnector

    cc = CardConnector(loglevel=logging.WARNING)
    deadline = time.monotonic() + CONNECT_TIMEOUT_S
    while not (cc.card_type == "Satochip" and cc.setup_done is not None):
        if time.monotonic() > deadline:
            if cc.card_type not in ("card", "Satochip"):
                print(f"The card on the reader is a {cc.card_type}, not a Satochip.")
            else:
                print("No card found. Put one card on the reader and run this again.")
            close(cc)
            sys.exit(1)
        time.sleep(0.1)
    return cc


def close(cc):
    try:
        cc.card_disconnect()
    except Exception:
        pass
    try:
        cc.cardmonitor.deleteObserver(cc.cardobserver)
    except Exception:
        pass


def status_dict(cc):
    _, sw1, sw2, d = cc.card_get_status()
    return d, (sw1 << 8) | sw2


def version_of(d):
    return (d.get("protocol_major_version"), d.get("protocol_minor_version"), d.get("applet_major_version"), d.get("applet_minor_version"))


def version_text(v):
    return "unknown" if None in v else f"v{v[0]}.{v[1]}-{v[2]}.{v[3]}"


def failure(ex):
    """An error, without anything secret: its type and message (status words only)."""
    return f"{type(ex).__name__}: {ex}"


def status():
    cc = connect()
    try:
        d, sw = status_dict(cc)
        v = version_of(d)
        card_id = (cc.UID_SHA1 or "unknown")[:8]
        print(f"Card {card_id} (the first 8 characters of its serial's SHA-1, to tell cards apart)")
        print(f"  Applet version: {version_text(v)}  (GET STATUS answered {sw:#06x})")
        print(f"  Set up: {d.get('setup_done')}   Seeded: {d.get('is_seeded')}   2FA: {d.get('needs2FA')}")
        print(f"  PIN tries left: {d.get('PIN0_remaining_tries')}   PUK tries left: {d.get('PUK0_remaining_tries')}")
        print(f"  Secure channel required: {d.get('needs_secure_channel')}")
        print(f"  Feature policies (applets after v0.14-0.2 only): Schnorr {cc.feature_schnorr_policy}, Nostr {cc.feature_nostr_policy}")
        if None in v:
            print("  The card didn't say its version: it answers GET STATUS only once it's set up (older applets).")
        else:
            # The bypass (untweaked Schnorr) arrived in v0.14-0.2.
            has_bypass = (v[0], v[1]) > (0, 14) or ((v[0], v[1]) == (0, 14) and (v[2], v[3]) >= (0, 2))
            print(f"  Untweaked Schnorr (bypass) expected from its version: {'yes' if has_bypass else 'no'}")
        authenticity(cc, d)
    finally:
        close(cc)


def authenticity(cc, d):
    """The authenticity check, reported rather than raised.

    On applet v0.12, a set-up card exports its certificate only after the PIN
    (Brent's card 2f2817b2: PinRequiredError), and a card not set up yet
    refuses with 0x9C04. So on a set-up card the owner is asked for the PIN
    first, hidden, and may skip the check instead: a wrong PIN uses a try.
    """
    if d.get("setup_done"):
        print("  This card is set up: its PIN unlocks the certificate export (applet v0.12).")
        print("  Type its PIN (not shown), or press Enter to skip the authenticity check.")
        print(f"  A wrong PIN uses one of its tries ({d.get('PIN0_remaining_tries')} left).")
        pin = getpass.getpass("  PIN: ")
        if not pin:
            print("  Authenticity: SKIPPED (no PIN given)")
            return
        try:
            cc.card_verify_PIN_simple(pin)
        except Exception as ex:
            print(f"  Authenticity: NOT CHECKED: the PIN was refused ({failure(ex)})")
            return
        finally:
            pin = None
    try:
        authentic, txt_ca, txt_subca, txt_device, txt_error = cc.card_verify_authenticity()
    except Exception as ex:
        print(f"  Authenticity: NOT CHECKED ({failure(ex)})")
        return
    print(f"  Authenticity: {'PASSES' if authentic else 'FAILS'}")
    for name, txt in (("CA", txt_ca), ("Sub-CA", txt_subca), ("Device", txt_device)):
        first = next((line.strip() for line in str(txt).splitlines() if "Subject" in line or "CN" in line), str(txt).splitlines()[0] if txt else "")
        print(f"    {name}: {first[:100]}")
    if txt_error:
        print(f"    Why it fails: {txt_error}")


def ask_test_pin():
    print("Type a NEW test PIN for this card (4 to 16 characters). It isn't shown.")
    print("Use a test PIN only: one you use nowhere else.")
    pin = getpass.getpass("Test PIN: ")
    again = getpass.getpass("The same test PIN again: ")
    if pin != again:
        print("The two PINs differ. Nothing was sent to the card.")
        sys.exit(1)
    if not 4 <= len(pin.encode("utf-8")) <= 16:
        print("The PIN must be 4 to 16 characters. Nothing was sent to the card.")
        sys.exit(1)
    return pin


def test():
    if not selftest():
        sys.exit(1)
    from pysatochip.CardConnector import CardConnector  # noqa: F401  (fail early if it's missing)

    cc = connect()
    pin = None
    results = []

    def record(name, outcome):
        results.append((name, outcome))
        print(f"  {name}: {outcome}")

    try:
        d, _ = status_dict(cc)
        v = version_of(d)
        print(f"Card {(cc.UID_SHA1 or 'unknown')[:8]}, applet {version_text(v)}")
        if d.get("setup_done") or d.get("is_seeded"):
            print("This card is already set up or seeded, so it isn't fresh. Nothing was changed.")
            print("Use a fresh card, or factory-reset this one first (see the README).")
            sys.exit(1)

        # 1. Setup, as satochip-cli common-initial-setup does.
        pin = ask_test_pin()
        puk, pin1, puk1 = list(secrets.token_bytes(16)), list(secrets.token_bytes(16)), list(secrets.token_bytes(16))
        _, sw1, sw2 = cc.card_setup(PIN_TRIES, PUK_TRIES, list(pin.encode("utf-8")), puk, 1, 1, pin1, puk1,
                                    32, 0x0000, 0x01, 0x01, 0x01, option_flags=0, hmacsha160_key=None, amount_limit=0)
        del puk, pin1, puk1
        if (sw1, sw2) != (0x90, 0x00):
            print(f"Setup failed ({(sw1 << 8) | sw2:#06x}). Nothing else was tried.")
            sys.exit(1)
        d, _ = status_dict(cc)
        v = version_of(d)
        record("Applet", version_text(v))
        record("Setup", f"done; PIN tries {d.get('PIN0_remaining_tries')}, PUK tries {d.get('PUK0_remaining_tries')} (the PUK is random and was thrown away)")

        # 2. A seed nobody sees: 32 random bytes, given to the card once, kept nowhere.
        cc.card_verify_PIN_simple(pin)
        cc.card_bip32_import_seed(secrets.token_bytes(32))
        record("Seed", "imported (32 random bytes made here, never shown or kept)")
    finally:
        close(cc)

    # 3. A new session, as if the card had just been tapped: nothing without the PIN.
    # The card is seeded now, so a refusal here can only be for the missing PIN.
    cc = connect()
    try:
        try:
            cc.set_pin(0, None)
            cc.card_bip32_get_extendedkey(DEVICE_PATH)
            record("Without the PIN", "the card GAVE a key without the PIN (unexpected)")
        except Exception as ex:
            record("Without the PIN", f"refused ({failure(ex)})")

        # 4. A wrong PIN: one try used, nothing unlocked.
        wrong = secrets.token_hex(4)
        while wrong == pin:
            wrong = secrets.token_hex(4)
        try:
            cc.card_verify_PIN_simple(wrong)
            record("Wrong PIN", "ACCEPTED (unexpected)")
        except Exception as ex:
            record("Wrong PIN", f"refused ({failure(ex)})")
        del wrong
        d, _ = status_dict(cc)
        record("PIN tries left after one wrong PIN", str(d.get("PIN0_remaining_tries")))
        try:
            cc.set_pin(0, None)
            cc.card_bip32_get_extendedkey(DEVICE_PATH)
            record("After a wrong PIN", "the card GAVE a key (unexpected)")
        except Exception as ex:
            record("After a wrong PIN", f"still refused ({failure(ex)})")

        # 5. The right PIN: tries back to full.
        cc.card_verify_PIN_simple(pin)
        pin = None
        d, _ = status_dict(cc)
        record("PIN tries left after the right PIN", str(d.get("PIN0_remaining_tries")))

        # 6. DEVICE's key.
        pubkey, _ = cc.card_bip32_get_extendedkey(DEVICE_PATH)
        device33 = pubkey.get_public_key_bytes(compressed=True)
        device_x = device33[1:]
        record("DEVICE key at m/87'/1'/0'", device33.hex())

        # 7. ECDSA with the derived key (plain Savings, wsh(sortedmulti(2,...))).
        try:
            der, sw1, sw2 = cc.card_sign_transaction_hash(0xFF, list(ECDSA_MESSAGE), None)
            if (sw1, sw2) != (0x90, 0x00):
                record("ECDSA", f"refused ({(sw1 << 8) | sw2:#06x})")
            else:
                valid, low_s = ecdsa_check(device33, ECDSA_MESSAGE, bytes(der))
                record("ECDSA", f"{'VALID' if valid else 'INVALID'} DER signature; s is {'low' if low_s else 'HIGH (Satkeep must normalise it)'}")
        except Exception as ex:
            record("ECDSA", f"failed ({failure(ex)})")

        # 8. Schnorr with the UNTWEAKED key (Taproot script path: the multi_a leaf).
        try:
            response, sw1, sw2 = cc.card_taproot_tweak_privkey(0xFF, tweak=None, bypass_flag=True)
            if (sw1, sw2) != (0x90, 0x00):
                record("Untweaked Schnorr", f"the card refused to stage the key untweaked ({(sw1 << 8) | sw2:#06x})")
            else:
                staged_x = bytes(response[3:35])  # [size(2) | 0x04 | x | y | ...]
                record("Staged key is DEVICE's own (untweaked)", "yes" if staged_x == device_x else f"NO: {staged_x.hex()}")
                sig, sw1, sw2 = cc.card_sign_schnorr_hash(0xFF, list(SCHNORR_MESSAGE), None)
                if (sw1, sw2) != (0x90, 0x00):
                    record("Untweaked Schnorr", f"signing refused ({(sw1 << 8) | sw2:#06x})")
                else:
                    ok = schnorr_verify(SCHNORR_MESSAGE, device_x, bytes(sig))
                    record("Untweaked Schnorr", f"{'VALID' if ok else 'INVALID'} BIP340 signature for DEVICE's x-only key")
        except Exception as ex:
            record("Untweaked Schnorr", f"failed ({failure(ex)})")

        # 9. Schnorr with the BIP341 tweak and no script tree (key path), to compare.
        try:
            response, sw1, sw2 = cc.card_taproot_tweak_privkey(0xFF, tweak=None, bypass_flag=False)
            if (sw1, sw2) != (0x90, 0x00):
                record("Tweaked Schnorr (key path)", f"refused ({(sw1 << 8) | sw2:#06x})")
            else:
                staged_x = bytes(response[3:35])
                expected = bip341_output_key(device_x)
                record("Tweaked key matches BIP341 (no script tree)", "yes" if staged_x == expected else "NO")
                sig, sw1, sw2 = cc.card_sign_schnorr_hash(0xFF, list(SCHNORR_MESSAGE), None)
                ok = (sw1, sw2) == (0x90, 0x00) and schnorr_verify(SCHNORR_MESSAGE, staged_x, bytes(sig))
                record("Tweaked Schnorr (key path)", "VALID" if ok else f"not valid ({(sw1 << 8) | sw2:#06x})")
        except Exception as ex:
            record("Tweaked Schnorr (key path)", f"failed ({failure(ex)})")

        # 10. A mainnet path: does the card refuse it? (Satkeep must, either way.)
        try:
            cc.card_bip32_get_extendedkey(MAINNET_PATH)
            record("Mainnet path m/87'/0'/0'", "the card derives it: the card doesn't know networks, so Satkeep must refuse it")
        except Exception as ex:
            record("Mainnet path m/87'/0'/0'", f"refused by the card ({failure(ex)})")
    finally:
        pin = None
        close(cc)

    print()
    print("Copy everything from 'Card ...' above into the PR. It holds no PIN, seed or private key.")


def main():
    command = sys.argv[1] if len(sys.argv) > 1 else ""
    if command == "selftest":
        sys.exit(0 if selftest() else 1)
    if command == "status":
        status()
    elif command == "test":
        test()
    else:
        print(__doc__)
        sys.exit(2)


if __name__ == "__main__":
    main()
