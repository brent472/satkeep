import Foundation

/// The phone key, for the app: made on this phone, locked to its secure chip,
/// and opened only after Face ID or the passcode (private app repo,
/// `docs/app-phone-key.md`; the lock is `docs/phone-key-lock.md`).
///
/// Nothing here gives out anything secret. The 12 words stay in Rust. The
/// chip's answer `Z`, which opens the key, lives only inside this part of the
/// package, for one call to Rust. `check-phone-key.py` fails the tests if
/// anything public takes or gives bytes, a number that isn't agreed, or any
/// type but the agreed ones. Text could carry it, so the tests also look for it
/// in everything stored and returned.
///
/// The words the phone shows are the app's, from Section 19 of the brief:
/// every call that asks for Face ID takes them as `reason`.
public enum SatkeepPhoneKey {
    /// Where the phone key stands, from what's stored. Asks for nothing.
    public static func state() async -> PhoneKeyState {
        await PhoneKeyEngine.real.state()
    }

    /// Whether the phone can ask for Face ID, or only for its passcode, or
    /// neither. Asks for nothing.
    public static func faceIdStatus() -> FaceIdStatus {
        PhoneKeyEngine.real.approvals.faceIdStatus()
    }

    /// Makes the phone key and checks it with Face ID or the passcode, or, if
    /// a key was made but not yet checked, checks that one. `reason` is what
    /// the passcode screen shows. Refuses if a key exists.
    public static func create(reason: String) async throws -> PhoneKeyPublicKeys {
        try await PhoneKeyEngine.real.create(reason: reason)
    }

    /// Face ID or the passcode, with `reason`. Doesn't open the key.
    public static func unlockSatkeep(reason: String) async -> UnlockOutcome {
        await PhoneKeyEngine.real.unlockSatkeep(reason: reason)
    }

    /// The public keys checked when the key was made. Asks for nothing.
    /// Refuses unless the state is `ready`.
    public static func publicKeys() async throws -> PhoneKeyPublicKeys {
        try await PhoneKeyEngine.real.publicKeys()
    }

    /// Deletes the phone key and the chip's key. For the test app only: the
    /// app repo's bridge offers it only there. On a phone with signet coins
    /// on this key, they'd be lost.
    public static func forgetForTest() {
        try? PhoneKeyEngine.real.forget()
    }

    /// Runs `create`'s check again on a key that's already `ready`: Face ID or
    /// the passcode with `reason`, the chip's answer, and Rust's check against
    /// the stored public keys. Gives a name, and changes and deletes nothing,
    /// whatever the result. For the test app only, like `forgetForTest()`.
    public static func checkAgainForTest(reason: String) async -> CheckAgainOutcome {
        await PhoneKeyEngine.real.checkAgain(reason: reason)
    }
}

/// Where the phone key stands.
public enum PhoneKeyState: String, Equatable, Sendable {
    /// No phone key on this phone.
    case none
    /// Made, but not yet checked with Face ID: nothing has been shown or
    /// received with it.
    case unchecked
    /// Made and checked. Its public keys are ready.
    case ready
    /// There's a phone key, but this phone can't open it: the chip's key is
    /// gone or isn't the one it's locked to. Nothing is deleted.
    case unusable
    /// Not known right now: the phone is locked, or its Keychain gave an error
    /// other than "not found". It says nothing about the key, so the app shows
    /// nothing new and asks again when it next comes to the front.
    case cantTell
}

/// The phone key's public keys: what Savings needs from it.
public struct PhoneKeyPublicKeys: Equatable, Sendable {
    /// 8 lowercase hex digits.
    public let fingerprint: String
    /// `[fingerprint/87'/1'/0']tpub…/<0;1>/*`.
    public let savingsKey: String
}

/// Why `create` or `publicKeys` didn't give the public keys.
public enum PhoneKeyOutcome: String, Error, Equatable, Sendable {
    /// The owner cancelled Face ID or the passcode. A key made but not checked
    /// stays, and `create` checks it next time.
    case cancelled
    /// The phone has no passcode, so the chip can't keep a key. Nothing made.
    case noPasscode
    /// There's already a phone key on this phone, or one this phone can't open.
    case alreadyHasOne
    /// No phone key that's ready.
    case notReady
    /// Anything else.
    case failed
}

/// What `unlockSatkeep` found.
public enum UnlockOutcome: String, Equatable, Sendable {
    case unlocked
    case cancelled
    case noPasscode
    case failed
}

/// What `checkAgainForTest` found. Nothing was changed or deleted.
public enum CheckAgainOutcome: String, Equatable, Sendable {
    /// The chip answered, and the key opened and gave exactly the stored
    /// public keys.
    case opened
    /// The owner cancelled Face ID or the passcode.
    case cancelled
    /// The phone has no passcode, so nothing can be approved.
    case noPasscode
    /// The state isn't `ready`, or the key isn't locked to this phone's chip.
    /// Nothing was asked.
    case notReady
    /// Approved, but the chip's key refused, or is gone.
    case chipRefused
    /// The chip answered, but the key didn't open, or didn't give the stored
    /// public keys.
    case didNotOpen
    /// Anything else.
    case failed
}

/// What the phone can ask for.
public enum FaceIdStatus: String, Equatable, Sendable {
    /// Face ID, with the passcode if it fails.
    case available
    /// Face ID is set up but turned off for Satkeep: only the passcode.
    case turnedOff
    /// Face ID isn't set up on this phone: only the passcode.
    case notSetUp
    /// No passcode: neither. The chip can't keep a key.
    case noPasscode
}
