import CryptoKit
import Foundation
import LocalAuthentication
import Security

#if os(iOS)
    import UIKit
#endif

// The three things the phone key needs from the phone, each behind one small
// interface. The real ones are here. The tests' stand-ins, including a P-256
// key in software for the chip, are only in the test target, and
// check-phone-key.py fails the tests if one appears here.

// MARK: - The secure chip

protocol Chip {
    /// Makes a new key that works only after Face ID or the passcode, while
    /// the phone is unlocked, on this phone. Returns the chip's reference to
    /// it, which is useless on any other phone.
    func makeKey() throws -> Data
    /// The public key for a stored reference. Asks for nothing. Nil if the chip
    /// can't use the reference, for whatever reason.
    func publicKey(_ reference: Data) -> P256.KeyAgreement.PublicKey?
    /// The chip's key times `oneTimeKey`, using `context`, which was just
    /// approved with Face ID or the passcode for this use alone.
    func agree(_ reference: Data, with oneTimeKey: P256.KeyAgreement.PublicKey, context: LAContext) throws
        -> SharedSecret
}

/// The iPhone's Secure Enclave, through CryptoKit.
struct SecureEnclaveChip: Chip {
    func makeKey() throws -> Data {
        guard
            let access = SecAccessControlCreateWithFlags(
                kCFAllocatorDefault, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, [.privateKeyUsage, .userPresence], nil
            )
        else { throw PhoneKeyOutcome.failed }
        return try SecureEnclave.P256.KeyAgreement.PrivateKey(accessControl: access).dataRepresentation
    }

    func publicKey(_ reference: Data) -> P256.KeyAgreement.PublicKey? {
        try? SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: reference).publicKey
    }

    func agree(_ reference: Data, with oneTimeKey: P256.KeyAgreement.PublicKey, context: LAContext) throws
        -> SharedSecret
    {
        // A new handle, made with this one approval's context.
        let key = try SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: reference, authenticationContext: context)
        return try key.sharedSecretFromKeyAgreement(with: oneTimeKey)
    }
}

// MARK: - Face ID and the passcode

protocol Approvals {
    /// A new context for one approval, showing `reason`, with no reuse of an
    /// earlier approval.
    func newContext(reason: String) -> LAContext
    func faceIdStatus() -> FaceIdStatus
    /// Face ID or the passcode, with `context`, showing `reason`. The reason
    /// is passed, not read back from the context, which doesn't keep it.
    func approve(_ context: LAContext, reason: String) async throws
}

struct LocalApprovals: Approvals {
    func newContext(reason: String) -> LAContext {
        let context = LAContext()
        context.localizedReason = reason
        context.touchIDAuthenticationAllowableReuseDuration = 0
        return context
    }

    func faceIdStatus() -> FaceIdStatus {
        let context = LAContext()
        defer { context.invalidate() }
        var error: NSError?
        if context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &error) { return .available }
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { return .noPasscode }
        switch LAError.Code(rawValue: error?.code ?? 0) {
        case .biometryNotEnrolled?: return .notSetUp
        case .biometryNotAvailable?: return .turnedOff
        // Locked out after too many tries: Face ID is on, and the phone asks
        // for the passcode until it's typed.
        default: return .available
        }
    }

    func approve(_ context: LAContext, reason: String) async throws {
        _ = try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
    }
}

// MARK: - The Keychain

enum StoredItem: String, CaseIterable {
    case phoneKey = "phone-key"
    case chipKey = "chip-key"
}

protocol PhoneKeyStore {
    /// False while the phone is locked, when neither item can be read.
    func isAvailable() async -> Bool
    /// Nil only if there's no such item. Anything else that isn't the item is
    /// an error.
    func read(_ item: StoredItem) throws -> Data?
    /// Replaces the item whole, or adds it.
    func write(_ item: StoredItem, _ data: Data) throws
    /// Replaces the item whole. No such item is an error.
    func replace(_ item: StoredItem, _ data: Data) throws
    /// Nothing to delete isn't an error.
    func delete(_ item: StoredItem) throws
}

struct KeychainError: Error {
    let status: OSStatus
}

/// Two Keychain items, on this phone only, while it's unlocked: never synced
/// to iCloud Keychain, and never restored to another phone.
struct KeychainStore: PhoneKeyStore {
    static let service = "satkeep.phone-key.v1"

    private func query(_ item: StoredItem) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: item.rawValue,
            kSecAttrSynchronizable as String: false,
            kSecUseDataProtectionKeychain as String: true,
        ]
    }

    func isAvailable() async -> Bool {
        #if os(iOS)
            return await MainActor.run { UIApplication.shared.isProtectedDataAvailable }
        #else
            return true
        #endif
    }

    func read(_ item: StoredItem) throws -> Data? {
        var query = query(item)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        return try Self.found(status, result as? Data)
    }

    /// Nil only for "item not found". Every other error, and a success with no
    /// data, throws.
    static func found(_ status: OSStatus, _ data: Data?) throws -> Data? {
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data else { throw KeychainError(status: status) }
        return data
    }

    private func attributes(_ data: Data) -> [String: Any] {
        [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
        ]
    }

    func replace(_ item: StoredItem, _ data: Data) throws {
        let status = SecItemUpdate(query(item) as CFDictionary, attributes(data) as CFDictionary)
        guard status == errSecSuccess else { throw KeychainError(status: status) }
    }

    func write(_ item: StoredItem, _ data: Data) throws {
        do {
            return try replace(item, data)
        } catch let error as KeychainError where error.status == errSecItemNotFound {
            // The first time: add it.
        }
        let status = SecItemAdd(query(item).merging(attributes(data)) { $1 } as CFDictionary, nil)
        guard status == errSecSuccess else { throw KeychainError(status: status) }
    }

    func delete(_ item: StoredItem) throws {
        let status = SecItemDelete(query(item) as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw KeychainError(status: status) }
    }
}
