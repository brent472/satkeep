import XCTest

@testable import SatkeepMobile

/// The check the app's test screen runs, against the real library; then the
/// same check against wrong libraries and wrong files, each of which must fail.
final class SavingsRulesCheckTests: XCTestCase {
    private var reference: Reference!

    override func setUpWithError() throws {
        reference = try .bundled()
    }

    private func check(_ reference: Reference? = nil, _ library: Library = .real) throws -> SavingsRulesCheck {
        try checkSavingsRules(against: reference ?? self.reference, library: library)
    }

    /// The real library, with its answers changed.
    private func library(_ change: @escaping (inout SavingsAddresses) -> Void) -> Library {
        Library(
            info: libraryInfo,
            addresses: {
                var given = try Library.real.addresses($0)
                change(&given)
                return given
            }
        )
    }

    private func refusing(_ refusal: Refusal) -> Library {
        Library(info: libraryInfo, addresses: { _ in throw refusal })
    }

    func testTheRealLibraryPasses() throws {
        let result = try checkSavingsRules()
        XCTAssertEqual(result.descriptorsMatched, 6)
        XCTAssertEqual(result.addressesMatched, 240)
        XCTAssertEqual(
            result.refusals.map(\.refusal),
            ["MainnetKey", "SameKey", "HeirAndDelayMismatch", "HeirAndDelayMismatch", "HeirDelayTooShort"]
        )
        XCTAssertEqual(result.refusals.map(\.heirDelay), [nil, nil, nil, 61_320, 26_279])
        XCTAssertTrue(result.refusals.allSatisfy(\.refusedForThatReason))
        XCTAssertTrue(result.changedAddressCaught)
        XCTAssertEqual(result.firstPlain, reference.wallets[0].receive[0])
        XCTAssertEqual(result.firstWithHeir, reference.wallets[1].receive[0])
        XCTAssertTrue(result.passed)
    }

    func testItGivesTheLibrarysVersionAndCommit() throws {
        let result = try checkSavingsRules()
        XCTAssertEqual(result.version, "0.2.0")
        // build.sh always says which commit.
        XCTAssertNotNil(result.commit.range(of: "^[0-9a-f]{40}$", options: .regularExpression))
    }

    func testOneWrongAddressOrDescriptorFails() throws {
        var file = reference!
        file.wallets[5].change[19] = file.wallets[4].change[19]
        XCTAssertEqual(try check(file).addressesMatched, 239)
        XCTAssertFalse(try check(file).passed)

        file = reference
        file.wallets[3].descriptor = file.wallets[1].descriptor
        XCTAssertEqual(try check(file).descriptorsMatched, 5)
        XCTAssertFalse(try check(file).passed)
    }

    func testAddressesInAnotherOrderFail() throws {
        let result = try check(nil, library { $0.receive.swapAt(0, 1) })
        XCTAssertEqual(result.addressesMatched, 240 - 12)
        XCTAssertFalse(result.passed)
    }

    func testReceiveAndChangeSwappedFails() throws {
        let result = try check(nil, library { ($0.receive, $0.change) = ($0.change, $0.receive) })
        XCTAssertEqual(result.addressesMatched, 0)
        XCTAssertFalse(result.passed)
    }

    func testAMissingOrExtraAddressFails() throws {
        XCTAssertFalse(try check(nil, library { $0.receive.removeLast() }).passed)
        XCTAssertFalse(try check(nil, library { $0.change.append($0.receive[0]) }).passed)
    }

    func testALibraryThatRefusesEverythingFails() throws {
        for refusal in [Refusal.Other, .HeirDelayTooShort, .MainnetKey(key: .phone)] {
            let result = try check(nil, refusing(refusal))
            XCTAssertEqual(result.addressesMatched, 0)
            XCTAssertFalse(result.passed)
        }
    }

    func testALibraryThatRefusesNothingFails() throws {
        let plain = reference.wallets[0].keys
        let library = Library(
            info: libraryInfo,
            addresses: { keys in
                do { return try Library.real.addresses(keys) } catch { return try Library.real.addresses(plain) }
            }
        )
        let result = try check(nil, library)
        XCTAssertEqual(result.addressesMatched, 240)
        XCTAssertFalse(result.refusals.contains(where: \.refusedForThatReason))
        XCTAssertFalse(result.passed)
    }

    func testARefusalForTheWrongReasonOrKeyFails() throws {
        for wrong in [Refusal.Other, .MainnetKey(key: .device), .SameKey(first: .device, second: .phone)] {
            let library = Library(
                info: libraryInfo,
                addresses: { keys in
                    do { return try Library.real.addresses(keys) } catch { throw wrong }
                }
            )
            let result = try check(nil, library)
            XCTAssertEqual(result.addressesMatched, 240)
            XCTAssertFalse(result.passed)
        }
    }

    func testAFileWithSomethingMissingFails() throws {
        var file = reference!
        file.refused.removeLast()
        XCTAssertFalse(try check(file).passed)

        file = reference
        file.refused = []
        XCTAssertFalse(try check(file).passed)

        file = reference
        file.wallets[5] = file.wallets[3]
        XCTAssertEqual(try check(file).addressesMatched, 200)
        XCTAssertFalse(try check(file).passed)

        file = reference
        file.wallets = []
        XCTAssertFalse(try check(file).passed)
    }

    func testAnUnreadableFileIsAnErrorNotAPass() {
        for text in ["", "{}", "not JSON"] {
            XCTAssertThrowsError(try Reference.read(Data(text.utf8))) {
                XCTAssertEqual($0 as? SavingsRulesCheckError, .referenceFileUnreadable)
            }
        }
    }

    /// The file this package holds has public keys only.
    func testTheReferenceFileHasNoPrivateKey() throws {
        let url = try XCTUnwrap(Bundle.module.url(forResource: "savings-addresses", withExtension: "json"))
        let text = try String(contentsOf: url, encoding: .utf8)
        // A whole extended private key: "prv" alone turns up in addresses.
        let privateKey = "[a-zA-Z]prv[1-9A-HJ-NP-Za-km-z]{100}"
        XCTAssertNil(text.range(of: privateKey, options: .regularExpression))
        XCTAssertFalse(text.contains("abandon"))

        // The pattern finds one. This isn't a real key.
        let made = text.replacingOccurrences(of: "]tpub", with: "]tprv")
        XCTAssertNotNil(made.range(of: privateKey, options: .regularExpression))
    }
}
