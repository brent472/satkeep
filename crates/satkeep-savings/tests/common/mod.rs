//! Regtest harness for the Savings spending-path tests.
//!
//! Every test starts its own throwaway `bitcoind` (from `BITCOIND_EXE`) in a
//! temporary folder on a random local RPC port with P2P off, and generates
//! fresh keys in memory. Nothing here touches a long-running node, and no
//! private key is ever printed, logged or written to disk.

#![allow(dead_code)] // each test binary uses a different part of the harness

use bdk_bitcoind_rpc::{Emitter, NO_EXPECTED_MEMPOOL_TXS};
use bdk_wallet::descriptor::policy::Condition;
use bdk_wallet::{KeychainKind, SignOptions, Wallet};
use satkeep_savings::bitcoin::psbt::Psbt;
use satkeep_savings::checkin::HeirDelayRules;
use satkeep_savings::bitcoin::taproot::{LeafVersion, TapLeafHash};
use satkeep_savings::bitcoin::{Address, Amount, FeeRate, Network, Transaction, Witness, XOnlyPublicKey};
use satkeep_savings::miniscript::descriptor::DescriptorPublicKey;
use satkeep_savings::miniscript::{Miniscript, Segwitv0, Tap};
use satkeep_savings::{Delays, HeirShape, HolderKey, SavingsKeys, SavingsPolicy};

/// Fixed fee rate for every test spend. Regtest has no fee estimates; this
/// sits safely above the default relay minimum.
pub const FEE_RATE: FeeRate = FeeRate::from_sat_per_vb_u32(2);

/// The minimum heir delay in these tests, far below the placeholder default
/// (`DEFAULT_MIN_HEIR_DELAY`), so regtest can use delays of a few blocks.
pub const MIN_HEIR_DELAY: u16 = 10;

/// What a new wallet's heir delay must allow in these tests: at least
/// [`MIN_HEIR_DELAY`], with room for check-ins every 6 blocks and a 3-block
/// margin, so any heir delay from 10 blocks up fits.
pub const HEIR_DELAY_RULES: HeirDelayRules =
    HeirDelayRules { min_heir_delay: MIN_HEIR_DELAY, checkin_interval: Some(6), checkin_margin: 3 };

pub use satkeep_testenv::Node;

/// The four holders. HEIR's key is only in the wallet when it has a
/// beneficiary; in plain Savings, HEIR is a stranger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    Phone,
    Device,
    Helper,
    Heir,
}

pub use satkeep_savings::spend::Path;

// ------------------------------------------------------------- wallet -----

/// A watch-only BDK wallet for one Savings policy, plus the key holders who
/// can sign for it.
pub struct Savings {
    pub policy: SavingsPolicy,
    pub wallet: Wallet,
    phone: HolderKey,
    device: HolderKey,
    helper: HolderKey,
    heir: HolderKey,
    /// The shape this wallet, and any wallet it adds a beneficiary in, uses.
    shape: HeirShape,
}

/// Both shapes of Savings with a beneficiary: P2WSH, which Satkeep uses, and
/// the Taproot version, kept working in case the outside review prefers it.
pub const HEIR_SHAPES: [HeirShape; 2] = [HeirShape::P2wsh, HeirShape::Taproot];

impl Savings {
    /// Fresh keys. With an heir delay, Savings with a beneficiary in P2WSH;
    /// with `Delays::none()`, plain 2 of 3.
    pub fn new(delays: Delays) -> Self {
        Self::new_in(HeirShape::P2wsh, delays)
    }

    /// Like [`Self::new`], with a beneficiary in `shape`.
    pub fn new_in(shape: HeirShape, delays: Delays) -> Self {
        let keys = [(); 4].map(|_| HolderKey::generate());
        Self::assemble(shape, keys, None, None, delays)
    }

    /// The same PHONE, DEVICE and HELPER, and the same HEIR holder, as a
    /// wallet with a beneficiary, in this wallet's shape: what adding one
    /// moves Savings to. A DEVICE key from outside stays DEVICE.
    pub fn with_heir_added(&self, heir_delay: u16) -> Self {
        let copy = |k: &HolderKey| HolderKey::from_secret_str(&k.to_secret_string()).unwrap();
        let keys = [copy(&self.phone), copy(&self.device), copy(&self.helper), copy(&self.heir)];
        Self::assemble(self.shape, keys, Some(self.device_key()), None, Delays::with_heir(heir_delay).unwrap())
    }

    /// The same PHONE, DEVICE and HELPER with a beneficiary, but a HEIR key
    /// nobody here holds: where a dishonest move would send Savings.
    pub fn with_stranger_as_heir(&self, heir_delay: u16) -> Self {
        let copy = |k: &HolderKey| HolderKey::from_secret_str(&k.to_secret_string()).unwrap();
        let keys = [copy(&self.phone), copy(&self.device), copy(&self.helper), HolderKey::generate()];
        Self::assemble(self.shape, keys, Some(self.device_key()), None, Delays::with_heir(heir_delay).unwrap())
    }

    /// Fresh PHONE, HELPER and HEIR, with DEVICE's public key from outside,
    /// such as a Ledger's. `Holder::Device` then signs nothing here: DEVICE
    /// signs wherever its key is.
    pub fn with_device_key(device: DescriptorPublicKey, delays: Delays) -> Self {
        Self::with_device_key_in(HeirShape::P2wsh, device, delays)
    }

    /// Like [`Self::with_device_key`], with a beneficiary in `shape`.
    pub fn with_device_key_in(shape: HeirShape, device: DescriptorPublicKey, delays: Delays) -> Self {
        let keys = [(); 4].map(|_| HolderKey::generate());
        Self::assemble(shape, keys, Some(device), None, delays)
    }

    /// Fresh PHONE, DEVICE and HELPER, with HEIR's public key from outside,
    /// such as a card's. `Holder::Heir` then signs nothing here.
    pub fn with_heir_key(heir: DescriptorPublicKey, heir_delay: u16) -> Self {
        let keys = [(); 4].map(|_| HolderKey::generate());
        Self::assemble(HeirShape::P2wsh, keys, None, Some(heir), Delays::with_heir(heir_delay).unwrap())
    }

    /// DEVICE's public key in this wallet.
    fn device_key(&self) -> DescriptorPublicKey {
        self.policy.keys().get(satkeep_savings::Role::Device).expect("DEVICE is always there").clone()
    }

    /// The shape this wallet's beneficiary version uses.
    pub fn shape(&self) -> HeirShape {
        self.shape
    }

    fn assemble(
        shape: HeirShape,
        [phone, device, helper, heir]: [HolderKey; 4],
        device_key: Option<DescriptorPublicKey>,
        heir_key: Option<DescriptorPublicKey>,
        delays: Delays,
    ) -> Self {
        let heir_key = delays.heir().map(|_| heir_key.unwrap_or_else(|| heir.public_key(0)));
        let device_key = device_key.unwrap_or_else(|| device.public_key(0));
        let keys = SavingsKeys::new(phone.public_key(0), device_key, helper.public_key(0), heir_key).unwrap();
        let policy = SavingsPolicy::with_heir_shape(keys, delays, Network::Regtest, shape).unwrap();
        let (receive, change) = policy.receive_and_change();
        let wallet = Wallet::create(receive.to_string(), change.to_string())
            .network(Network::Regtest)
            .create_wallet_no_persist()
            .unwrap();
        Self { policy, wallet, phone, device, helper, heir, shape }
    }

    /// The paths this wallet has: 2 of 3, plus the heir path with a
    /// beneficiary.
    pub fn paths(&self) -> Vec<Path> {
        if self.policy.has_heir() { vec![Path::TwoOfThree, Path::Heir] } else { vec![Path::TwoOfThree] }
    }

    /// The heir delay. Panics for plain Savings.
    pub fn heir_delay(&self) -> u32 {
        self.delays().heir().expect("a wallet with a beneficiary").into()
    }

    pub fn delays(&self) -> Delays {
        self.policy.delays()
    }

    /// Reads every block the wallet hasn't seen yet.
    pub fn sync(&mut self, node: &Node) {
        let from = self.wallet.latest_checkpoint().height() + 1;
        self.sync_from(node, from);
    }

    /// Jumps the wallet to the node's tip without reading the blocks in
    /// between. Only for after mining blocks that can't hold Savings coins.
    pub fn sync_skipping_empty_blocks(&mut self, node: &Node) {
        self.sync_from(node, node.height());
    }

    fn sync_from(&mut self, node: &Node, start_height: u32) {
        let mut emitter =
            Emitter::new(node.rpc(), self.wallet.latest_checkpoint(), start_height, NO_EXPECTED_MEMPOOL_TXS);
        while let Some(event) = emitter.next_block().expect("read block") {
            let height = event.block_height();
            self.wallet.apply_block_connected_to(&event.block, height, event.connected_to()).expect("apply block");
        }
        // And the mempool, so the wallet sees unconfirmed incoming coins.
        let mempool = emitter.mempool().expect("read mempool");
        self.wallet.apply_unconfirmed_txs(mempool.update);
        self.wallet.apply_evicted_txs(mempool.evicted);
    }

    /// Sends `amount` from the faucet to a new Savings address and mines it.
    /// Returns the height of the block the coin confirmed in.
    pub fn fund(&mut self, node: &Node, amount: Amount) -> u32 {
        let address = self.wallet.reveal_next_address(KeychainKind::External).address;
        node.send_to(&address, amount);
        node.mine(1);
        self.sync(node);
        node.height()
    }

    /// Mines until the coin funded at `funded_at` has exactly `confirmations`
    /// confirmations (the funding block counts as the first), then syncs.
    ///
    /// The node accepts a spend with a relative delay of N blocks once the
    /// coin has N confirmations, because that spend could go in the next
    /// block, N blocks after the coin's.
    pub fn age_to(&mut self, node: &Node, funded_at: u32, confirmations: u32) {
        let target = funded_at + confirmations - 1;
        assert!(node.height() <= target, "coin is already older than {confirmations} confirmations");
        node.mine(target - node.height());
        self.sync_skipping_empty_blocks(node);
    }

    /// Asks the Satkeep library for a PSBT that sends everything in Savings
    /// to `to` through `path`.
    pub fn build(&mut self, path: Path, to: &Address) -> Result<Psbt, satkeep_savings::Error> {
        let delays = self.delays();
        satkeep_savings::spend::build_spend(&mut self.wallet, delays, path, |b| {
            b.drain_wallet().drain_to(to.script_pubkey()).fee_rate(FEE_RATE);
        })
    }

    /// The same PSBT built with BDK directly, skipping Satkeep's delay check,
    /// as an attacker or a buggy wallet could. Only for showing the network
    /// refuses what Satkeep would have refused.
    pub fn build_unchecked(&mut self, path: Path, to: &Address) -> Psbt {
        let csv = path.sequence(self.delays());
        let mut builder = self.wallet.build_tx();
        builder
            .drain_wallet()
            .drain_to(to.script_pubkey())
            .fee_rate(FEE_RATE)
            .set_condition(Condition { csv, timelock: None });
        builder.finish().expect("build PSBT")
    }

    pub fn sign(&self, psbt: &mut Psbt, holders: &[Holder]) {
        for holder in holders {
            self.holder(*holder).sign(psbt).expect("sign");
        }
    }

    /// PHONE's key, for the backup tests that back it up and restore it.
    pub fn phone_key(&self) -> &HolderKey {
        &self.phone
    }

    fn holder(&self, holder: Holder) -> &HolderKey {
        match holder {
            Holder::Phone => &self.phone,
            Holder::Device => &self.device,
            Holder::Helper => &self.helper,
            Holder::Heir => &self.heir,
        }
    }

    /// Finalizes through the Satkeep library, which checks coin ages before
    /// handing over to BDK.
    pub fn finalize(&self, psbt: &Psbt) -> Result<Transaction, satkeep_savings::Error> {
        satkeep_savings::spend::finalize(&self.wallet, psbt)
    }

    /// Lets BDK finalize on its own, with no Satkeep checks. `None` if BDK
    /// refuses. Used only to pin down how BDK behaves.
    pub fn bdk_only_finalize(&self, psbt: &Psbt) -> Option<Transaction> {
        let mut psbt = psbt.clone();
        let next_block = self.wallet.latest_checkpoint().height() + 1;
        let options = SignOptions { assume_height: Some(next_block), ..Default::default() };
        match self.wallet.finalize_psbt(&mut psbt, options) {
            Ok(true) => Some(psbt.extract_tx().expect("finalized PSBT extracts")),
            _ => None,
        }
    }

    /// Builds the spend by hand, sidestepping BDK and miniscript: puts
    /// whatever signatures the PSBT has for `path` into a witness for that
    /// path, missing ones as empty, and lets the network judge it. For
    /// P2WSH, the witness script; for Taproot, `path`'s leaf.
    pub fn forced(&self, psbt: &Psbt, path: Path) -> Transaction {
        if !self.policy.has_heir() {
            assert_eq!(path, Path::TwoOfThree, "plain Savings has only the 2-of-3 path");
            return self.forced_p2wsh(psbt);
        }
        if self.policy.heir_shape() == HeirShape::P2wsh {
            return match path {
                Path::TwoOfThree => self.forced_p2wsh(psbt),
                Path::Heir => self.forced_p2wsh_heir(psbt),
            };
        }
        let mut tx = psbt.unsigned_tx.clone();
        for (i, input) in psbt.inputs.iter().enumerate() {
            let (control, (script, _)) = input
                .tap_scripts
                .iter()
                .find(|(_, (script, _))| self.leaf_of(script) == path)
                .unwrap_or_else(|| panic!("input {i} has no {path:?} leaf"));
            let ms = Miniscript::<XOnlyPublicKey, Tap>::parse(script).unwrap();
            let leaf_hash = TapLeafHash::from_script(script, LeafVersion::TapScript);
            let keys: Vec<XOnlyPublicKey> = ms.iter_pk().collect();
            let mut witness = Witness::new();
            // Script checks keys in order, so the first key's signature goes
            // on top of the stack, i.e. last in the witness.
            for key in keys.iter().rev() {
                match input.tap_script_sigs.get(&(*key, leaf_hash)) {
                    Some(sig) => witness.push(sig.to_vec()),
                    None => witness.push([]),
                }
            }
            witness.push(script.as_bytes());
            witness.push(control.serialize());
            tx.input[i].witness = witness;
        }
        tx
    }

    /// The P2WSH heir path by hand: HEIR's signature (or an empty one), HEIR's
    /// key, three empty items that fail the 2-of-3 check without failing the
    /// script, then the script. HEIR's key is whichever key in the PSBT hashes
    /// to the script's key hash.
    fn forced_p2wsh_heir(&self, psbt: &Psbt) -> Transaction {
        use satkeep_savings::bitcoin::PublicKey;
        use satkeep_savings::bitcoin::hashes::Hash;
        let mut tx = psbt.unsigned_tx.clone();
        for (i, input) in psbt.inputs.iter().enumerate() {
            let script = input.witness_script.as_ref().unwrap_or_else(|| panic!("input {i} has no witness script"));
            let heir_hash = script
                .instructions()
                .filter_map(Result::ok)
                .find_map(|ins| ins.push_bytes().filter(|b| b.len() == 20).map(|b| b.as_bytes().to_vec()))
                .unwrap_or_else(|| panic!("input {i}'s script has no key hash"));
            let heir = input
                .bip32_derivation
                .keys()
                .map(|k| PublicKey::new(*k))
                .find(|k| k.pubkey_hash().as_byte_array()[..] == heir_hash[..])
                .unwrap_or_else(|| panic!("input {i} doesn't list HEIR's key"));
            let mut witness = Witness::new();
            match input.partial_sigs.get(&heir) {
                Some(sig) => witness.push(sig.to_vec()),
                None => witness.push([]),
            }
            witness.push(heir.to_bytes());
            for _ in 0..3 {
                witness.push([]);
            }
            witness.push(script.as_bytes());
            tx.input[i].witness = witness;
        }
        tx
    }

    /// The P2WSH 2-of-3 by hand, for either P2WSH shape: CHECKMULTISIG's
    /// dummy item, the signatures the PSBT has for the multisig keys in the
    /// script's order, empty slots up to two, then the script. With fewer
    /// than two real signatures the multisig fails: in plain Savings that
    /// fails the script, and with a beneficiary it falls through to the heir
    /// check, which then has nothing to check and fails.
    fn forced_p2wsh(&self, psbt: &Psbt) -> Transaction {
        let mut tx = psbt.unsigned_tx.clone();
        for (i, input) in psbt.inputs.iter().enumerate() {
            let script = input.witness_script.as_ref().unwrap_or_else(|| panic!("input {i} has no witness script"));
            let ms = parse_p2wsh(script);
            let mut witness = Witness::new();
            witness.push([]);
            let mut slots = 0;
            // Only the multisig's three keys: in the beneficiary shape HEIR's
            // key appears in the script only as a hash.
            for key in ms.iter_pk().take(3) {
                if let Some(sig) = input.partial_sigs.get(&key) {
                    if slots < 2 {
                        witness.push(sig.to_vec());
                        slots += 1;
                    }
                }
            }
            for _ in slots..2 {
                witness.push([]);
            }
            witness.push(script.as_bytes());
            tx.input[i].witness = witness;
        }
        tx
    }

    /// Which path a finalized spend used: for Taproot, the leaf it revealed;
    /// for P2WSH, read from the witness: 2 of 3 is the empty item, two
    /// signatures and the script (4 items); the heir path is HEIR's signature
    /// and key, three empty items and the script (6 items).
    pub fn path_used(&self, tx: &Transaction) -> Path {
        if self.policy.heir_shape() == HeirShape::P2wsh {
            let witness = &tx.input[0].witness;
            let script = witness.last().expect("a witness");
            let ms = parse_p2wsh(satkeep_savings::bitcoin::Script::from_bytes(script)).to_string();
            if !self.policy.has_heir() {
                assert!(ms.starts_with("multi(2,"), "plain Savings: {ms}");
                assert_eq!(witness.len(), 4);
                return Path::TwoOfThree;
            }
            assert!(ms.starts_with("or_d(multi(2,") && ms.ends_with(&format!("older({})))", self.heir_delay())), "{ms}");
            let items: Vec<&[u8]> = witness.iter().collect();
            return match items.as_slice() {
                [dummy, a, b, _] if dummy.is_empty() && !a.is_empty() && !b.is_empty() => Path::TwoOfThree,
                // The sequence isn't checked here: a BDK pin test uses this to
                // show BDK took the heir path with a sequence that has no delay.
                [sig, key, e1, e2, e3, _] if !sig.is_empty() && key.len() == 33 && [e1, e2, e3].iter().all(|e| e.is_empty()) => {
                    Path::Heir
                }
                _ => panic!("unexpected witness: {} items", items.len()),
            };
        }
        let leaf = tx.input[0].witness.taproot_leaf_script().expect("a script-path spend");
        assert_eq!(leaf.version, LeafVersion::TapScript);
        self.leaf_of(leaf.script)
    }

    fn leaf_of(&self, script: &satkeep_savings::bitcoin::Script) -> Path {
        let ms = Miniscript::<XOnlyPublicKey, Tap>::parse(script).unwrap().to_string();
        if ms.starts_with("multi_a(2,") {
            Path::TwoOfThree
        } else if self.delays().heir().is_some_and(|hd| ms.ends_with(&format!("older({hd}))"))) {
            Path::Heir
        } else {
            panic!("unexpected leaf {ms}")
        }
    }
}

/// Parses a P2WSH Savings witness script. With a beneficiary it holds HEIR's
/// key only as a hash, which miniscript's default parser refuses, since it
/// can't name the key; the extended parser reads it as a raw key hash.
fn parse_p2wsh(script: &satkeep_savings::bitcoin::Script) -> Miniscript<satkeep_savings::bitcoin::PublicKey, Segwitv0> {
    Miniscript::parse_with_ext(script, &satkeep_savings::miniscript::ExtParams::allow_all()).expect("a Savings witness script")
}

/// Runs each named test, a `fn name(shape: HeirShape)`, once per shape of
/// Savings with a beneficiary: as `name::p2wsh` and `name::taproot`.
#[macro_export]
macro_rules! in_both_shapes {
    ($($name:ident),* $(,)?) => {
        $(
            mod $name {
                #[test]
                fn p2wsh() {
                    super::$name(satkeep_savings::HeirShape::P2wsh)
                }
                #[test]
                fn taproot() {
                    super::$name(satkeep_savings::HeirShape::Taproot)
                }
            }
        )*
    };
}
