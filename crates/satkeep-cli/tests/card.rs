//! `satkeep sign --card` and `satkeep card-key`, with no card attached:
//! everything checked before the card is looked for. Signing with a card
//! itself is tested against the simulated card in `satkeep-satochip`, and
//! on a real test card by the hardware steps in its README.

mod common;

use std::fs;
use std::str::FromStr;

use common::{Cli, Holders, Node, expect_failure};
use satkeep_savings::bitcoin::{Address, Amount, Network};

/// A funded wallet (plain, or with a beneficiary) and an unsigned payment.
fn payment(node: &Node, plain: bool) -> (Cli<'_>, String) {
    let cli = Cli::new(node);
    if plain {
        cli.create_plain(&Holders::generate());
    } else {
        cli.create(&Holders::generate(), 20);
    }
    let address = cli.ok(&["address"]);
    let address = Address::from_str(address.trim()).unwrap().require_network(Network::Regtest).unwrap();
    node.send_to(&address, Amount::from_btc(1.0).unwrap());
    node.mine(1);
    let psbt = cli.path("pay.psbt");
    cli.ok(&["send", "--to", &node.new_address().to_string(), "--all", "--out", &psbt]);
    (cli, psbt)
}

#[test]
fn a_wallet_with_a_beneficiary_is_refused_before_looking_for_a_card() {
    let node = Node::start();
    let (cli, psbt) = payment(&node, false);
    let unsigned = fs::read_to_string(&psbt).unwrap();
    let args = ["sign", "--psbt", &psbt, "--card"];
    let out = cli.run_with_stdin(&args, "y\n");
    let shown = String::from_utf8_lossy(&out.stdout).to_string();
    let err = expect_failure(&args, out);
    assert!(err.contains("a card can sign only Savings without a beneficiary for now"), "{err}");
    assert!(!shown.contains("Approve?"), "the payment was offered for approval: {shown}");
    assert_eq!(fs::read_to_string(&psbt).unwrap(), unsigned);
}

#[test]
fn a_declined_payment_never_looks_for_a_card() {
    let node = Node::start();
    let (cli, psbt) = payment(&node, true);
    let unsigned = fs::read_to_string(&psbt).unwrap();
    for args in [vec!["sign", "--psbt", &psbt, "--card"], vec!["sign", "--psbt", &psbt, "--card", "--pin-stdin"]] {
        // The PIN line is never read: approval comes first.
        let out = cli.run_with_stdin(&args, "n\n1234\n");
        let shown = String::from_utf8_lossy(&out.stdout).to_string();
        let err = expect_failure(&args, out);
        assert!(shown.contains("Approve? (y/N)"), "{shown}");
        assert!(err.contains("not approved; nothing was signed"), "{err}");
        assert!(!err.contains("card") && !err.contains("reader"), "it looked for a card: {err}");
        assert_eq!(fs::read_to_string(&psbt).unwrap(), unsigned);
    }
}

#[test]
fn card_signing_takes_no_key_and_no_ledger() {
    let node = Node::start();
    let (cli, psbt) = payment(&node, true);
    let key_file = cli.path("phone.key");
    for extra in [vec!["--key-file", key_file.as_str()], vec!["--key-stdin"], vec!["--ledger"]] {
        let mut args = vec!["sign", "--psbt", &psbt, "--card"];
        args.extend(extra);
        let err = cli.fails(&args);
        assert!(err.contains("cannot be used with"), "{args:?}: {err}");
    }
    // --pin-stdin is only for the card.
    let err = cli.fails(&["sign", "--psbt", &psbt, "--key-file", &key_file, "--pin-stdin"]);
    assert!(err.contains("cannot be used with"), "{err}");
}
