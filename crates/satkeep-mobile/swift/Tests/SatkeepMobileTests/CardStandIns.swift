import Foundation

@testable import SatkeepMobile

// Stand-ins for NFC, the PIN field and leaving Satkeep, for the tests only.
// Rust's side with a working card is tested in Rust, on the simulated card
// (tests/card.rs).

/// iOS's session and sheet. Keeps everything asked of it, in order.
final class TestSession: ReadingSession, @unchecked Sendable {
    enum Step: Equatable {
        case begin(String)
        case show(String)
        case sent(Data)
        case close(Closing)
    }

    private let lock = NSLock()
    private var kept: [Step] = []
    private var events: ((SessionEvent) -> Void)?
    private var held: [(Result<CardAnswer, CardLinkError>) -> Void] = []

    /// What it finds as soon as it begins.
    var first: SessionEvent? = .card
    /// Answers each command. Nil leaves Rust waiting.
    var reply: (Data) -> Result<CardAnswer, CardLinkError>? = { _ in .success(CardAnswer(data: Data(), status: 0x9000)) }
    /// Runs after each command is kept, before any answer.
    var onCommand: () -> Void = {}

    var steps: [Step] { lock.withLock { kept } }
    var sent: [Data] {
        steps.compactMap { if case .sent(let command) = $0 { return command } else { return nil } }
    }
    var closings: [Closing] {
        steps.compactMap { if case .close(let closing) = $0 { return closing } else { return nil } }
    }

    func begin(message: String, events: @escaping (SessionEvent) -> Void) {
        lock.withLock {
            kept.append(.begin(message))
            self.events = events
        }
        if let first { tell(first) }
    }

    func show(_ message: String) {
        lock.withLock { kept.append(.show(message)) }
    }

    func transmit(_ command: Data, done: @escaping (Result<CardAnswer, CardLinkError>) -> Void) {
        lock.withLock { kept.append(.sent(command)) }
        onCommand()
        if let answer = reply(command) {
            done(answer)
        } else {
            lock.withLock { held.append(done) }
        }
    }

    func close(_ closing: Closing) {
        lock.withLock {
            kept.append(.close(closing))
            events = nil
        }
    }

    /// iOS says something.
    func tell(_ event: SessionEvent) {
        let events = lock.withLock { self.events }
        events?(event)
    }

    /// Answers a command left waiting, however late.
    func answerHeld(_ answer: Result<CardAnswer, CardLinkError>) {
        let waiting = lock.withLock { () -> [(Result<CardAnswer, CardLinkError>) -> Void] in
            defer { held = [] }
            return held
        }
        waiting.forEach { $0(answer) }
    }
}

final class TestReader: CardReader {
    var isAvailable = true
    let session = TestSession()
    private(set) var sessions = 0

    func newSession() -> ReadingSession {
        sessions += 1
        return session
    }
}

/// The field on screen, with this PIN typed. Nil is no field.
final class TestPins: PinSource {
    var typed: PinNumbers?
    private(set) var takes = 0

    init(_ digits: String?) {
        typed = digits.map(numbers(_:))
    }

    func take() async -> PinNumbers? {
        takes += 1
        return typed
    }
}

final class TestPresence: Presence, @unchecked Sendable {
    private let lock = NSLock()
    private var watchers: [Int: () -> Void] = [:]
    private var next = 0
    private var answers: [Bool] = []

    /// What the next questions get, in order. After that, not away.
    func answer(_ answers: [Bool]) {
        lock.withLock { self.answers = answers }
    }

    var watching: Int { lock.withLock { watchers.count } }

    func isAway() async -> Bool {
        lock.withLock { answers.isEmpty ? false : answers.removeFirst() }
    }

    /// What happens while Satkeep is between the front and the background.
    var whileSettling: () -> Void = {}

    func settle() async {
        whileSettling()
    }

    func watch(_ left: @escaping () -> Void) -> () -> Void {
        let mine = lock.withLock { () -> Int in
            next += 1
            watchers[next] = left
            return next
        }
        return { self.lock.withLock { self.watchers[mine] = nil } }
    }

    /// Satkeep goes to the background.
    func leave() {
        let told = lock.withLock { Array(watchers.values) }
        told.forEach { $0() }
    }
}

func numbers(_ digits: String) -> PinNumbers {
    let numbers = PinNumbers()
    digits.utf8.forEach { _ = numbers.append($0) }
    return numbers
}
