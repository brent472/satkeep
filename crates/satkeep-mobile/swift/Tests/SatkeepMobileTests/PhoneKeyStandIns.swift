import CryptoKit
import Foundation
import LocalAuthentication

@testable import SatkeepMobile

// Stand-ins for the phone, for the tests only. The simulator and the Mac
// runner have no secure chip, so a P-256 key in software takes its place.
// check-phone-key.py fails the tests if one of these appears outside the
// tests.

/// The secure chip, in software. Keeps every context it was asked with, and,
/// like the real one, refuses one that wasn't approved or was thrown away.
final class SoftwareChip: Chip {
    private(set) var keys: [Data: P256.KeyAgreement.PrivateKey] = [:]
    private(set) var contexts: [LAContext] = []
    /// What the next `agree` throws, like a chip that refuses.
    var nextError: Error?
    /// Answers `agree` in place of the key asked for, like another chip.
    var otherKey: P256.KeyAgreement.PrivateKey?

    func makeKey() throws -> Data {
        let reference = Data(UUID().uuidString.utf8)
        keys[reference] = P256.KeyAgreement.PrivateKey()
        return reference
    }

    /// Whether the chip answers the next questions for a public key, in order;
    /// after that it always does.
    var nextAnswers: [Bool] = []

    func publicKey(_ reference: Data) -> P256.KeyAgreement.PublicKey? {
        guard nextAnswers.isEmpty || nextAnswers.removeFirst() else { return nil }
        return keys[reference]?.publicKey
    }

    func agree(_ reference: Data, with oneTimeKey: P256.KeyAgreement.PublicKey, context: LAContext) throws
        -> SharedSecret
    {
        contexts.append(context)
        if let error = nextError {
            nextError = nil
            throw error
        }
        guard let context = context as? TestContext, context.approved, !context.invalidated else {
            throw PhoneKeyOutcome.failed
        }
        guard let key = otherKey ?? keys[reference] else { throw PhoneKeyOutcome.failed }
        return try key.sharedSecretFromKeyAgreement(with: oneTimeKey)
    }

    /// Like a chip that no longer has its keys.
    func loseKeys() {
        keys = [:]
    }

    /// What the chip would answer for `locked`, for tests that look for it.
    func answer(for locked: Data, reference: Data) throws -> Data {
        let header = try lockedKeyHeader(locked: locked)
        let oneTimeKey = try P256.KeyAgreement.PublicKey(compressedRepresentation: header.oneTimeKey)
        return try keys[reference]!.sharedSecretFromKeyAgreement(with: oneTimeKey).withUnsafeBytes { Data($0) }
    }
}

/// The Keychain, in memory. Counts writes and deletes, failed deletes too.
final class MemoryStore: PhoneKeyStore {
    var items: [StoredItem: Data] = [:]
    private(set) var writes = 0
    private(set) var deletes = 0
    /// Like protected data on a locked phone. The first answers come from
    /// `nextAvailable`, in order; after that it's `available`.
    var available = true
    var nextAvailable: [Bool] = []
    /// What reading each item throws.
    var readErrors: [StoredItem: Error] = [:]

    func isAvailable() async -> Bool {
        nextAvailable.isEmpty ? available : nextAvailable.removeFirst()
    }

    func read(_ item: StoredItem) throws -> Data? {
        if let error = readErrors[item] { throw error }
        let data = items[item]
        afterNextRead?()
        afterNextRead = nil
        return data
    }

    /// Runs once, straight after the next read, like something else that
    /// changes the items at that moment.
    var afterNextRead: (() -> Void)?
    /// Runs once, straight before the next replacement.
    var beforeNextReplace: (() -> Void)?
    /// What deleting each item throws.
    var deleteErrors: [StoredItem: Error] = [:]

    func write(_ item: StoredItem, _ data: Data) throws {
        writes += 1
        items[item] = data
    }

    func replace(_ item: StoredItem, _ data: Data) throws {
        beforeNextReplace?()
        beforeNextReplace = nil
        guard items[item] != nil else { throw KeychainError(status: errSecItemNotFound) }
        try write(item, data)
    }

    func delete(_ item: StoredItem) throws {
        deletes += 1
        if let error = deleteErrors[item] { throw error }
        items[item] = nil
    }
}

/// A context that remembers whether it was approved, and thrown away.
final class TestContext: LAContext {
    fileprivate(set) var approved = false
    private(set) var invalidated = false

    override func invalidate() {
        invalidated = true
        super.invalidate()
    }
}

/// Face ID and the passcode. Keeps every context it made.
final class TestApprovals: Approvals {
    var status: FaceIdStatus = .available
    /// What the next approval throws, like a cancelled Face ID.
    var nextError: Error?
    private(set) var contexts: [TestContext] = []

    func newContext(reason: String) -> LAContext {
        let context = TestContext()
        context.localizedReason = reason
        context.touchIDAuthenticationAllowableReuseDuration = 0
        contexts.append(context)
        return context
    }

    func faceIdStatus() -> FaceIdStatus {
        status
    }

    /// While true, approvals wait until `releaseApprovals()`, like Face ID
    /// still on screen.
    var holdApprovals = false
    private var waiting: [CheckedContinuation<Void, Never>] = []
    private var asked: [CheckedContinuation<Void, Never>] = []
    private let lock = NSLock()

    /// The words each approval showed, in order.
    private(set) var reasons: [String] = []

    func approve(_ context: LAContext, reason: String) async throws {
        reasons.append(reason)
        if let error = nextError {
            nextError = nil
            throw error
        }
        if holdApprovals {
            await withCheckedContinuation { (held: CheckedContinuation<Void, Never>) in
                lock.lock()
                waiting.append(held)
                let toWake = asked
                asked = []
                lock.unlock()
                toWake.forEach { $0.resume() }
            }
        }
        (context as! TestContext).approved = true
    }

    /// Returns once an approval is waiting.
    func waitForAnApproval() async {
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            lock.lock()
            if waiting.isEmpty {
                asked.append(continuation)
                lock.unlock()
            } else {
                lock.unlock()
                continuation.resume()
            }
        }
    }

    func releaseApprovals() {
        lock.lock()
        holdApprovals = false
        let toWake = waiting
        waiting = []
        lock.unlock()
        toWake.forEach { $0.resume() }
    }
}
