import CryptoKit
import Foundation
import LocalAuthentication

/// The steps behind `SatkeepPhoneKey`, with the chip, the Keychain and Face ID
/// passed in, so the tests can put stand-ins in their place.
final class PhoneKeyEngine {
    let chip: Chip
    let store: PhoneKeyStore
    let approvals: Approvals

    init(chip: Chip, store: PhoneKeyStore, approvals: Approvals) {
        self.chip = chip
        self.store = store
        self.approvals = approvals
    }

    static let real = PhoneKeyEngine(chip: SecureEnclaveChip(), store: KeychainStore(), approvals: LocalApprovals())

    // MARK: Where it stands

    /// The state, and the item it was read from when it's `unchecked` or
    /// `ready`.
    private struct Found {
        var state: PhoneKeyState
        var item: StoredPhoneKey?
    }

    func state() async -> PhoneKeyState {
        await look().state
    }

    /// Asks before and after reading, because the phone can lock in between,
    /// and a locked phone's chip and Keychain say nothing about the key.
    private func look() async -> Found {
        guard await store.isAvailable() else { return Found(state: .cantTell) }
        let found = read()
        guard await store.isAvailable() else { return Found(state: .cantTell) }
        return found
    }

    /// `none` only when the Keychain says there's no phone key. `unusable`
    /// only when both reads worked and the check failed. Any error on either
    /// item is `cantTell`: it says nothing about the key.
    private func read() -> Found {
        let phoneKey: Data?
        let chipKey: Data?
        do {
            phoneKey = try store.read(.phoneKey)
            chipKey = try store.read(.chipKey)
        } catch {
            return Found(state: .cantTell)
        }
        guard let phoneKey else { return Found(state: .none) }
        guard let chipKey, let item = StoredPhoneKey.decode(phoneKey), opens(item, reference: chipKey) else {
            // The two reads aren't one: a `create` that starts again, or a
            // `forget`, can come between them. So it's `unusable` only if
            // both items are still what was read.
            do {
                let same = try store.read(.phoneKey) == phoneKey && store.read(.chipKey) == chipKey
                return Found(state: same ? .unusable : .cantTell)
            } catch {
                return Found(state: .cantTell)
            }
        }
        return Found(state: item.checked == nil ? .unchecked : .ready, item: item)
    }

    /// Whether this phone's chip holds the key `item` is locked to. Asks for
    /// nothing: it compares public keys only.
    private func opens(_ item: StoredPhoneKey, reference: Data) -> Bool {
        guard let header = try? lockedKeyHeader(locked: item.locked), let chipKey = chip.publicKey(reference) else {
            return false
        }
        return chipKey.compressedRepresentation == header.chipKey
    }

    func publicKeys() async throws -> PhoneKeyPublicKeys {
        let found = await look()
        guard found.state == .ready, let checked = found.item?.checked else { throw PhoneKeyOutcome.notReady }
        return PhoneKeyPublicKeys(checked)
    }

    // MARK: Making it

    /// One `create` at a time: a second while one runs, such as a double
    /// tap, is `failed` and changes nothing.
    private let creating = NSLock()
    private var isCreating = false

    /// Throws only a `PhoneKeyOutcome`.
    func create(reason: String) async throws -> PhoneKeyPublicKeys {
        guard !reason.isEmpty else { throw PhoneKeyOutcome.failed }
        guard startCreating() else { throw PhoneKeyOutcome.failed }
        defer { stopCreating() }
        return try await createAlone(reason: reason)
    }

    private func startCreating() -> Bool {
        creating.lock()
        defer { creating.unlock() }
        if isCreating { return false }
        isCreating = true
        return true
    }

    private func stopCreating() {
        creating.lock()
        isCreating = false
        creating.unlock()
    }

    private func createAlone(reason: String) async throws -> PhoneKeyPublicKeys {
        let found = await look()
        switch found.state {
        case .ready, .unusable:
            throw PhoneKeyOutcome.alreadyHasOne
        case .cantTell:
            // There may be a key: make, change and delete nothing.
            throw PhoneKeyOutcome.failed
        case .unchecked:
            guard let item = found.item else { throw PhoneKeyOutcome.failed }
            do {
                return try await check(item, reason: reason)
            } catch let refusal as CheckFailed {
                // Nothing was shown or received with it, so start again.
                try await forgetRefused(refusal)
                return try await makeAndCheck(reason: reason)
            } catch {
                throw Self.outcome(of: error)
            }
        case .none:
            return try await makeAndCheck(reason: reason)
        }
    }

    /// Steps 2 to 6 of "Create my phone key": a chip key, the phone key locked
    /// to it, then the check.
    private func makeAndCheck(reason: String) async throws -> PhoneKeyPublicKeys {
        guard approvals.faceIdStatus() != .noPasscode else { throw PhoneKeyOutcome.noPasscode }
        // A chip key left by a setup that stopped before its phone key was
        // saved: nothing was locked to it.
        try? store.delete(.chipKey)
        do {
            let reference = try chip.makeKey()
            try store.write(.chipKey, reference)
            guard let chipKey = chip.publicKey(reference) else { throw PhoneKeyOutcome.failed }
            let new = try sealNewPhoneKey(chipKey: chipKey.x963Representation)
            let item = StoredPhoneKey(locked: new.locked, made: .init(new.info), checked: nil)
            try store.write(.phoneKey, item.encoded())
            return try await check(item, reason: reason)
        } catch let refusal as CheckFailed {
            try await forgetRefused(refusal)
            throw PhoneKeyOutcome.failed
        } catch let outcome as PhoneKeyOutcome {
            throw outcome
        } catch {
            throw Self.outcome(of: error)
        }
    }

    /// Deletes an unchecked key that its check refused, only if a new look
    /// agrees. If the chip gave no answer, the look must say the key can't be
    /// opened: the chip may have failed just once. If the phone has locked, or
    /// its Keychain can't be read, the refusal may be only that. Otherwise, or
    /// if deleting fails, this is `failed`, and the next `create` checks the
    /// same key again.
    private func forgetRefused(_ refusal: CheckFailed) async throws {
        switch (await state(), refusal) {
        case (.unusable, _), (.unchecked, .refused): break
        default: throw PhoneKeyOutcome.failed
        }
        do { try forget() } catch { throw PhoneKeyOutcome.failed }
    }

    /// Step 5: opens the key with Face ID or the passcode, and checks it gives
    /// exactly the public keys it was made with. Then step 6: writes them as
    /// checked, in the same item, in one write.
    private func check(_ item: StoredPhoneKey, reason: String) async throws -> PhoneKeyPublicKeys {
        let lock = try chipLock(of: item)
        let expected = PhoneKeyInfo(item.made)
        let checked = try await openWithChip(item, lock, expected: expected, reason: reason)
        // Rust only returns `expected`, but nothing is written as checked
        // unless it's exactly that.
        guard checked == expected else { throw CheckFailed.refused }
        // And only over the same item and chip key that were checked: nothing
        // changed them while Face ID was asked.
        guard let now = try store.read(.phoneKey), StoredPhoneKey.decode(now) == item,
            try store.read(.chipKey) == lock.reference
        else { throw PhoneKeyOutcome.failed }
        var ready = item
        ready.checked = .init(checked)
        // Only in the item's place: a key forgotten just now isn't put back.
        try store.replace(.phoneKey, ready.encoded())
        return PhoneKeyPublicKeys(checked)
    }

    /// What the chip needs to open a locked key.
    private struct ChipLock {
        /// The chip's reference to its key, as stored.
        var reference: Data
        /// The locked key's one-time key `E`.
        var oneTimeKey: P256.KeyAgreement.PublicKey
    }

    /// Before asking for Face ID: is the key locked to this chip at all? Asks
    /// for nothing: it compares public keys only.
    private func chipLock(of item: StoredPhoneKey) throws -> ChipLock {
        guard let reference = try store.read(.chipKey), let chipKey = chip.publicKey(reference) else {
            throw CheckFailed.notThisChips
        }
        let header: LockedKeyHeader
        let oneTimeKey: P256.KeyAgreement.PublicKey
        do {
            header = try lockedKeyHeader(locked: item.locked)
            oneTimeKey = try P256.KeyAgreement.PublicKey(compressedRepresentation: header.oneTimeKey)
        } catch {
            throw CheckFailed.notThisChips
        }
        guard header.chipKey == chipKey.compressedRepresentation else { throw CheckFailed.notThisChips }
        return ChipLock(reference: reference, oneTimeKey: oneTimeKey)
    }

    /// Opens the key with Face ID or the passcode. Rust gives back `expected`,
    /// only if the key opens and gives exactly that. Writes and deletes nothing.
    private func openWithChip(
        _ item: StoredPhoneKey, _ lock: ChipLock, expected: PhoneKeyInfo, reason: String
    ) async throws -> PhoneKeyInfo {
        try await withChipAnswer(reference: lock.reference, oneTimeKey: lock.oneTimeKey, reason: reason) {
            try checkPhoneKey(
                locked: item.locked, unlock0: $0, unlock1: $1, unlock2: $2, unlock3: $3, expected: expected
            )
        }
    }

    /// The one place the chip's answer `Z` exists in Swift.
    ///
    /// Each use gets its own approval: a new LocalAuthentication context with
    /// no reuse, approved with Face ID or the passcode, then given to a new
    /// handle on the chip's key for this one use, and thrown away after. The
    /// approval comes first, so a cancel is LocalAuthentication's own error;
    /// anything the chip refuses after it is `ChipRefused`.
    ///
    /// `Z` is read from CryptoKit's shared secret as four numbers, big-endian
    /// and in order, and handed to Rust in this scope. It's never copied into
    /// a `Data` or an array, stored, logged or returned: `use` gets the
    /// numbers, and gives back only what Rust returned. What's left is copies
    /// in registers and on the stack, which can't be wiped and are
    /// short-lived. CryptoKit's own copy is CryptoKit's to clear.
    private func withChipAnswer<T>(
        reference: Data, oneTimeKey: P256.KeyAgreement.PublicKey, reason: String,
        _ use: (UInt64, UInt64, UInt64, UInt64) throws -> T
    ) async throws -> T {
        let context = approvals.newContext(reason: reason)
        defer { context.invalidate() }
        let secret: SharedSecret
        do {
            try await approvals.approve(context, reason: reason)
        } catch {
            throw Self.outcome(of: error)
        }
        do {
            secret = try chip.agree(reference, with: oneTimeKey, context: context)
        } catch {
            throw ChipRefused(error: error)
        }
        return try secret.withUnsafeBytes { bytes in
            guard bytes.count == 32 else { throw PhoneKeyOutcome.failed }
            do {
                return try use(
                    UInt64(bigEndian: bytes.loadUnaligned(fromByteOffset: 0, as: UInt64.self)),
                    UInt64(bigEndian: bytes.loadUnaligned(fromByteOffset: 8, as: UInt64.self)),
                    UInt64(bigEndian: bytes.loadUnaligned(fromByteOffset: 16, as: UInt64.self)),
                    UInt64(bigEndian: bytes.loadUnaligned(fromByteOffset: 24, as: UInt64.self))
                )
            } catch is PhoneKeyRefusal {
                throw CheckFailed.refused
            }
        }
    }

    // MARK: Checking a ready key again

    /// `create`'s check on a key that's already `ready`, for the test app.
    /// Writes nothing and deletes nothing, whatever the result.
    func checkAgain(reason: String) async -> CheckAgainOutcome {
        // LocalAuthentication needs words to show.
        guard !reason.isEmpty else { return .failed }
        let found = await look()
        guard found.state == .ready, let item = found.item else { return .notReady }
        return await openAgain(item, reason: reason)
    }

    /// Checks against the item's checked public keys, not the ones it was made
    /// with. `StoredPhoneKey.decode` refuses an item where they differ; the
    /// tests pass one here, to show which are used.
    func openAgain(_ item: StoredPhoneKey, reason: String) async -> CheckAgainOutcome {
        // Anything wrong before Face ID is asked, a Keychain error too, means
        // it isn't ready after all.
        guard let checked = item.checked, let lock = try? chipLock(of: item) else { return .notReady }
        let expected = PhoneKeyInfo(checked)
        do {
            let opened = try await openWithChip(item, lock, expected: expected, reason: reason)
            return opened == expected ? .opened : .didNotOpen
        } catch is ChipRefused {
            return .chipRefused
        } catch is CheckFailed {
            return .didNotOpen
        } catch {
            switch Self.outcome(of: error) {
            case .cancelled: return .cancelled
            case .noPasscode: return .noPasscode
            default: return .failed
            }
        }
    }

    // MARK: Opening Satkeep

    func unlockSatkeep(reason: String) async -> UnlockOutcome {
        // LocalAuthentication needs words to show.
        guard !reason.isEmpty else { return .failed }
        let context = approvals.newContext(reason: reason)
        defer { context.invalidate() }
        do {
            try await approvals.approve(context, reason: reason)
            return .unlocked
        } catch {
            switch Self.outcome(of: error) {
            case .cancelled: return .cancelled
            case .noPasscode: return .noPasscode
            default: return .failed
            }
        }
    }

    // MARK: Forgetting it

    /// Deletes both items. A chip key made with CryptoKit is kept only as the
    /// reference in its item, so this deletes it too. The phone key goes
    /// first, and if that fails nothing is deleted: a phone key left without
    /// its chip key could never be opened or replaced.
    func forget() throws {
        try store.delete(.phoneKey)
        try store.delete(.chipKey)
    }

    // MARK: Errors

    /// Face ID's and the chip's errors, as outcomes. Anything not known is
    /// `failed`, never a success.
    static func outcome(of error: Error) -> PhoneKeyOutcome {
        if let outcome = error as? PhoneKeyOutcome { return outcome }
        if let refused = error as? ChipRefused { return outcome(of: refused.error) }
        let nsError = error as NSError
        guard nsError.domain == LAErrorDomain else { return .failed }
        switch LAError.Code(rawValue: nsError.code) {
        case .userCancel?, .appCancel?, .systemCancel?, .userFallback?: return .cancelled
        case .passcodeNotSet?: return .noPasscode
        default: return .failed
        }
    }
}

/// Why a check couldn't pass. A setup can start again; a ready key can't.
enum CheckFailed: Error {
    /// Before the chip was asked: the locked key can't be read, or isn't
    /// locked to the chip key this phone has, as far as could be told.
    case notThisChips
    /// The chip answered, and the key didn't open, or isn't the one it's meant
    /// to be.
    case refused
}

/// The chip refused, after Face ID or the passcode was approved. To `create`
/// it's the same outcome as the error inside; only `checkAgain` tells it apart.
struct ChipRefused: Error {
    let error: Error
}

extension PhoneKeyInfo {
    init(_ keys: StoredPhoneKey.Keys) {
        self.init(fingerprint: keys.fingerprint, savingsKey: keys.savingsKey)
    }
}

extension PhoneKeyPublicKeys {
    init(_ info: PhoneKeyInfo) {
        self.init(fingerprint: info.fingerprint, savingsKey: info.savingsKey)
    }

    init(_ keys: StoredPhoneKey.Keys) {
        self.init(fingerprint: keys.fingerprint, savingsKey: keys.savingsKey)
    }
}

// MARK: - What's stored

/// The phone key item: the locked key, the public keys it was made with, and,
/// once checked, the same public keys again. "Ready" is the checked keys being
/// in the same item as the locked key, written in one write, so no separate
/// mark can point at another key.
struct StoredPhoneKey: Codable, Equatable {
    struct Keys: Codable, Equatable {
        var fingerprint: String
        var savingsKey: String

        init(_ info: PhoneKeyInfo) {
            fingerprint = info.fingerprint
            savingsKey = info.savingsKey
        }
    }

    var version = 1
    var locked: Data
    var made: Keys
    var checked: Keys?

    init(locked: Data, made: Keys, checked: Keys?) {
        self.locked = locked
        self.made = made
        self.checked = checked
    }

    func encoded() throws -> Data {
        try JSONEncoder().encode(self)
    }

    /// Nil for anything that isn't version 1, or whose checked keys aren't the
    /// ones it was made with.
    static func decode(_ data: Data) -> StoredPhoneKey? {
        guard let item = try? JSONDecoder().decode(StoredPhoneKey.self, from: data), item.version == 1,
            item.checked == nil || item.checked == item.made
        else { return nil }
        return item
    }
}
