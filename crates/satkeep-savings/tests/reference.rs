//! The reference file, `reference/savings-addresses.json`: what Savings
//! gives for known public keys, in both shapes, for anything outside this
//! repo's Rust tests to compare with. The iPhone app's copy of these rules is
//! checked against it, on the phone.
//!
//! - It must be exactly what this crate gives now.
//! - Bitcoin Core must derive the same addresses from its descriptors, so it
//!   isn't only Satkeep agreeing with itself.
//! - It holds public keys, descriptors and addresses only.
//!
//! The keys come from BIP39's published test phrases, which never hold funds.
//! The phrases stay in this file.
//!
//! When the rules change on purpose, write it again and review the change:
//! `SATKEEP_WRITE_REFERENCE=1 cargo test -p satkeep-savings --test reference the_reference_file_is_exactly`

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::str::FromStr;

use bdk_bitcoind_rpc::bitcoincore_rpc::RpcApi;
use bdk_wallet::{KeychainKind, Wallet};
use common::Node;
use satkeep_backup::setup::holds_private_key;
use satkeep_savings::bitcoin::address::NetworkUnchecked;
use satkeep_savings::bitcoin::bip32::Xpub;
use satkeep_savings::bitcoin::{Address, Network, NetworkKind, ScriptBuf};
use satkeep_savings::checkin::HeirDelayRules;
use satkeep_savings::miniscript::descriptor::DescriptorPublicKey;
use satkeep_savings::{
    DEFAULT_HEIR_DELAY, DEFAULT_MIN_HEIR_DELAY, Delays, Error, HolderKey, Role, SavingsKeys, SavingsPolicy,
    contains_recovery_phrase,
};
use serde_json::{Value, json};

/// How many receive, and how many change, addresses each wallet lists.
const ADDRESSES: u32 = 20;

/// BIP39's published 12-word English test phrases.
const PHRASES: [&str; 8] = [
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
    "legal winner thank year wave sausage worth useful legal winner thank yellow",
    "letter advice cage absurd amount doctor acoustic avoid letter advice cage above",
    "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong",
    "ozone drill grab fiber curtain grace pudding thank cruise elder eight picnic",
    "scheme spot photo card baby mountain device kick cradle pact join borrow",
    "cat swing flag economy stadium alone churn speed unique patch report train",
    "vessel ladder alter error federal sibling chat ability sun glass valve picture",
];

/// Which phrase is PHONE, DEVICE, HELPER and HEIR in each set of keys. The
/// third set reuses phrases in other roles, so a mix-up of roles shows.
const SETS: [[usize; 4]; 3] = [[0, 1, 2, 3], [4, 5, 6, 7], [3, 6, 1, 4]];

/// The public keys of one wallet, as text, and its heir delay.
#[derive(Clone)]
struct Setup {
    phone: String,
    device: String,
    helper: String,
    heir: Option<String>,
    heir_delay: Option<u16>,
}

impl Setup {
    fn plain(set: [usize; 4]) -> Self {
        let [phone, device, helper, _] = set.map(key);
        Self { phone, device, helper, heir: None, heir_delay: None }
    }

    fn with_heir(set: [usize; 4], heir_delay: u16) -> Self {
        Self { heir: Some(key(set[3])), heir_delay: Some(heir_delay), ..Self::plain(set) }
    }

    /// The Savings wallet on signet, through every rule a new wallet meets.
    fn policy(&self) -> Result<SavingsPolicy, Error> {
        let key = |text: &String| DescriptorPublicKey::from_str(text).expect("a public key");
        let keys =
            SavingsKeys::new(key(&self.phone), key(&self.device), key(&self.helper), self.heir.as_ref().map(key))?;
        let delays = self.heir_delay.map_or(Ok(Delays::none()), Delays::with_heir)?;
        let policy = SavingsPolicy::new(keys, delays, Network::Signet)?;
        if policy.has_heir() {
            HeirDelayRules::DEFAULT.check(delays)?;
        }
        Ok(policy)
    }

    fn json(&self) -> Value {
        json!({
            "phone": self.phone,
            "device": self.device,
            "helper": self.helper,
            "heir": self.heir,
            "heir_delay": self.heir_delay,
        })
    }
}

/// The public key every Satkeep holder uses, from a published phrase.
fn key(phrase: usize) -> String {
    HolderKey::from_secret_str(PHRASES[phrase]).expect("a published phrase").public_key(0).to_string()
}

/// `key`, written as a mainnet key.
fn as_mainnet(key: &str) -> String {
    let (origin, rest) = key.split_once(']').expect("an origin");
    let (xpub, path) = rest.split_once('/').expect("a path");
    let mut xpub = Xpub::from_str(xpub).expect("an extended public key");
    xpub.network = NetworkKind::Main;
    format!("{origin}]{xpub}/{path}")
}

/// One wallet's entry: its keys, descriptor and first addresses.
fn wallet_entry(set: usize, setup: &Setup) -> Value {
    let policy = setup.policy().expect("an allowed wallet");
    let (receive, change) = policy.receive_and_change();
    let wallet = Wallet::create(receive, change)
        .network(Network::Signet)
        .create_wallet_no_persist()
        .expect("a wallet from the policy");
    let addresses = |keychain| -> Vec<String> {
        (0..ADDRESSES).map(|i| wallet.peek_address(keychain, i).address.to_string()).collect()
    };
    let mut entry = setup.json();
    entry["set"] = json!(set);
    entry["shape"] = json!(if policy.has_heir() { "with_heir" } else { "plain" });
    entry["descriptor"] = json!(policy.export_descriptor());
    entry["receive"] = json!(addresses(KeychainKind::External));
    entry["change"] = json!(addresses(KeychainKind::Internal));
    entry
}

/// What must be refused: the refusal's name, the keys it's about, and the
/// setup.
fn refused() -> Vec<(&'static str, Vec<&'static str>, Setup)> {
    let plain = Setup::plain(SETS[0]);
    let with_heir = Setup::with_heir(SETS[0], DEFAULT_HEIR_DELAY);
    vec![
        ("MainnetKey", vec!["phone"], Setup { phone: as_mainnet(&plain.phone), ..plain.clone() }),
        ("SameKey", vec!["phone", "device"], Setup { device: plain.phone.clone(), ..plain }),
        ("HeirAndDelayMismatch", vec![], Setup { heir_delay: None, ..with_heir.clone() }),
        ("HeirAndDelayMismatch", vec![], Setup { heir: None, ..with_heir.clone() }),
        ("HeirDelayTooShort", vec![], Setup { heir_delay: Some(DEFAULT_MIN_HEIR_DELAY - 1), ..with_heir }),
    ]
}

/// The whole file, from this crate as it is now. Objects' keys are sorted,
/// so the text is the same however serde_json is built.
fn generate() -> String {
    let wallets: Vec<Value> = SETS
        .iter()
        .enumerate()
        .flat_map(|(i, set)| {
            [Setup::plain(*set), Setup::with_heir(*set, DEFAULT_HEIR_DELAY)].map(|setup| wallet_entry(i + 1, &setup))
        })
        .collect();
    let refused: Vec<Value> = refused()
        .into_iter()
        .map(|(refusal, about, setup)| {
            let mut entry = setup.json();
            entry["refusal"] = json!(refusal);
            entry["about"] = json!(about);
            entry
        })
        .collect();
    let mut file = json!({
        "about": "Satkeep Savings: descriptors and addresses for public test keys, on signet. \
                  Written by crates/satkeep-savings/tests/reference.rs; don't edit. \
                  The keys are public, so never send anything to these addresses.",
        "network": "signet",
        "wallets": wallets,
        "refused": refused,
    });
    file.sort_all_objects();
    serde_json::to_string_pretty(&file).expect("plain JSON") + "\n"
}

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("reference/savings-addresses.json")
}

/// The committed file. Git may check it out with Windows line endings.
fn committed() -> String {
    std::fs::read_to_string(path()).expect("the reference file").replace("\r\n", "\n")
}

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).expect("the reference file is JSON")
}

fn strings(list: &Value) -> Vec<String> {
    list.as_array().expect("a list").iter().map(|v| v.as_str().expect("text").to_owned()).collect()
}

/// Every piece of text in `value`, however deep.
fn all_text(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(s) => found.push(s.clone()),
        Value::Array(list) => list.iter().for_each(|v| all_text(v, found)),
        Value::Object(map) => map.values().for_each(|v| all_text(v, found)),
        _ => {}
    }
}

/// A signet address's script. Core's node here is on regtest, whose addresses
/// are written differently, so scripts are compared, not text.
fn script(address: &str, network: Network) -> ScriptBuf {
    let address: Address<NetworkUnchecked> = address.parse().expect("an address");
    address.require_network(network).expect("an address on that network").script_pubkey()
}

/// The addresses in one of the file's wallets that Bitcoin Core doesn't
/// derive from its descriptor. Uses none of this crate's code.
fn core_disagrees_about(node: &Node, wallet: &Value) -> Vec<String> {
    let descriptor = wallet["descriptor"].as_str().expect("a descriptor");
    // Core checks the checksum too.
    let info: Value = node.rpc().call("getdescriptorinfo", &[json!(descriptor)]).expect("Core reads the descriptor");
    assert_eq!(info["hasprivatekeys"], json!(false));
    let body = descriptor.split_once('#').expect("a checksum").0;
    let mut wrong = Vec::new();
    for (list, branch) in [("receive", "/0/*"), ("change", "/1/*")] {
        let single = body.replace("/<0;1>/*", branch);
        let info: Value = node.rpc().call("getdescriptorinfo", &[json!(single)]).expect("Core reads one branch");
        let core: Vec<String> = node
            .rpc()
            .call("deriveaddresses", &[info["descriptor"].clone(), json!([0, ADDRESSES - 1])])
            .expect("Core derives addresses");
        let listed = strings(&wallet[list]);
        assert_eq!((core.len(), listed.len()), (ADDRESSES as usize, ADDRESSES as usize));
        for (core, listed) in core.iter().zip(&listed) {
            if script(core, Network::Regtest) != script(listed, Network::Signet) {
                wrong.push(listed.clone());
            }
        }
    }
    wrong
}

#[test]
fn the_reference_file_is_exactly_what_satkeep_savings_gives() {
    let now = generate();
    if std::env::var_os("SATKEEP_WRITE_REFERENCE").is_some() {
        // CI only ever checks the file; writing it there would hide a difference.
        assert!(std::env::var_os("CI").is_none(), "the reference file isn't written in CI");
        std::fs::create_dir_all(path().parent().unwrap()).unwrap();
        std::fs::write(path(), &now).unwrap();
    }
    // Not assert_eq!, which would print both files whole.
    let committed = committed();
    if committed != now {
        let line = committed.lines().zip(now.lines()).take_while(|(a, b)| a == b).count() + 1;
        panic!("the reference file differs from what satkeep-savings gives, from line {line}; see tests/reference.rs");
    }
}

#[test]
fn the_reference_file_has_240_different_addresses_in_both_shapes() {
    let file = parsed(&committed());
    let wallets = file["wallets"].as_array().unwrap();
    assert_eq!(wallets.len(), 6);
    let mut addresses = BTreeSet::new();
    for (i, wallet) in wallets.iter().enumerate() {
        let descriptor = wallet["descriptor"].as_str().unwrap();
        assert_eq!(wallet["set"], json!(i / 2 + 1));
        if i % 2 == 0 {
            assert_eq!(wallet["shape"], "plain");
            assert!(descriptor.starts_with("wsh(sortedmulti(2,"), "{descriptor}");
        } else {
            assert_eq!(wallet["shape"], "with_heir");
            assert!(descriptor.starts_with("wsh(or_d(multi(2,") && descriptor.contains(",older(61320))))#"));
        }
        for list in ["receive", "change"] {
            let listed = strings(&wallet[list]);
            assert_eq!(listed.len(), ADDRESSES as usize);
            assert!(listed.iter().all(|a| a.starts_with("tb1q")));
            addresses.extend(listed);
        }
    }
    assert_eq!(addresses.len(), 240);
}

#[test]
fn bitcoin_core_derives_every_address_in_the_reference_file() {
    let node = Node::start();
    let file = parsed(&committed());
    let wallets = file["wallets"].as_array().unwrap();
    assert_eq!(wallets.len(), 6);
    for wallet in wallets {
        assert_eq!(core_disagrees_about(&node, wallet), Vec::<String>::new());
    }

    // The check must be able to fail: one address swapped for another
    // wallet's is found, in either list and either shape.
    for (i, list, index) in [(0, "receive", 0), (1, "change", 19)] {
        let mut changed = wallets[i].clone();
        let other = wallets[i + 2][list][index].clone();
        changed[list][index] = other.clone();
        assert_eq!(core_disagrees_about(&node, &changed), [other.as_str().unwrap()]);
    }
}

#[test]
fn the_reference_file_holds_no_private_key_or_phrase() {
    let mut text = Vec::new();
    all_text(&parsed(&committed()), &mut text);
    assert!(text.len() > 240);
    for piece in &text {
        assert!(!holds_private_key(piece) && !contains_recovery_phrase(piece), "a private key in the reference file");
    }
    // The checks work on the phrases this file is made from.
    for phrase in PHRASES {
        assert!(contains_recovery_phrase(phrase));
    }
}

#[test]
fn each_refused_case_is_refused_for_the_reason_the_file_gives() {
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let file = parsed(&committed());
    let cases = file["refused"].as_array().unwrap();
    assert_eq!(cases.len(), 5);
    for case in cases {
        let setup = Setup {
            phone: text(&case["phone"]).unwrap(),
            device: text(&case["device"]).unwrap(),
            helper: text(&case["helper"]).unwrap(),
            heir: text(&case["heir"]),
            heir_delay: case["heir_delay"].as_u64().map(|d| d.try_into().unwrap()),
        };
        let (refusal, about): (_, Vec<&str>) = match setup.policy().expect_err("must be refused") {
            Error::MainnetKey(role) => ("MainnetKey", vec![name(role)]),
            Error::DuplicateKey(a, b) => ("SameKey", vec![name(a), name(b)]),
            Error::HeirAndDelayMismatch => ("HeirAndDelayMismatch", vec![]),
            Error::HeirDelayTooShort { .. } => ("HeirDelayTooShort", vec![]),
            other => panic!("refused for another reason: {other}"),
        };
        assert_eq!((json!(refusal), json!(about)), (case["refusal"].clone(), case["about"].clone()));
    }
}

/// The name the file uses for a key.
fn name(role: Role) -> &'static str {
    match role {
        Role::Phone => "phone",
        Role::Device => "device",
        Role::Helper => "helper",
        Role::Heir => "heir",
    }
}
