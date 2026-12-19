//! What Satkeep says when the Ledger answers with a status it doesn't know,
//! as a locked Ledger does.
//!
//! Speculos can't be locked: it always tells the app that the PIN was
//! entered (`sys_os_global_pin_is_validated` in its `src/bolos/os.c`). So a
//! stand-in listens on Speculos's APDU port, 127.0.0.1:9999, speaks its
//! protocol, and gives the answer Ledger's SDK gives for a locked device,
//! `0x5515` (`SWO_SEC_PIN_15`). The real async-hwi code reads it.
//!
//! Needs no emulator and no node, so a plain `cargo test` runs it. It can't
//! run beside Speculos, which uses the same port; CI runs them in different
//! jobs.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use satkeep_ledger::{Error, Ledger, Registration};
use satkeep_savings::bitcoin::psbt::Psbt;
use satkeep_savings::bitcoin::transaction::Version;
use satkeep_savings::bitcoin::{Amount, Network, ScriptBuf, Transaction, TxOut, absolute};
use satkeep_savings::{Delays, HolderKey, SavingsKeys, SavingsPolicy};

/// What a locked Ledger answers to any command, from Ledger's SDK.
const LOCKED: u16 = 0x5515;
/// "Signature fail": a status async-hwi does know.
const SIGNATURE_FAIL: u16 = 0xB008;
const WHAT_TO_DO: &str = "the Ledger gave an answer Satkeep doesn't know, as it does when it's locked: \
                          unlock it, open the Bitcoin Test app, and try again";

/// A stand-in Ledger that answers every command with the next of `answers`,
/// a status and its data, and stops after the last.
fn stand_in(answers: Vec<(u16, Vec<u8>)>) -> thread::JoinHandle<()> {
    let listener = TcpListener::bind("127.0.0.1:9999").expect("port 9999 free (is Speculos running?)");
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        for (status, data) in answers {
            read_command(&mut stream);
            stream.write_all(&(data.len() as u32).to_be_bytes()).unwrap();
            stream.write_all(&[data.as_slice(), &status.to_be_bytes()].concat()).unwrap();
        }
    })
}

fn read_command(stream: &mut TcpStream) {
    let mut length = [0; 4];
    stream.read_exact(&mut length).unwrap();
    let mut command = vec![0; u32::from_be_bytes(length) as usize];
    stream.read_exact(&mut command).unwrap();
}

fn policy() -> SavingsPolicy {
    let key = || HolderKey::generate().public_key(0);
    let keys = SavingsKeys::new(key(), key(), key(), None).unwrap();
    SavingsPolicy::new(keys, Delays::none(), Network::Regtest).unwrap()
}

// One test, since every case needs the same port.
#[test]
fn a_locked_ledger_says_what_to_do() {
    let policy = policy();

    // Reading DEVICE's key and registering both start by asking for the
    // fingerprint (command 5), which is where a locked Ledger stops them.
    for call in [
        (|l: &mut Ledger, _: &SavingsPolicy| l.public_key().map(drop)) as fn(&mut Ledger, &SavingsPolicy) -> _,
        |l, p| l.register(p).map(drop),
    ] {
        let ledger = stand_in(vec![(LOCKED, vec![])]);
        let err = call(&mut Ledger::connect_speculos().unwrap(), &policy).expect_err("locked");
        assert!(matches!(err, Error::UnknownAnswer), "{err}");
        assert_eq!(err.to_string(), WHAT_TO_DO);
        ledger.join().unwrap();
    }

    // Signing: the same, and the payment is left as it was.
    let registration =
        Registration { name: "Satkeep Savings".into(), descriptor: policy.export_descriptor(), hmac: [0; 32] };
    let payment = Psbt::from_unsigned_tx(Transaction {
        version: Version::TWO,
        lock_time: absolute::LockTime::ZERO,
        input: vec![Default::default()],
        output: vec![TxOut { value: Amount::from_sat(1_000), script_pubkey: ScriptBuf::new() }],
    })
    .unwrap();
    let ledger = stand_in(vec![(LOCKED, vec![])]);
    let mut psbt = payment.clone();
    let err = Ledger::connect_speculos().unwrap().sign(&registration, &mut psbt).expect_err("locked");
    assert!(matches!(err, Error::UnknownAnswer), "{err}");
    assert!(psbt == payment, "the payment was changed");
    ledger.join().unwrap();

    // Unlocked in between, the same connection works again.
    let ledger = stand_in(vec![(LOCKED, vec![]), (0x9000, vec![1, 2, 3, 4])]);
    let mut connection = Ledger::connect_speculos().unwrap();
    assert!(matches!(connection.fingerprint(), Err(Error::UnknownAnswer)));
    assert_eq!(connection.fingerprint().unwrap().to_string(), "01020304");
    ledger.join().unwrap();

    // A status it does know isn't taken for a locked Ledger.
    let ledger = stand_in(vec![(SIGNATURE_FAIL, vec![])]);
    let err = Ledger::connect_speculos().unwrap().fingerprint().expect_err("a known refusal");
    assert!(matches!(err, Error::Refused(_)), "{err}");
    ledger.join().unwrap();
}
