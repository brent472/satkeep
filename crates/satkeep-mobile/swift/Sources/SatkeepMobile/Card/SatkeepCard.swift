import Foundation

/// The Satkeep card (a Satochip), held to the iPhone (private app repo,
/// `docs/app-card.md`). It reads the card's status, and its Savings public
/// key once the owner has typed its PIN. Nothing here signs, sets up a card,
/// changes a PIN or resets a card.
///
/// Nothing here gives out the PIN. It's typed into `CardPinField`, kept only
/// as numbers inside the package, and handed to Rust for one call.
/// `check-phone-key.py` fails the tests if anything public takes or gives
/// bytes, a number that isn't agreed, or any type but the agreed ones.
///
/// The words iOS's card sheet shows are the app's, from Section 19 of the
/// brief: every call that shows the sheet takes them as `words`.
public enum SatkeepCard {
    /// Whether this phone can read cards. Starts nothing.
    public static func available() -> Bool {
        CardEngine.real.reader.isAvailable
    }

    /// Takes the PIN from the `CardPinField` on screen, which is emptied, then
    /// asks for the card with iOS's sheet and gives its public keys. Sends the
    /// PIN at most once. Throws only a `CardFailure`.
    public static func addCard(words: CardWords) async throws -> CardPublicKeys {
        try await CardEngine.real.addCard(words: words)
    }

    /// Asks for the card and reads only its version and PIN tries left. Sends
    /// no PIN, and leaves the PIN field alone. For the test app only: before
    /// real bitcoin it's compiled out. Throws only a `CardFailure`.
    public static func checkCardForTest(words: CardWords) async throws -> CardCheck {
        try await CardEngine.real.checkCard(words: words)
    }

    /// Shows how iOS's sheet closes when a card says no, without a wrong PIN:
    /// does what `checkCardForTest` does, then closes the sheet as a refusal
    /// closes it. Sends no PIN, and leaves the PIN field alone. For the test
    /// app only: before real bitcoin it's compiled out. Throws only a
    /// `CardFailure`.
    public static func showRefusedSheetForTest(words: CardWords) async throws -> CardCheck {
        try await CardEngine.real.showRefusedSheet(words: words)
    }
}

/// The four lines iOS's card sheet shows, in the app's words.
public struct CardWords: Equatable, Sendable {
    /// While it looks for a card.
    public let ready: String
    /// While it reads one.
    public let reading: String
    /// When it has read it.
    public let done: String
    /// When it couldn't. Not when the card was read and said no, such as to a
    /// wrong PIN: then the sheet closes with no line.
    public let failed: String

    public init(ready: String, reading: String, done: String, failed: String) {
        self.ready = ready
        self.reading = reading
        self.done = done
        self.failed = failed
    }

    /// iOS needs words to show, and this package has none of its own.
    var areAllThere: Bool {
        [ready, reading, done, failed].allSatisfy { !$0.isEmpty }
    }
}

/// The card's public keys: what Savings needs from it.
public struct CardPublicKeys: Equatable, Sendable {
    /// 8 lowercase hex digits.
    public let fingerprint: String
    /// `[fingerprint/87'/1'/0']tpub…/<0;1>/*`.
    public let savingsKey: String
}

/// What a card says about itself before its PIN.
public struct CardCheck: Equatable, Sendable {
    /// The protocol and the applet, as Satochip writes them: `0.12-0.5`.
    public let version: String
    /// Wrong PINs left before the card locks for good. 0 is locked. A number
    /// this small can't hold a PIN.
    public let triesLeft: UInt8
}

/// Why a card call gave nothing.
public struct CardFailure: Error, Equatable, Sendable {
    public let outcome: CardOutcome
    /// Only with `wrongPin`, and only if the card said.
    public let triesLeft: UInt8?
}

/// Every way a card call can end without what was asked for. A fixed name,
/// never what was typed or what the card sent.
public enum CardOutcome: String, Equatable, Sendable {
    // Rust's refusals.

    /// Not 4 to 16 digits. Nothing was sent, and no sheet was shown.
    case pinShape
    case notSatochip
    case tooOld
    case notSetUp
    case noSeed
    case secondFactor
    /// The card's PIN is locked for good.
    case blocked
    /// One wrong PIN would lock the card for good, so none was sent.
    case oneTryLeft
    /// One try used. `CardFailure.triesLeft` has what's left.
    case wrongPin
    /// The card was moved away. The PIN may have been sent.
    case moved
    /// The link to the card ended, and iOS didn't say why.
    case ended
    case badAnswer
    case randomFailed
    case other

    // The sheet's own.

    /// The owner closed iOS's sheet.
    case cancelled
    /// iOS ended the session.
    case timedOut
    /// This phone can't read cards.
    case noNfc
    /// iOS is using NFC for something else.
    case busy
    /// Satkeep was left while the card was being read.
    case left
    /// Anything else.
    case failed
}
