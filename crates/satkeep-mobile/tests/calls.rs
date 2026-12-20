//! Both calls, as Swift makes them. The addresses are checked against
//! satkeep-savings' reference file, which Bitcoin Core also agrees with.

use satkeep_mobile::{Refusal, SavingsAddresses, SavingsKey, library_info, savings_addresses};
use satkeep_savings::bitcoin::NetworkKind;
use satkeep_savings::bitcoin::bip32::{DerivationPath, Xpriv};
use satkeep_savings::bitcoin::key::Secp256k1;
use serde_json::{Value, json};

/// BIP39's best-known published test phrase. It never holds funds.
const PHRASE: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

fn reference() -> Value {
    serde_json::from_str(include_str!("../../satkeep-savings/reference/savings-addresses.json")).unwrap()
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// One of the reference file's entries, passed to the library.
fn ask(entry: &Value) -> Result<SavingsAddresses, Refusal> {
    savings_addresses(
        text(&entry["phone"]).unwrap(),
        text(&entry["device"]).unwrap(),
        text(&entry["helper"]).unwrap(),
        text(&entry["heir"]),
        entry["heir_delay"].as_u64().map(|d| d.try_into().unwrap()),
    )
}

/// A wallet with a beneficiary from the reference file, with `key` in place
/// of the one in `role`.
fn with(role: &str, key: &str) -> Result<SavingsAddresses, Refusal> {
    let mut entry = reference()["wallets"][1].clone();
    assert_ne!(entry["heir"], Value::Null);
    entry[role] = json!(key);
    ask(&entry)
}

const ROLES: [(&str, SavingsKey); 4] = [
    ("phone", SavingsKey::Phone),
    ("device", SavingsKey::Device),
    ("helper", SavingsKey::Helper),
    ("heir", SavingsKey::Heir),
];

#[test]
fn it_gives_every_descriptor_and_address_in_the_reference_file() {
    let file = reference();
    let wallets = file["wallets"].as_array().unwrap();
    assert_eq!(wallets.len(), 6);
    for wallet in wallets {
        let given = ask(wallet).unwrap();
        assert_eq!(json!(given.descriptor), wallet["descriptor"]);
        assert_eq!((given.receive.len(), given.change.len()), (20, 20));
        assert_eq!(json!(given.receive), wallet["receive"]);
        assert_eq!(json!(given.change), wallet["change"]);
    }
}

#[test]
fn it_refuses_every_forbidden_case_in_the_reference_file_for_its_reason() {
    use Refusal::*;
    use SavingsKey::*;
    let file = reference();
    let refusals: Vec<_> = file["refused"].as_array().unwrap().iter().map(|case| ask(case).unwrap_err()).collect();
    assert_eq!(
        refusals,
        [
            MainnetKey { key: Phone },
            SameKey { first: Phone, second: Device },
            HeirAndDelayMismatch,
            HeirAndDelayMismatch,
            HeirDelayTooShort
        ]
    );
}

#[test]
fn it_refuses_a_zero_delay_and_one_block_and_takes_exactly_the_minimum() {
    let mut entry = reference()["wallets"][1].clone();
    for (delay, refusal) in [(0, Some(Refusal::HeirDelayZero)), (1, Some(Refusal::HeirDelayTooShort)), (26_280, None)] {
        entry["heir_delay"] = json!(delay);
        assert_eq!(ask(&entry).err(), refusal, "{delay}");
    }
}

#[test]
fn it_refuses_the_wrong_kind_of_key_in_every_place_and_says_which() {
    let secp = Secp256k1::new();
    let single = Xpriv::new_master(NetworkKind::Test, &[7; 32]).unwrap().to_priv().public_key(&secp).to_string();
    for (role, key) in ROLES {
        assert_eq!(with(role, &single).unwrap_err(), Refusal::KeyShape { key });
        for unreadable in ["", "not a key", "[73c5da0a/87'/1'/0']tpub/<0;1>/*"] {
            assert_eq!(with(role, unreadable).unwrap_err(), Refusal::KeyNotReadable { key });
        }
    }
}

/// A private key or a recovery phrase pasted into any key's place is refused,
/// and the refusal, however it's printed, has no part of it.
#[test]
fn it_refuses_private_keys_and_phrases_without_repeating_them() {
    let secp = Secp256k1::new();
    let master = Xpriv::new_master(NetworkKind::Test, &[7; 32]).unwrap();
    let path: DerivationPath = "87'/1'/0'".parse().unwrap();
    let account = master.derive_priv(&secp, &path).unwrap();
    let origin = format!("[{}/87'/1'/0']", master.fingerprint(&secp));
    let wif = account.to_priv().to_wif();
    let mainnet = Xpriv::new_master(NetworkKind::Main, &[7; 32]).unwrap();
    let private = [
        PHRASE.to_string(),
        master.to_string(),
        account.to_string(),
        format!("{origin}{account}/<0;1>/*"),
        format!("{mainnet}/<0;1>/*"),
        wif,
        master.to_priv().to_string(),
    ];
    for (role, key) in ROLES {
        for secret in &private {
            let refusal = with(role, secret).unwrap_err();
            assert_eq!(refusal, Refusal::KeyNotReadable { key });
            for shown in [refusal.to_string(), format!("{refusal:?}")] {
                assert!(!secret.split(['/', ']', ' ']).any(|part| part.len() > 3 && shown.contains(part)));
            }
        }
    }
}

#[test]
fn it_gives_its_version_and_a_commit() {
    let info = library_info();
    assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    assert!(info.commit == "unknown" || (info.commit.len() == 40 && info.commit.bytes().all(|b| b.is_ascii_hexdigit())));
}
