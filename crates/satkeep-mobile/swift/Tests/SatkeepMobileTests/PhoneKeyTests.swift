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

    private func expectState(_ expected: PhoneKeyState, file: StaticString = #filePath, line: UInt = #line) async {
        let state = await engine.state()
        XCTAssertEqual(state, expected, file: file, line: line)
    }

    /// `cantTell`, with nothing given out, made, changed, deleted or asked.
    private func expectCantTell(_ what: String, file: StaticString = #filePath, line: UInt = #line) async {
        let (items, writes) = (store.items, store.writes)
        let (chipKeys, asked) = (chip.keys.count, approvals.contexts.count)
        await expectState(.cantTell, file: file, line: line)
        await expectOutcome(.notReady, file: file, line: line) { _ = try await self.engine.publicKeys() }
        await expectOutcome(.failed, file: file, line: line) { _ = try await self.engine.create(reason: "r") }
        XCTAssertEqual(store.items, items, what, file: file, line: line)
        XCTAssertEqual(store.writes, writes, what, file: file, line: line)
        XCTAssertEqual(chip.keys.count, chipKeys, what, file: file, line: line)
        XCTAssertEqual(approvals.contexts.count, asked, what, file: file, line: line)
    }

    /// What `checkAgain` gives, with nothing written, deleted or made, and
    /// Face ID asked `asked` times.
    private func expectCheckAgain(
        _ expected: CheckAgainOutcome, asked: Int, _ what: String = "", file: StaticString = #filePath,
        line: UInt = #line
    ) async {
        let (items, writes, deletes) = (store.items, store.writes, store.deletes)
        let (chipKeys, before) = (chip.keys.count, approvals.contexts.count)
        let outcome = await engine.checkAgain(reason: "check words")
        XCTAssertEqual(outcome, expected, what, file: file, line: line)
        XCTAssertTrue(store.items == items, "the items changed. \(what)", file: file, line: line)
        XCTAssertEqual(store.writes, writes, what, file: file, line: line)
        XCTAssertEqual(store.deletes, deletes, what, file: file, line: line)
        XCTAssertEqual(chip.keys.count, chipKeys, what, file: file, line: line)
        XCTAssertEqual(approvals.contexts.count - before, asked, what, file: file, line: line)
        XCTAssertTrue(approvals.contexts.allSatisfy(\.invalidated), what, file: file, line: line)
    }

    /// `text` with its last letter or digit before `end` changed.
    private func changed(_ text: String, before end: String) throws -> String {
        let found = try XCTUnwrap(text.range(of: end, options: .backwards))
        let index = text.index(before: found.lowerBound)
        return text.replacingCharacters(in: index...index, with: text[index] == "2" ? "3" : "2")
    }

    /// Runs `body` with nothing stored, then an unchecked key, then a ready
    /// one, and checks each is still there after.
    private func inEveryState(_ body: () async throws -> Void) async throws {
        await expectState(.none)
        try await body()
        await expectState(.none)
        approvals.nextError = LAError(.userCancel)
        await expectOutcome(.cancelled) { _ = try await self.engine.create(reason: "r") }
        await expectState(.unchecked)
        try await body()
        await expectState(.unchecked)
        let keys = try await engine.create(reason: "r")
        try await body()
        await expectState(.ready)
        let after = try await engine.publicKeys()
        XCTAssertEqual(after, keys)
    }

    /// An unchecked key whose locked key was swapped for one made for other
    /// words, so its check refuses it after the chip answers.
    private func storeAKeyItsCheckRefuses() async throws {
        approvals.nextError = LAError(.userCancel)
        await expectOutcome(.cancelled) { _ = try await self.engine.create(reason: "r") }
        var unchecked = try item()
        let reference = try XCTUnwrap(store.items[.chipKey])
        unchecked.locked = try sealNewPhoneKey(chipKey: XCTUnwrap(chip.publicKey(reference)).x963Representation).locked
        try store.write(.phoneKey, unchecked.encoded())
    }

    // MARK: Allowed

    func testCreateMakesACheckedKeyWithOneApproval() async throws {
        await expectState(.none)
        let keys = try await engine.create(reason: "the passcode screen's words")
        await expectState(.ready)
        let publicKeys = try await engine.publicKeys()
        XCTAssertEqual(publicKeys, keys)
        XCTAssertEqual(keys.fingerprint.count, 8)
        XCTAssertTrue(keys.savingsKey.hasPrefix("[\(keys.fingerprint)/87'/1'/0']tpub"))
        XCTAssertTrue(keys.savingsKey.hasSuffix("/<0;1>/*"))
        // One approval, with the app's words, thrown away after.
        XCTAssertEqual(approvals.contexts.count, 1)
        XCTAssertEqual(approvals.reasons, ["the passcode screen's words"])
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
        await expectState(.unchecked)
        await expectOutcome(.notReady) { _ = try await self.engine.publicKeys() }
        let made = try item().made

        let keys = try await engine.create(reason: "r")
        XCTAssertEqual(keys, PhoneKeyPublicKeys(made), "the same key, checked")
        XCTAssertEqual(chip.keys.count, 1, "no second chip key")
        await expectState(.ready)
    }

    func testASetupThatStoppedBeforeTheLockedKeyWasSavedStartsAgain() async throws {
        let orphan = try chip.makeKey()
        try store.write(.chipKey, orphan)
        await expectState(.none)
        _ = try await engine.create(reason: "r")
        XCTAssertNotEqual(store.items[.chipKey], orphan)
        await expectState(.ready)
    }

    func testUnlockSatkeepAsksOnItsOwnAndDoesntOpenTheKey() async throws {
        _ = try await engine.create(reason: "r")
        let chipUses = chip.contexts.count
        let outcome = await engine.unlockSatkeep(reason: "Unlock words")
        XCTAssertEqual(outcome, .unlocked)
        XCTAssertEqual(chip.contexts.count, chipUses, "the chip's key wasn't used")
        XCTAssertEqual(approvals.reasons.last, "Unlock words")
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
        await expectState(.unusable)
        await expectOutcome(.alreadyHasOne) { _ = try await self.engine.create(reason: "r") }
        await expectOutcome(.notReady) { _ = try await self.engine.publicKeys() }
        XCTAssertEqual(store.items, before)
    }

    func testAChipThatLostItsKeyIsUnusableAndNothingIsDeleted() async throws {
        _ = try await engine.create(reason: "r")
        let before = store.items
        chip.loseKeys()
        await expectState(.unusable)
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
            await expectState(.unusable)
        }
    }

    // MARK: Can't tell right now

    func testAKeychainErrorOnEitherItemIsCantTellAndChangesNothing() async throws {
        try await inEveryState {
            for item in StoredItem.allCases {
                for status in [errSecInteractionNotAllowed, errSecNotAvailable, errSecMissingEntitlement, errSecDecode] {
                    self.store.readErrors = [item: KeychainError(status: status)]
                    await self.expectCantTell("\(item) \(status)")
                }
            }
            self.store.readErrors = [:]
        }
    }

    func testALockedPhoneIsCantTellAndChangesNothing() async throws {
        try await inEveryState {
            self.store.available = false
            await self.expectCantTell("locked")
            self.store.available = true
            // Locks between the first question and the last.
            self.store.nextAvailable = [true, false]
            await self.expectState(.cantTell)
        }
        // Its chip gives nothing while it's locked: not "can't be opened".
        chip.loseKeys()
        store.available = false
        await expectCantTell("locked, with no answer from the chip")
        store.available = true
        await expectState(.unusable)
    }

    func testARefusalWhileThePhoneIsLockedDeletesNothing() async throws {
        try await storeAKeyItsCheckRefuses()
        let before = store.items

        // The phone locks while Face ID is asked.
        approvals.holdApprovals = true
        let create = Task { try await self.engine.create(reason: "r") }
        await approvals.waitForAnApproval()
        store.available = false
        approvals.releaseApprovals()
        await expectOutcome(.failed) { _ = try await create.value }
        XCTAssertEqual(store.items, before)
        store.available = true
        await expectState(.unchecked)
    }

    func testAChipThatFailsOnceDeletesNothing() async throws {
        approvals.nextError = LAError(.userCancel)
        await expectOutcome(.cancelled) { _ = try await self.engine.create(reason: "r") }
        let made = try item().made
        let before = store.items
        // It answers when the state is read, then not at the check.
        chip.nextAnswers = [true, false]
        await expectOutcome(.failed) { _ = try await self.engine.create(reason: "r") }
        XCTAssertTrue(chip.nextAnswers.isEmpty)
        XCTAssertEqual(store.items, before)
        let keys = try await engine.create(reason: "r")
        XCTAssertEqual(keys, PhoneKeyPublicKeys(made), "the same key, checked")
    }

    func testAStateReadWhileTheItemsChangeIsNotUnusable() async throws {
        _ = try await engine.create(reason: "r")
        let ready = store.items
        // Another chip key, or none, comes between the two reads.
        let otherChipKey = try chip.makeKey()
        for change: [StoredItem: Data] in [[:], [.chipKey: otherChipKey]] {
            store.items = ready
            store.afterNextRead = { self.store.items = change }
            await expectState(.cantTell)
            await expectState(.none)
        }
    }

    func testAFailedDeleteDeletesNothing() async throws {
        try await storeAKeyItsCheckRefuses()
        let before = store.items
        store.deleteErrors = [.phoneKey: KeychainError(status: errSecInteractionNotAllowed)]
        await expectOutcome(.failed) { _ = try await self.engine.create(reason: "r") }
        XCTAssertThrowsError(try engine.forget())
        XCTAssertEqual(store.items, before)
        await expectState(.unchecked)
        store.deleteErrors = [:]
        _ = try await engine.create(reason: "r")
        await expectState(.ready)
    }

    func testOnlyItemNotFoundReadsAsNothingStored() throws {
        XCTAssertNil(try KeychainStore.found(errSecItemNotFound, nil))
        XCTAssertEqual(try KeychainStore.found(errSecSuccess, Data([1])), Data([1]))
        XCTAssertThrowsError(try KeychainStore.found(errSecSuccess, nil))
        for status in [
            errSecInteractionNotAllowed, errSecNotAvailable, errSecMissingEntitlement, errSecAuthFailed, errSecDecode,
            errSecIO, errSecParam, errSecUserCanceled,
        ] {
            XCTAssertThrowsError(try KeychainStore.found(status, nil), "\(status)")
        }
    }

    // MARK: Swapped, refused and interrupted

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
        await expectState(.unchecked)
        XCTAssertTrue(approvals.contexts.allSatisfy(\.invalidated))
    }

    func testTwoCreatesAtOnceMakeOneKey() async throws {
        approvals.holdApprovals = true
        let first = Task { try await self.engine.create(reason: "r") }
        await approvals.waitForAnApproval()
        await expectOutcome(.failed) { _ = try await self.engine.create(reason: "r") }
        approvals.releaseApprovals()
        let keys = try await first.value
        let stored = try await engine.publicKeys()
        XCTAssertEqual(stored, keys)
        XCTAssertEqual(chip.keys.count, 1)
    }

    func testNothingIsWrittenAsCheckedIfTheItemChangedDuringFaceId() async throws {
        approvals.holdApprovals = true
        let first = Task { try await self.engine.create(reason: "r") }
        await approvals.waitForAnApproval()
        try engine.forget()
        approvals.releaseApprovals()
        await expectOutcome(.failed) { _ = try await first.value }
        XCTAssertNil(store.items[.phoneKey])
        await expectState(.none)
    }

    func testAKeyForgottenAtTheLastStepIsntPutBack() async throws {
        store.beforeNextReplace = { self.store.items = [:] }
        await expectOutcome(.failed) { _ = try await self.engine.create(reason: "r") }
        XCTAssertNil(store.beforeNextReplace)
        XCTAssertTrue(store.items.isEmpty)
        await expectState(.none)
    }

    func testNoWordsIsRefusedBeforeAnything() async throws {
        await expectOutcome(.failed) { _ = try await self.engine.create(reason: "") }
        let unlocked = await engine.unlockSatkeep(reason: "")
        XCTAssertEqual(unlocked, .failed)
        XCTAssertTrue(store.items.isEmpty)
        XCTAssertTrue(approvals.contexts.isEmpty)
        // Checking again, on a ready key.
        _ = try await engine.create(reason: "r")
        let checked = await engine.checkAgain(reason: "")
        XCTAssertEqual(checked, .failed)
        XCTAssertEqual(approvals.contexts.count, 1)
    }

    func testOutcomesFromFaceIdAndTheChip() {
        let cases: [(Error, PhoneKeyOutcome)] = [
            (LAError(.userCancel), .cancelled), (LAError(.appCancel), .cancelled),
            (LAError(.systemCancel), .cancelled), (LAError(.userFallback), .cancelled),
            (LAError(.passcodeNotSet), .noPasscode), (LAError(.authenticationFailed), .failed),
            (LAError(.biometryLockout), .failed), (KeychainError(status: errSecIO), .failed),
            (CheckFailed.refused, .failed), (CheckFailed.notThisChips, .failed), (PhoneKeyOutcome.alreadyHasOne, .alreadyHasOne),
            // To `create`, the chip refusing is the error inside, as before.
            (ChipRefused(error: LAError(.userCancel)), .cancelled),
            (ChipRefused(error: NSError(domain: "CryptoTokenKit", code: -9)), .failed),
        ]
        for (error, expected) in cases {
            XCTAssertEqual(PhoneKeyEngine.outcome(of: error), expected, "\(error)")
        }
    }

    func testForgetDeletesBothItems() async throws {
        _ = try await engine.create(reason: "r")
        try engine.forget()
        XCTAssertTrue(store.items.isEmpty)
        await expectState(.none)
    }

    func testNothingStoredHoldsTheChipsAnswer() async throws {
        _ = try await engine.create(reason: "r")
        let reference = try XCTUnwrap(store.items[.chipKey])
        let answer = try chip.answer(for: item().locked, reference: reference)
        let hex = answer.map { String(format: "%02x", $0) }.joined()
        // Z as text, whole and as each of its four numbers.
        var texts = [answer.base64EncodedString(), hex]
        for part in 0..<4 {
            let digits = String(hex.dropFirst(part * 16).prefix(16))
            texts += try [digits, String(XCTUnwrap(UInt64(digits, radix: 16)))]
        }
        XCTAssertEqual(texts.count, 10)
        for (_, data) in store.items {
            XCTAssertNil(data.range(of: answer), "Z is in a stored item")
            for text in texts {
                XCTAssertNil(data.range(of: Data(text.utf8)), "Z is in a stored item")
            }
        }
        let keys = try await engine.publicKeys()
        for text in [keys.fingerprint, keys.savingsKey] {
            XCTAssertFalse(texts.contains { text.contains($0) }, "Z is in the public keys")
        }
    }

    // MARK: Checking a ready key again

    func testCheckAgainOpensAReadyKeyWithItsOwnApproval() async throws {
        let keys = try await engine.create(reason: "r")
        await expectCheckAgain(.opened, asked: 1)
        XCTAssertEqual(approvals.reasons, ["r", "check words"])
        XCTAssertTrue(chip.contexts.last === approvals.contexts.last)
        // A second check asks again, and the chip never gets a used approval.
        await expectCheckAgain(.opened, asked: 1)
        XCTAssertEqual(Set(approvals.contexts.map(ObjectIdentifier.init)).count, 3)
        XCTAssertEqual(chip.contexts.count, 3)
        XCTAssertTrue(approvals.contexts.allSatisfy { $0.touchIDAuthenticationAllowableReuseDuration == 0 })
        await expectState(.ready)
        let after = try await engine.publicKeys()
        XCTAssertEqual(after, keys)
    }

    func testCheckAgainGivesFaceIdsOwnOutcomes() async throws {
        _ = try await engine.create(reason: "r")
        let chipUses = chip.contexts.count
        let cases: [(LAError.Code, CheckAgainOutcome)] = [
            (.userCancel, .cancelled), (.systemCancel, .cancelled), (.passcodeNotSet, .noPasscode),
            (.authenticationFailed, .failed), (.biometryLockout, .failed),
        ]
        for (code, expected) in cases {
            approvals.nextError = LAError(code)
            await expectCheckAgain(expected, asked: 1, "\(code.rawValue)")
        }
        XCTAssertEqual(chip.contexts.count, chipUses, "the chip was asked without an approval")
        await expectCheckAgain(.opened, asked: 1)
    }

    func testCheckAgainAsksNothingUnlessTheKeyIsReady() async throws {
        await expectCheckAgain(.notReady, asked: 0, "none")
        approvals.nextError = LAError(.userCancel)
        await expectOutcome(.cancelled) { _ = try await self.engine.create(reason: "r") }
        await expectState(.unchecked)
        await expectCheckAgain(.notReady, asked: 0, "unchecked")
        _ = try await engine.create(reason: "r")

        // Can't tell: a locked phone, or an error on either item.
        store.available = false
        await expectCheckAgain(.notReady, asked: 0, "locked")
        store.available = true
        store.nextAvailable = [true, false]
        await expectCheckAgain(.notReady, asked: 0, "locks while it's read")
        for item in StoredItem.allCases {
            store.readErrors = [item: KeychainError(status: errSecInteractionNotAllowed)]
            await expectCheckAgain(.notReady, asked: 0, "an error on \(item)")
        }
        store.readErrors = [:]
        // Ready when the state is read, then the chip gives no public key.
        chip.nextAnswers = [true, false]
        await expectCheckAgain(.notReady, asked: 0, "the chip gives nothing before Face ID")
        XCTAssertTrue(chip.nextAnswers.isEmpty)
        await expectCheckAgain(.opened, asked: 1)

        // Can't be opened: items that don't add up, another chip key, or none.
        let ready = store.items
        store.items[.phoneKey] = Data("not json".utf8)
        await expectCheckAgain(.notReady, asked: 0, "not a phone key item")
        store.items = ready
        store.items[.chipKey] = try chip.makeKey()
        await expectState(.unusable)
        await expectCheckAgain(.notReady, asked: 0, "another chip key")
        store.items = ready
        chip.loseKeys()
        await expectState(.unusable)
        await expectCheckAgain(.notReady, asked: 0, "the chip lost its key")
        await expectState(.unusable)
    }

    func testCheckAgainSaysWhenTheChipRefusesAfterTheApproval() async throws {
        _ = try await engine.create(reason: "r")
        // Whatever error the chip gives, it isn't the owner's cancel.
        let errors: [Error] = [
            NSError(domain: "CryptoTokenKit", code: -9), LAError(.userCancel), LAError(.passcodeNotSet),
            PhoneKeyOutcome.failed,
        ]
        for error in errors {
            chip.nextError = error
            await expectCheckAgain(.chipRefused, asked: 1, "\(error)")
        }
        await expectState(.ready)

        // The chip's key goes while Face ID is asked.
        let (items, writes, deletes) = (store.items, store.writes, store.deletes)
        approvals.holdApprovals = true
        let check = Task { await self.engine.checkAgain(reason: "r") }
        await approvals.waitForAnApproval()
        chip.loseKeys()
        approvals.releaseApprovals()
        let outcome = await check.value
        XCTAssertEqual(outcome, .chipRefused)
        XCTAssertTrue(store.items == items)
        XCTAssertEqual(store.writes, writes)
        XCTAssertEqual(store.deletes, deletes)
        await expectState(.unusable)
    }

    func testCheckAgainDoesntOpenWithAnotherChipsAnswer() async throws {
        _ = try await engine.create(reason: "r")
        chip.otherKey = P256.KeyAgreement.PrivateKey()
        await expectCheckAgain(.didNotOpen, asked: 1)
        chip.otherKey = nil
        await expectCheckAgain(.opened, asked: 1)
    }

    func testCheckAgainDoesntOpenAChangedItem() async throws {
        _ = try await engine.create(reason: "r")
        let good = try item()

        // One character of the stored public keys, in both places, so the item
        // still reads as ready.
        var otherKey = good
        otherKey.made.savingsKey = try changed(good.made.savingsKey, before: "/<0;1>/*")
        otherKey.checked = otherKey.made
        var otherFingerprint = good
        otherFingerprint.made.fingerprint = try changed(good.made.fingerprint + "/", before: "/")
            .replacingOccurrences(of: "/", with: "")
        otherFingerprint.checked = otherFingerprint.made
        // One byte of what's sealed.
        var otherByte = good
        otherByte.locked[otherByte.locked.count - 1] ^= 1
        // A whole locked key made for other words, for the same chip.
        var otherWords = good
        let reference = try XCTUnwrap(store.items[.chipKey])
        otherWords.locked = try sealNewPhoneKey(chipKey: XCTUnwrap(chip.publicKey(reference)).x963Representation).locked

        for (what, bad) in [
            ("savings key", otherKey), ("fingerprint", otherFingerprint), ("a byte", otherByte), ("words", otherWords),
        ] {
            XCTAssertNotEqual(bad, good, what)
            store.items[.phoneKey] = try bad.encoded()
            await expectState(.ready)
            await expectCheckAgain(.didNotOpen, asked: 1, what)
        }
    }

    func testCheckAgainUsesTheCheckedKeysNotTheOnesItWasMadeWith() async throws {
        _ = try await engine.create(reason: "r")
        let good = try item()
        let wrong = try changed(good.made.savingsKey, before: "/<0;1>/*")
        var wrongChecked = good
        wrongChecked.checked?.savingsKey = wrong
        var wrongMade = good
        wrongMade.made.savingsKey = wrong
        // Checking against `made` would open the first, and not the second.
        let first = await engine.openAgain(wrongChecked, reason: "r")
        XCTAssertEqual(first, .didNotOpen)
        let second = await engine.openAgain(wrongMade, reason: "r")
        XCTAssertEqual(second, .opened)
        // Stored, either is an item that doesn't add up.
        for bad in [wrongChecked, wrongMade] {
            store.items[.phoneKey] = try bad.encoded()
            await expectCheckAgain(.notReady, asked: 0)
        }
    }

    func testTheKeychainStandInCountsWritesAndDeletes() async throws {
        // What the checks above rely on: `create` writes, and `forget` deletes,
        // so a check that did either would be seen.
        _ = try await engine.create(reason: "r")
        let (writes, deletes) = (store.writes, store.deletes)
        XCTAssertGreaterThan(writes, 0)
        try store.replace(.phoneKey, XCTUnwrap(store.items[.phoneKey]))
        XCTAssertEqual(store.writes, writes + 1, "writing the same bytes again counts")
        try engine.forget()
        XCTAssertEqual(store.deletes, deletes + 2)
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
        let keys = try shared.withUnsafeBytes { bytes in
            let number = { UInt64(bigEndian: bytes.loadUnaligned(fromByteOffset: $0, as: UInt64.self)) }
            return try checkPhoneKey(
                locked: locked, unlock0: number(0), unlock1: number(8), unlock2: number(16), unlock3: number(24),
                expected: expected
            )
        }
        XCTAssertEqual(keys, expected)
    }

    func testTheVectorsFourNumbersOpenItOnlyBigEndianAndInOrder() throws {
        let locked = hex(Vector.lockedKey)
        let expected = PhoneKeyInfo(fingerprint: "73c5da0a", savingsKey: Vector.savingsKey)
        let check = { (n: [UInt64]) in
            try checkPhoneKey(
                locked: locked, unlock0: n[0], unlock1: n[1], unlock2: n[2], unlock3: n[3], expected: expected
            )
        }
        let numbers = Vector.unlockNumbers
        XCTAssertTrue(
            numbers.map { String(format: "%016llx", $0) }.joined() == Vector.unlock, "the four numbers aren't Z"
        )
        XCTAssertEqual(try check(numbers), expected)
        let swapped = numbers.map(\.byteSwapped)
        let wrongs: [[UInt64]] = [swapped, numbers.reversed(), swapped.reversed(), [0, 0, 0, 0]]
        for wrong in wrongs {
            XCTAssertThrowsError(try check(wrong)) { XCTAssertEqual($0 as? PhoneKeyRefusal, .DidNotOpen) }
        }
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
    static let unlockNumbers: [UInt64] = [
        0xdf34_e088_e746_8038, 0x458e_692a_f522_658c, 0xef7d_8b85_818d_e34a, 0x6eeb_5791_235f_4052,
    ]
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
