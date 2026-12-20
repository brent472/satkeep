import Foundation

/// What `checkSavingsRules` found.
public struct SavingsRulesCheck: Equatable, Sendable {
    /// One setup that must be refused.
    public struct Refused: Equatable, Sendable {
        /// The refusal it must get, like `MainnetKey`.
        public let refusal: String
        /// The keys the refusal must name, like `phone`.
        public let about: [String]
        /// The heir delay asked for, in blocks, if any.
        public let heirDelay: UInt16?
        /// Whether it was refused for exactly that reason.
        public let refusedForThatReason: Bool
    }

    /// The library's version.
    public let version: String
    /// The commit the library was built from.
    public let commit: String
    /// How many descriptors are exactly the reference file's. Must be 6.
    public let descriptorsMatched: Int
    /// How many addresses are exactly the reference file's, in their place.
    /// Must be 240.
    public let addressesMatched: Int
    /// Every setup that must be refused.
    public let refusals: [Refused]
    /// Whether a copy of the file with one address changed failed to match,
    /// as it must: a check that can't fail proves nothing.
    public let changedAddressCaught: Bool
    /// The first plain Savings address the library gave.
    public let firstPlain: String
    /// The first address it gave for Savings with a beneficiary.
    public let firstWithHeir: String
    /// True only if everything above is right.
    public let passed: Bool
}

/// Why the check couldn't run. That's a failed check, never a pass.
public enum SavingsRulesCheckError: Error, Equatable {
    case referenceFileMissing
    case referenceFileUnreadable
}

/// Checks that this build of the library follows the same Savings rules as
/// satkeep-savings: every descriptor and address in the reference file, and
/// every setup that must be refused. Uses public test keys only.
public func checkSavingsRules() throws -> SavingsRulesCheck {
    try checkSavingsRules(against: .bundled(), library: .real)
}

/// The library's two calls, so the tests can put a wrong one in their place.
struct Library {
    var info: () -> LibraryInfo
    var addresses: (Reference.Keys) throws -> SavingsAddresses

    static let real = Library(
        info: libraryInfo,
        addresses: {
            try savingsAddresses(
                phone: $0.phone, device: $0.device, helper: $0.helper, heir: $0.heir, heirDelay: $0.heirDelay
            )
        }
    )
}

/// The setups the file must list as refused, so that a file with some missing
/// can't pass.
private let mustBeRefused = [
    "MainnetKey phone", "SameKey phone device", "HeirAndDelayMismatch", "HeirAndDelayMismatch", "HeirDelayTooShort",
]

func checkSavingsRules(against reference: Reference, library: Library) throws -> SavingsRulesCheck {
    let info = library.info()
    let given = reference.wallets.map { try? library.addresses($0.keys) }
    let (descriptors, addresses) = matches(reference.wallets, given)

    let refusals = reference.refused.map { setup in
        SavingsRulesCheck.Refused(
            refusal: setup.refusal,
            about: setup.about,
            heirDelay: setup.keys.heirDelay,
            refusedForThatReason: refusal(of: setup.keys, by: library) == [setup.refusal] + setup.about
        )
    }
    let expected = refusals.map { ([$0.refusal] + $0.about).joined(separator: " ") }

    // The same comparison, with one address swapped for another wallet's.
    var changed = reference.wallets
    var changedAddressCaught = false
    if changed.count > 1, !changed[0].receive.isEmpty, let other = changed[1].receive.first {
        changed[0].receive[0] = other
        changedAddressCaught = matches(changed, given).addresses == addresses - 1
    }

    func first(_ shape: String) -> String {
        zip(reference.wallets, given).first { $0.0.shape == shape }?.1?.receive.first ?? ""
    }

    return SavingsRulesCheck(
        version: info.version,
        commit: info.commit,
        descriptorsMatched: descriptors,
        addressesMatched: addresses,
        refusals: refusals,
        changedAddressCaught: changedAddressCaught,
        firstPlain: first("plain"),
        firstWithHeir: first("with_heir"),
        passed: reference.network == "signet"
            && reference.wallets.count == 6 && descriptors == 6 && addresses == 240
            && expected.sorted() == mustBeRefused.sorted() && refusals.allSatisfy(\.refusedForThatReason)
            && changedAddressCaught
    )
}

/// How many different descriptors, and different addresses, the library gave
/// exactly as listed and in the same place. Counting different ones means a
/// file that repeats a wallet can't reach the full count.
private func matches(
    _ wallets: [Reference.Wallet], _ given: [SavingsAddresses?]
) -> (descriptors: Int, addresses: Int) {
    var descriptors = Set<String>()
    var addresses = Set<String>()
    for case let (wallet, given?) in zip(wallets, given) {
        if wallet.descriptor == given.descriptor { descriptors.insert(given.descriptor) }
        for (listed, given) in [(wallet.receive, given.receive), (wallet.change, given.change)] {
            // A list of another length doesn't match, even where it overlaps.
            guard listed.count == given.count else { continue }
            for (a, b) in zip(listed, given) where a == b { addresses.insert(a) }
        }
    }
    return (descriptors.count, addresses.count)
}

/// The refusal's name and the keys it names, in the file's words. Empty if it
/// wasn't refused, or the library failed in some other way.
private func refusal(of keys: Reference.Keys, by library: Library) -> [String] {
    do {
        _ = try library.addresses(keys)
        return []
    } catch let refusal as Refusal {
        switch refusal {
        case let .KeyNotReadable(key): return ["KeyNotReadable", name(key)]
        case let .KeyShape(key): return ["KeyShape", name(key)]
        case let .MainnetKey(key): return ["MainnetKey", name(key)]
        case let .SameKey(first, second): return ["SameKey", name(first), name(second)]
        case .HeirAndDelayMismatch: return ["HeirAndDelayMismatch"]
        case .HeirDelayZero: return ["HeirDelayZero"]
        case .HeirDelayTooShort: return ["HeirDelayTooShort"]
        case .Other: return ["Other"]
        }
    } catch {
        return []
    }
}

private func name(_ key: SavingsKey) -> String {
    switch key {
    case .phone: return "phone"
    case .device: return "device"
    case .helper: return "helper"
    case .heir: return "heir"
    }
}
