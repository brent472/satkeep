import CryptoKit
import LocalAuthentication
import XCTest

@testable import SatkeepMobile

/// The phone key's steps, with the real Rust library and stand-ins for the
/// chip, the Keychain and Face ID: every allowed path, and every forbidden
/// one. Keys are fresh in every test, except the published vectors, whose
/// words are BIP39's public "abandon … about". Nothing secret is printed:
/// comparisons of secret bytes use XCTAssertTrue.
final class PhoneKeyTests: XCTestCase {
    private var chip: SoftwareChip!
    private var store: MemoryStore!
    private var approvals: TestApprovals!
    private var engine: PhoneKeyEngine!

    override func setUp() {
        chip = SoftwareChip()
        store = MemoryStore()
        approvals = TestApprovals()
        engine = PhoneKeyEngine(chip: chip, store: store, approvals: approvals)
    }

    private func item() throws -> StoredPhoneKey {
        try XCTUnwrap(StoredPhoneKey.decode(XCTUnwrap(store.items[.phoneKey])))
    }

    private func expectOutcome(
        _ expected: PhoneKeyOutcome, file: StaticString = #filePath, line: UInt = #line,
        _ body: () async throws -> Void
    ) async {
        do {
            try await body()
            XCTFail("no refusal", file: file, line: line)
        } catch {
            XCTAssertEqual(error as? PhoneKeyOutcome, expected, file: file, line: line)
        }
    }

    // MARK: Allowed

    func testCreateMakesACheckedKeyWithOneApproval() async throws {
        XCTAssertEqual(engine.state(), .none)
        let keys = try await engine.create(reason: "the passcode screen's words")
        XCTAssertEqual(engine.state(), .ready)
        XCTAssertEqual(try engine.publicKeys(), keys)
        XCTAssertEqual(keys.fingerprint.count, 8)
        XCTAssertTrue(keys.savingsKey.hasPrefix("[\(keys.fingerprint)/87'/1'/0']tpub"))
        XCTAssertTrue(keys.savingsKey.hasSuffix("/<0;1>/*"))
        // One approval, with the app's words, thrown away after.
        XCTAssertEqual(approvals.contexts.count, 1)
        XCTAssertEqual(approvals.contexts[0].localizedReason, "the passcode screen's words")
        XCTAssertTrue(approvals.contexts[0].invalidated)
        XCTAssertTrue(chip.contexts[0] === approvals.contexts[0])
        // The public keys are written as checked in the same item.
        let stored = try item()
        XCTAssertEqual(stored.checked, stored.made)
    }

    func testTheKeysGoStraightIntoSavingsAddresses() async throws {
        let phone = try await engine.create(reason: "r")
        let other = { () async throws -> String in
            try await PhoneKeyEngine(chip: SoftwareChip(), store: MemoryStore(), approvals: TestApprovals())
                .create(reason: "r").savingsKey
        }
        let addresses = try await savingsAddresses(
            phone: phone.savingsKey, device: other(), helper: other(), heir: nil, heirDelay: nil
        )
        XCTAssertEqual(addresses.receive.count, 20)
    }

    func testACancelledCheckLeavesTheKeyUncheckedAndCreateChecksTheSameOne() async throws {
        approvals.nextError = LAError(.userCancel)
        await expectOutcome(.cancelled) { _ = try await self.engine.create(reason: "r") }
        XCTAssertEqual(engine.state(), .unchecked)
        await expectOutcome(.notReady) { _ = try self.engine.publicKeys() }
        let made = try item().made

        let keys = try await engine.create(reason: "r")
        XCTAssertEqual(keys, PhoneKeyPublicKeys(made), "the same key, checked")
        XCTAssertEqual(chip.keys.count, 1, "no second chip key")
        XCTAssertEqual(engine.state(), .ready)
    }

    func testASetupThatStoppedBeforeTheLockedKeyWasSavedStartsAgain() async throws {
        let orphan = try chip.makeKey()
        try store.write(.chipKey, orphan)
        XCTAssertEqual(engine.state(), .none)
        _ = try await engine.create(reason: "r")
        XCTAssertNotEqual(store.items[.chipKey], orphan)
        XCTAssertEqual(engine.state(), .ready)
    }

    func testUnlockSatkeepAsksOnItsOwnAndDoesntOpenTheKey() async throws {
        _ = try await engine.create(reason: "r")
        let chipUses = chip.contexts.count
        let outcome = await engine.unlockSatkeep(reason: "Unlock words")
        XCTAssertEqual(outcome, .unlocked)
        XCTAssertEqual(chip.contexts.count, chipUses, "the chip's key wasn't used")
        XCTAssertEqual(approvals.contexts.last?.localizedReason, "Unlock words")
        XCTAssertTrue(approvals.contexts.last!.invalidated)
    }

    func testEveryUseGetsItsOwnApproval() async throws {
        // Opening Satkeep, then a check straight after: two approvals, and the
        // chip is never handed the first.
        approvals.nextError = LAError(.userCancel)
        await expectOutcome(.cancelled) { _ = try await self.engine.create(reason: "r") }
        _ = await engine.unlockSatkeep(reason: "u")
        _ = try await engine.create(reason: "r")
        XCTAssertEqual(approvals.contexts.count, 3)
        XCTAssertEqual(Set(approvals.contexts.map(ObjectIdentifier.init)).count, 3)
        XCTAssertFalse(chip.contexts.contains { $0 === approvals.contexts[1] })
        XCTAssertTrue(approvals.contexts.allSatisfy(\.invalidated))
        XCTAssertTrue(approvals.contexts.allSatisfy { $0.touchIDAuthenticationAllowableReuseDuration == 0 })
    }

    // MARK: Forbidden

    func testASecondKeyIsRefused() async throws {
        _ = try await engine.create(reason: "r")
        let before = store.items
        await expectOutcome(.alreadyHasOne) { _ = try await self.engine.create(reason: "r") }
        XCTAssertEqual(store.items, before)
    }

    func testNoPasscodeMakesNothing() async throws {
        approvals.status = .noPasscode
        await expectOutcome(.noPasscode) { _ = try await self.engine.create(reason: "r") }
        XCTAssertTrue(store.items.isEmpty)
        XCTAssertTrue(chip.keys.isEmpty)
    }

    func testAKeyLockedToAnotherChipKeyIsUnusableAndNothingIsDeleted() async throws {
        _ = try await engine.create(reason: "r")
        try store.write(.chipKey, try chip.makeKey())
        let before = store.items
        XCTAssertEqual(engine.state(), .unusable)
        await expectOutcome(.alreadyHasOne) { _ = try await self.engine.create(reason: "r") }
        await expectOutcome(.notReady) { _ = try self.engine.publicKeys() }
        XCTAssertEqual(store.items, before)
    }

    func testAChipThatLostItsKeyIsUnusableAndNothingIsDeleted() async throws {
        _ = try await engine.create(reason: "r")
        let before = store.items
        chip.loseKeys()
        XCTAssertEqual(engine.state(), .unusable)
        await expectOutcome(.alreadyHasOne) { _ = try await self.engine.create(reason: "r") }
        XCTAssertEqual(store.items, before)
    }

    func testStoredItemsThatDontAddUpAreUnusable() async throws {
        _ = try await engine.create(reason: "r")
        let good = try item()
        var otherChecked = good
        otherChecked.checked?.fingerprint = "00000000"
        var otherVersion = good
        otherVersion.version = 2
        for bad in [try otherChecked.encoded(), try otherVersion.encoded(), Data("not json".utf8)] {
            store.items[.phoneKey] = bad
            XCTAssertEqual(engine.state(), .unusable)
        }
    }

    func testAWholeLockedKeyMadeForOtherWordsNeverBecomesReady() async throws {
        // Someone with this chip's public key locks words of their own to it,
        // and swaps it in for an unchecked key, keeping the keys it was made
        // with. The check refuses it, and setup starts again with a new key.
        approvals.nextError = LAError(.userCancel)
        await expectOutcome(.cancelled) { _ = try await self.engine.create(reason: "r") }
        var unchecked = try item()
        let reference = try XCTUnwrap(store.items[.chipKey])
        let theirs = try sealNewPhoneKey(chipKey: XCTUnwrap(chip.publicKey(reference)).x963Representation)
        unchecked.locked = theirs.locked
        try store.write(.phoneKey, unchecked.encoded())

        let keys = try await engine.create(reason: "r")
        XCTAssertNotEqual(keys, PhoneKeyPublicKeys(theirs.info))
        XCTAssertNotEqual(keys, PhoneKeyPublicKeys(unchecked.made), "a new key, not the swapped-out one")
        XCTAssertNotEqual(try item().locked, theirs.locked)
    }

    func testAChipThatRefusesAfterFaceIdIsFailedAndTheKeyStaysUnchecked() async throws {
        chip.nextError = NSError(domain: "CryptoTokenKit", code: -9)
        await expectOutcome(.failed) { _ = try await self.engine.create(reason: "r") }
        XCTAssertEqual(engine.state(), .unchecked)
        XCTAssertTrue(approvals.contexts.allSatisfy(\.invalidated))
    }

    func testTwoCreatesAtOnceMakeOneKey() async throws {
        approvals.holdApprovals = true
        let first = Task { try await self.engine.create(reason: "r") }
        await approvals.waitForAnApproval()
        await expectOutcome(.failed) { _ = try await self.engine.create(reason: "r") }
        approvals.releaseApprovals()
        let keys = try await first.value
        XCTAssertEqual(try engine.publicKeys(), keys)
        XCTAssertEqual(chip.keys.count, 1)
    }

    func testNothingIsWrittenAsCheckedIfTheItemChangedDuringFaceId() async throws {
        approvals.holdApprovals = true
        let first = Task { try await self.engine.create(reason: "r") }
        await approvals.waitForAnApproval()
        engine.forget()
        approvals.releaseApprovals()
        await expectOutcome(.failed) { _ = try await first.value }
        XCTAssertNil(store.items[.phoneKey])
        XCTAssertEqual(engine.state(), .none)
    }

    func testNoWordsIsRefusedBeforeAnything() async throws {
        await expectOutcome(.failed) { _ = try await self.engine.create(reason: "") }
        let unlocked = await engine.unlockSatkeep(reason: "")
        XCTAssertEqual(unlocked, .failed)
        XCTAssertTrue(store.items.isEmpty)
        XCTAssertTrue(approvals.contexts.isEmpty)
    }

    func testOutcomesFromFaceIdAndTheChip() {
        let cases: [(Error, PhoneKeyOutcome)] = [
            (LAError(.userCancel), .cancelled), (LAError(.appCancel), .cancelled),
            (LAError(.systemCancel), .cancelled), (LAError(.userFallback), .cancelled),
            (LAError(.passcodeNotSet), .noPasscode), (LAError(.authenticationFailed), .failed),
            (LAError(.biometryLockout), .failed), (KeychainError(status: errSecIO), .failed),
            (CheckFailed.refused, .failed), (PhoneKeyOutcome.alreadyHasOne, .alreadyHasOne),
        ]
        for (error, expected) in cases {
            XCTAssertEqual(PhoneKeyEngine.outcome(of: error), expected, "\(error)")
        }
    }

    func testForgetDeletesBothItems() async throws {
        _ = try await engine.create(reason: "r")
        engine.forget()
        XCTAssertTrue(store.items.isEmpty)
        XCTAssertEqual(engine.state(), .none)
    }

    func testNothingStoredHoldsTheChipsAnswer() async throws {
        _ = try await engine.create(reason: "r")
        let reference = try XCTUnwrap(store.items[.chipKey])
        let answer = try chip.answer(for: item().locked, reference: reference)
        let hex = answer.map { String(format: "%02x", $0) }.joined()
        for (_, data) in store.items {
            XCTAssertNil(data.range(of: answer), "Z is in a stored item")
            XCTAssertNil(data.range(of: Data(answer.base64EncodedString().utf8)), "Z is in a stored item")
            XCTAssertNil(data.range(of: Data(hex.utf8)), "Z is in a stored item")
        }
        let keys = try engine.publicKeys()
        for text in [keys.fingerprint, keys.savingsKey] {
            XCTAssertFalse(text.contains(hex) || text.contains(answer.base64EncodedString()), "Z is in the public keys")
        }
    }

    // MARK: The published vectors, made again with CryptoKit

    /// docs/phone-key-lock.md's vectors. CryptoKit's P-256, HKDF and
    /// ChaCha20-Poly1305 share no code with the Rust crates.
    func testCryptoKitMakesThePublishedLockExactly() throws {
        let chipKey = try P256.KeyAgreement.PrivateKey(rawRepresentation: hex(Vector.chipSecret))
        let oneTime = try P256.KeyAgreement.PrivateKey(rawRepresentation: hex(Vector.oneTimeSecret))
        XCTAssertEqual(chipKey.publicKey.x963Representation, hex(Vector.chipPublicKey))
        let locked = hex(Vector.lockedKey)
        let q = chipKey.publicKey.compressedRepresentation
        let e = oneTime.publicKey.compressedRepresentation
        XCTAssertEqual(locked[5..<38], q)
        XCTAssertEqual(locked[38..<71], e)

        let shared = try oneTime.sharedSecretFromKeyAgreement(with: chipKey.publicKey)
        XCTAssertTrue(shared.withUnsafeBytes { Data($0) } == hex(Vector.unlock), "Z isn't the spec's")
        let info = Data("satkeep/phone-key/v1/lock".utf8) + e + q
        let lockKey = shared.hkdfDerivedSymmetricKey(using: SHA256.self, salt: Data(), sharedInfo: info, outputByteCount: 32)
        XCTAssertTrue(lockKey.withUnsafeBytes { Data($0) } == hex(Vector.lockKey), "K isn't the spec's")

        let header = locked.prefix(locked.count - 44)
        let nonce = locked[header.count..<header.count + 12]
        XCTAssertEqual(nonce, hex(Vector.nonce))
        let sealed = try ChaChaPoly.seal(
            Data(count: 16), using: lockKey, nonce: ChaChaPoly.Nonce(data: nonce), authenticating: header
        )
        XCTAssertTrue(sealed.ciphertext + sealed.tag == locked.suffix(32), "the sealed bytes aren't the spec's")
    }

    func testTheLibraryOpensThePublishedKeyWithCryptoKitsAnswer() throws {
        let chipKey = try P256.KeyAgreement.PrivateKey(rawRepresentation: hex(Vector.chipSecret))
        let locked = hex(Vector.lockedKey)
        let header = try lockedKeyHeader(locked: locked)
        let shared = try chipKey.sharedSecretFromKeyAgreement(
            with: P256.KeyAgreement.PublicKey(compressedRepresentation: header.oneTimeKey)
        )
        let expected = PhoneKeyInfo(fingerprint: "73c5da0a", savingsKey: Vector.savingsKey)
        let keys = try shared.withUnsafeBytes { try checkPhoneKey(locked: locked, unlock: Data($0), expected: expected) }
        XCTAssertEqual(keys, expected)
    }
}

/// From docs/phone-key-lock.md. Public, and never hold funds.
private enum Vector {
    static let chipSecret = "707172737475767778797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f"
    static let oneTimeSecret = "909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf"
    static let nonce = "c0c1c2c3c4c5c6c7c8c9cacb"
    static let chipPublicKey =
        "04544bffd77cb94e5707541feed75dea06e44a57751ce22d5a7a5a7af8cc2fefe7"
        + "fc57c0024b03db164fe15e26b611b3fa74536561b6924c0660cc30dab7835c70"
    static let unlock = "df34e088e7468038458e692af522658cef7d8b85818de34a6eeb5791235f4052"
    static let lockKey = "c3e2a7457232b13bd7646aa717ea81cc0e12ad2ce2c056cc0c709485fd20318c"
    static let savingsKey =
        "[73c5da0a/87'/1'/0']tpubDCChhoz5Qdrkn7Z7KXawq6Ad6r3A4MUkCoVTqeWxfTkA6bHNJ3CHUEtALQdkNeixNz4446PcAmw4WKcj3mV2vb29H7sg9EPzbyCU1y2merw/<0;1>/*"
    static let lockedKey = [
        "534b504b0102544bffd77cb94e5707541feed75dea06e44a57751ce22d5a7a5a",
        "7af8cc2fefe703cff1393b518538ef4ce47235c606ebdf7c38765ceb662d2204",
        "3774783dc7147173c5da0a8b5b37336335646130612f3837272f31272f30275d",
        "7470756244434368686f7a355164726b6e375a374b5861777136416436723341",
        "344d556b436f56547165577866546b413662484e4a334348554574414c51646b",
        "4e6569784e7a343434365063416d7734574b636a336d56327662323948377367",
        "3945507a627943553179326d6572772f3c303b313e2f2ac0c1c2c3c4c5c6c7c8",
        "c9cacb2149e9ed609214913e88a3423a3ac160c06e5ce8cfc4c0bd182d10a3e0",
        "5e3dbb",
    ].joined()
}

private func hex(_ text: String) -> Data {
    var data = Data()
    var index = text.startIndex
    while index < text.endIndex {
        let next = text.index(index, offsetBy: 2)
        data.append(UInt8(text[index..<next], radix: 16)!)
        index = next
    }
    return data
}
