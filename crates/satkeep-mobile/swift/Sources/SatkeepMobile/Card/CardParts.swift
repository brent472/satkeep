import Foundation

#if os(iOS)
    import CoreNFC
    import UIKit
#endif

// The three things reading a card needs from the phone, each behind one small
// interface. The real ones are here, and the PIN field is in
// CardPinField.swift. The tests' stand-ins are only in the test target.
//
// Nothing here logs a command, an answer or its length, in any build.
// check-phone-key.py fails the tests if anything in the package logs or prints.

// MARK: - NFC

protocol CardReader {
    /// Whether this phone can read cards. Starts nothing.
    var isAvailable: Bool { get }
    func newSession() -> ReadingSession
}

/// One of iOS's reading sessions, with its sheet. It carries bytes and has no
/// rules but one: it answers only for the one card it chose.
protocol ReadingSession: AnyObject {
    /// Shows the sheet and looks for a card. `events` comes from any thread,
    /// and never after `close`.
    func begin(message: String, events: @escaping (SessionEvent) -> Void)
    /// Changes the sheet's line.
    func show(_ message: String)
    /// Sends one command. `done` comes once, from any thread.
    func transmit(_ command: Data, done: @escaping (Result<CardAnswer, CardLinkError>) -> Void)
    /// Ends it. Before `begin`, it means the sheet never shows.
    func close(_ closing: Closing)
}

enum SessionEvent: Equatable {
    /// One Satochip is there and connected.
    case card
    /// iOS ended the session, and why.
    case ended(CardOutcome)
}

enum Closing: Equatable {
    /// With iOS's tick.
    case done(String)
    /// With iOS's warning sign.
    case failed(String)
    /// The card said no: no line, and never iOS's tick.
    case refused
    case quietly
}

/// Which card iOS found may be used.
enum CardChoice {
    /// "SatoChip", the one card ID the app lists.
    static let satochip = "5361746F43686970"

    /// Only a Satochip, and only alone: with two cards there, none is chosen.
    static func isUsable(found: Int, selected: String?) -> Bool {
        found == 1 && selected?.caseInsensitiveCompare(satochip) == .orderedSame
    }
}

#if os(iOS)
    struct NFCReader: CardReader {
        var isAvailable: Bool { NFCTagReaderSession.readingAvailable }
        func newSession() -> ReadingSession { NFCSession() }
    }

    /// Everything here happens on its own queue, which iOS calls it on too.
    final class NFCSession: NSObject, ReadingSession, NFCTagReaderSessionDelegate, @unchecked Sendable {
        private let queue = DispatchQueue(label: "satkeep.card.nfc", qos: .userInitiated)
        private var session: NFCTagReaderSession?
        private var card: NFCISO7816Tag?
        private var events: ((SessionEvent) -> Void)?
        /// No more events, and nothing more is sent.
        private var isOver = false
        /// iOS keeps its delegate only weakly, so this keeps itself until iOS
        /// says the session has ended.
        private var kept: NFCSession?

        func begin(message: String, events: @escaping (SessionEvent) -> Void) {
            queue.async {
                guard !self.isOver else { return }
                guard let session = NFCTagReaderSession(pollingOption: .iso14443, delegate: self, queue: self.queue)
                else {
                    self.isOver = true
                    events(.ended(.failed))
                    return
                }
                self.events = events
                self.session = session
                self.kept = self
                session.alertMessage = message
                session.begin()
            }
        }

        func show(_ message: String) {
            queue.async {
                guard !self.isOver else { return }
                self.session?.alertMessage = message
            }
        }

        func close(_ closing: Closing) {
            queue.async {
                guard !self.isOver else { return }
                self.isOver = true
                self.events = nil
                self.card = nil
                switch closing {
                case .done(let message):
                    self.session?.alertMessage = message
                    self.session?.invalidate()
                case .failed(let message):
                    self.session?.invalidate(errorMessage: message)
                case .refused:
                    // Without an error message, iOS shows its tick, as if it
                    // had worked. So an empty one, over an empty line.
                    self.session?.alertMessage = ""
                    self.session?.invalidate(errorMessage: "")
                case .quietly:
                    self.session?.invalidate()
                }
            }
        }

        func transmit(_ command: Data, done: @escaping (Result<CardAnswer, CardLinkError>) -> Void) {
            queue.async {
                guard !self.isOver, let card = self.card, let apdu = NFCISO7816APDU(data: command) else {
                    done(.failure(.Ended))
                    return
                }
                card.sendCommand(apdu: apdu) { data, sw1, sw2, error in
                    guard let error else {
                        done(.success(CardAnswer(data: data, status: UInt16(sw1) << 8 | UInt16(sw2))))
                        return
                    }
                    let why = Self.linkError(of: error)
                    // If the session has ended, iOS says why in a moment
                    // (`didInvalidateWithError`), which settles it. This is for
                    // if it never does.
                    self.queue.asyncAfter(deadline: .now() + (why == .Ended ? 2 : 0)) { done(.failure(why)) }
                }
            }
        }

        // MARK: What iOS says

        func tagReaderSessionDidBecomeActive(_ session: NFCTagReaderSession) {}

        func tagReaderSession(_ session: NFCTagReaderSession, didDetect tags: [NFCTag]) {
            guard !isOver, card == nil else { return }
            guard case .iso7816(let found)? = tags.first,
                CardChoice.isUsable(found: tags.count, selected: found.initialSelectedAID)
            else {
                // Two cards, or another kind: look again, until there's one.
                lookAgain(session)
                return
            }
            session.connect(to: tags[0]) { error in
                self.queue.async {
                    guard !self.isOver, self.card == nil else { return }
                    guard error == nil else {
                        self.lookAgain(session)
                        return
                    }
                    self.card = found
                    self.events?(.card)
                }
            }
        }

        private func lookAgain(_ session: NFCTagReaderSession) {
            queue.asyncAfter(deadline: .now() + 0.5) {
                guard !self.isOver, self.card == nil else { return }
                session.restartPolling()
            }
        }

        func tagReaderSession(_ session: NFCTagReaderSession, didInvalidateWithError error: Error) {
            let events = self.events
            self.events = nil
            isOver = true
            card = nil
            self.session = nil
            kept = nil
            events?(.ended(Self.outcome(of: error)))
        }

        /// Why the session ended. Anything not known is `failed`.
        static func outcome(of error: Error) -> CardOutcome {
            guard let error = error as? NFCReaderError else { return .failed }
            switch error.code {
            case .readerSessionInvalidationErrorUserCanceled: return .cancelled
            case .readerSessionInvalidationErrorSessionTimeout: return .timedOut
            case .readerSessionInvalidationErrorSystemIsBusy: return .busy
            case .readerErrorUnsupportedFeature: return .noNfc
            default: return .failed
            }
        }

        /// Why a command got no answer. Anything not known ends the link.
        static func linkError(of error: Error) -> CardLinkError {
            guard let error = error as? NFCReaderError else { return .Ended }
            switch error.code {
            case .readerTransceiveErrorTagConnectionLost, .readerTransceiveErrorRetryExceeded,
                .readerTransceiveErrorTagResponseError, .readerTransceiveErrorTagNotConnected:
                return .Moved
            default: return .Ended
            }
        }
    }
#else
    // The Mac, where only the tests run.

    struct NoReader: CardReader {
        var isAvailable: Bool { false }
        func newSession() -> ReadingSession { NoSession() }
    }

    final class NoSession: ReadingSession {
        func begin(message: String, events: @escaping (SessionEvent) -> Void) { events(.ended(.noNfc)) }
        func show(_ message: String) {}
        func transmit(_ command: Data, done: @escaping (Result<CardAnswer, CardLinkError>) -> Void) {
            done(.failure(.Ended))
        }
        func close(_ closing: Closing) {}
    }
#endif

// MARK: - The PIN

protocol PinSource {
    /// The PIN from the field on screen, which is emptied. Nil if there isn't
    /// exactly one field.
    func take() async -> PinNumbers?
}

#if os(iOS)
    struct PinFieldOnScreen: PinSource {
        func take() async -> PinNumbers? {
            await MainActor.run {
                let fields = PinTextField.onScreen.allObjects
                return fields.count == 1 ? fields[0].takeNumbers() : nil
            }
        }
    }
#else
    struct NoPinField: PinSource {
        func take() async -> PinNumbers? { nil }
    }
#endif

// MARK: - Leaving Satkeep

/// Leaving is going to the background, as for the app's lock. iOS's own sheet
/// and the passcode screen only make Satkeep inactive, which isn't leaving.
protocol Presence {
    func isAway() async -> Bool
    /// Waits while Satkeep is neither in front nor in the background, such as
    /// while iOS's sheet closes, but not for ever.
    func settle() async
    /// Calls `left` each time Satkeep is left, until what it returns is called.
    func watch(_ left: @escaping () -> Void) -> () -> Void
}

#if os(iOS)
    struct AppPresence: Presence {
        func isAway() async -> Bool {
            await MainActor.run { UIApplication.shared.applicationState == .background }
        }

        func settle() async {
            await FirstNotification.of(
                [UIApplication.didBecomeActiveNotification, UIApplication.didEnterBackgroundNotification], within: 5,
                unless: { UIApplication.shared.applicationState != .inactive })
        }

        func watch(_ left: @escaping () -> Void) -> () -> Void {
            let watcher = NotificationCenter.default.addObserver(
                forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: nil
            ) { _ in left() }
            return { NotificationCenter.default.removeObserver(watcher) }
        }
    }

    /// Waits for the first of some notifications, or for a time to pass. Not at
    /// all if `isSettled`, which is asked once it's listening, so nothing is
    /// missed in between.
    final class FirstNotification: @unchecked Sendable {
        private let lock = NSLock()
        private var waiting: CheckedContinuation<Void, Never>?
        private var watchers: [NSObjectProtocol] = []

        static func of(
            _ names: [Notification.Name], within seconds: Double,
            unless isSettled: @escaping @MainActor () -> Bool = { false }
        ) async {
            let first = FirstNotification()
            await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
                first.lock.withLock { first.waiting = continuation }
                let watchers = names.map {
                    NotificationCenter.default.addObserver(forName: $0, object: nil, queue: nil) { _ in first.finish() }
                }
                let isOver = first.lock.withLock { () -> Bool in
                    first.watchers = watchers
                    return first.waiting == nil
                }
                if isOver { first.finish() }
                Task { @MainActor in
                    if isSettled() { first.finish() }
                }
                DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { first.finish() }
            }
        }

        private func finish() {
            let (toWake, toStop) = lock.withLock {
                () -> (CheckedContinuation<Void, Never>?, [NSObjectProtocol]) in
                defer {
                    waiting = nil
                    watchers = []
                }
                return (waiting, watchers)
            }
            toStop.forEach { NotificationCenter.default.removeObserver($0) }
            toWake?.resume()
        }
    }
#else
    struct AlwaysHere: Presence {
        func isAway() async -> Bool { false }
        func settle() async {}
        func watch(_ left: @escaping () -> Void) -> () -> Void { return {} }
    }
#endif
