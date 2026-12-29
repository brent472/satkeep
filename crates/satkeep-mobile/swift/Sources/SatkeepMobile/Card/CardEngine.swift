import Foundation

/// The steps behind `SatkeepCard`, with NFC, the PIN field, leaving Satkeep
/// and Rust's calls passed in, so the tests can put stand-ins in their place.
final class CardEngine: @unchecked Sendable {
    let reader: CardReader
    let pins: PinSource
    let presence: Presence
    let calls: CardCalls

    init(reader: CardReader, pins: PinSource, presence: Presence, calls: CardCalls = .rust) {
        self.reader = reader
        self.pins = pins
        self.presence = presence
        self.calls = calls
    }

    #if os(iOS)
        static let real = CardEngine(reader: NFCReader(), pins: PinFieldOnScreen(), presence: AppPresence())
    #else
        static let real = CardEngine(reader: NoReader(), pins: NoPinField(), presence: AlwaysHere())
    #endif

    // MARK: The two calls

    func addCard(words: CardWords) async throws -> CardPublicKeys {
        guard words.areAllThere, start() else { throw CardFailure(.failed) }
        defer { stop() }
        guard let pin = await pins.take() else { throw CardFailure(.failed) }
        // Whatever happens, this PIN is never used again.
        defer { pin.wipe() }
        // Rust checks it too, but only once a card is there.
        guard pin.count >= PinNumbers.shortest else { throw CardFailure(.pinShape) }
        let key = try await read(words, .done(words.done), over: pin.wipe) { [calls] link in
            guard let numbers = pin.take() else { throw CardFailure(.failed) }
            return try calls.key(link, numbers.0, numbers.1)
        }
        return CardPublicKeys(fingerprint: key.fingerprint, savingsKey: key.savingsKey)
    }

    func checkCard(words: CardWords) async throws -> CardCheck {
        try await status(words, .done(words.done))
    }

    func showRefusedSheet(words: CardWords) async throws -> CardCheck {
        try await status(words, .refused)
    }

    /// The card's status, with no PIN. `closing` is how the sheet closes once
    /// it has been read.
    private func status(_ words: CardWords, _ closing: Closing) async throws -> CardCheck {
        guard words.areAllThere, start() else { throw CardFailure(.failed) }
        defer { stop() }
        let status = try await read(words, closing) { [calls] link in try calls.status(link) }
        return CardCheck(version: status.version, triesLeft: status.triesLeft)
    }

    /// One session, one card, one call to Rust. `closing` is how the sheet
    /// closes if that works. `over` is called as soon as the session has its
    /// result.
    private func read<T>(
        _ words: CardWords, _ closing: Closing, over: () -> Void = {}, _ call: @escaping (CardLink) throws -> T
    ) async throws -> T {
        guard reader.isAvailable else { throw CardFailure(.noNfc) }
        let reading = CardReading(session: reader.newSession(), words: words, closing: closing, call: call)
        // Watched from before the first look, so leaving is never missed.
        let stopWatching = presence.watch { reading.leave() }
        defer { stopWatching() }
        if await presence.isAway() { reading.leave() }
        let result = await reading.result()
        over()
        // Leaving wins, even if the key was already read, or iOS ended the
        // session first because of it: on the way out, Satkeep is inactive for
        // a moment before it's in the background.
        await presence.settle()
        if await presence.isAway() { reading.leave() }
        if reading.hasLeft { throw CardFailure(.left) }
        return try result.get()
    }

    // MARK: One at a time

    /// A second call while one runs, such as a double tap, is `failed`. It
    /// takes no PIN and changes nothing.
    private let running = NSLock()
    private var isRunning = false

    private func start() -> Bool {
        running.withLock {
            if isRunning { return false }
            isRunning = true
            return true
        }
    }

    private func stop() {
        running.withLock { isRunning = false }
    }
}

/// Rust's two card calls.
struct CardCalls {
    var key: (CardLink, UInt64, UInt64) throws -> CardKey
    var status: (CardLink) throws -> CardStatus

    static let rust = CardCalls(
        key: { try cardKey(link: $0, pin0: $1, pin1: $2) },
        status: { try cardStatus(link: $0) }
    )
}

/// Rust waits for each of the card's answers, so its calls run here, never on
/// the main thread.
private let cardQueue = DispatchQueue(label: "satkeep.card", qos: .userInitiated)

/// One use of iOS's sheet, from asking for a card to its one result.
final class CardReading<T>: @unchecked Sendable {
    private let session: ReadingSession
    private let words: CardWords
    /// How the sheet closes if the call works.
    private let closing: Closing
    private let call: (CardLink) throws -> T

    private let lock = NSLock()
    private var finished: Result<T, Error>?
    private var waiting: CheckedContinuation<Result<T, Error>, Never>?
    private var link: SessionLink?
    private var left = false

    init(
        session: ReadingSession, words: CardWords, closing: Closing, call: @escaping (CardLink) throws -> T
    ) {
        self.session = session
        self.words = words
        self.closing = closing
        self.call = call
    }

    var hasLeft: Bool {
        lock.withLock { left }
    }

    /// Shows the sheet, and waits for the first thing that settles it. Call
    /// it once.
    func result() async -> Result<T, Error> {
        await withCheckedContinuation { continuation in
            let already = lock.withLock { () -> Result<T, Error>? in
                if finished == nil { waiting = continuation }
                return finished
            }
            if let already {
                continuation.resume(returning: already)
                return
            }
            // The session keeps this, and so `self`, until it's over.
            session.begin(message: words.ready) { event in self.handle(event) }
        }
    }

    private func handle(_ event: SessionEvent) {
        switch event {
        case .card: start()
        case .ended(let outcome): finish(.failure(CardFailure(outcome)), nil)
        }
    }

    /// The first card found. A second is ignored: one session, one card.
    private func start() {
        let link = lock.withLock { () -> SessionLink? in
            guard finished == nil, self.link == nil else { return nil }
            let link = SessionLink(session)
            self.link = link
            return link
        }
        guard let link else { return }
        session.show(words.reading)
        cardQueue.async {
            do {
                self.finish(.success(try self.call(link)), self.closing)
            } catch {
                let failure = CardFailure(error)
                self.finish(.failure(failure), failure.outcome.isTheCardsNo ? .refused : .failed(self.words.failed))
            }
        }
    }

    /// Satkeep was left: the session ends at once, and nothing it gave counts.
    func leave() {
        lock.withLock { left = true }
        finish(.failure(CardFailure(.left)), .quietly)
    }

    /// Only the first one counts. `closing` is how to close the sheet, or nil
    /// if iOS already has.
    private func finish(_ result: Result<T, Error>, _ closing: Closing?) {
        let (isFirst, toWake, link) = lock.withLock {
            () -> (Bool, CheckedContinuation<Result<T, Error>, Never>?, SessionLink?) in
            guard finished == nil else { return (false, nil, nil) }
            finished = result
            defer { waiting = nil }
            return (true, waiting, self.link)
        }
        guard isFirst else { return }
        // Rust may still be waiting for an answer that won't come.
        link?.end()
        if let closing { session.close(closing) }
        toWake?.resume(returning: result)
    }
}

/// The session as Rust's link to one card, for one call. Rust asks from the
/// card's queue and waits there for each answer.
///
/// One command at a time, and once it's broken it stays broken: nothing more
/// is sent on it.
final class SessionLink: CardLink, @unchecked Sendable {
    private let session: ReadingSession
    private let condition = NSCondition()
    private var broke: CardLinkError?
    private var isSending = false
    /// Which command is waiting, so a late answer to another isn't taken.
    private var number = 0
    private var answer: CardAnswer?

    init(_ session: ReadingSession) {
        self.session = session
    }

    func send(command: Data) throws -> CardAnswer {
        condition.lock()
        defer { condition.unlock() }
        // Two at once can't tell whose answer is whose.
        if isSending { over(.Ended) }
        if let broke { throw broke }
        isSending = true
        defer { isSending = false }
        answer = nil
        number += 1
        let mine = number

        // Not while holding the lock: the answer may come at once.
        condition.unlock()
        session.transmit(command) { self.receive($0, to: mine) }
        condition.lock()

        while answer == nil, broke == nil { condition.wait() }
        if let broke { throw broke }
        guard let answer else { throw CardLinkError.Ended }
        self.answer = nil
        return answer
    }

    private func receive(_ result: Result<CardAnswer, CardLinkError>, to asked: Int) {
        condition.lock()
        defer { condition.unlock() }
        guard asked == number, isSending, answer == nil else { return }
        switch result {
        case .success(let given): answer = given
        case .failure(let why): over(why)
        }
        condition.broadcast()
    }

    /// Nothing more will come, so nothing waits.
    func end() {
        condition.lock()
        defer { condition.unlock() }
        over(.Ended)
    }

    /// With the lock held. The first reason is the one kept.
    private func over(_ why: CardLinkError) {
        if broke == nil { broke = why }
        condition.broadcast()
    }
}

// MARK: - Outcomes

extension CardOutcome {
    /// The card was read, and it or its status says no. The sheet then closes
    /// with no line, and the app's screen says why (Section 19, "the card said
    /// no"). Every name is listed, so a new one has to be put on a side.
    var isTheCardsNo: Bool {
        switch self {
        case .wrongPin, .oneTryLeft, .blocked, .notSatochip, .tooOld, .notSetUp, .noSeed, .secondFactor:
            return true
        case .moved, .ended, .badAnswer, .randomFailed, .other, .pinShape,
            .cancelled, .timedOut, .noNfc, .busy, .left, .failed:
            return false
        }
    }
}

extension CardFailure {
    init(_ outcome: CardOutcome) {
        self.init(outcome: outcome, triesLeft: nil)
    }

    /// Anything not known is `failed`, never a success.
    init(_ error: Error) {
        if let failure = error as? CardFailure {
            self = failure
            return
        }
        guard let refusal = error as? CardRefusal else {
            self.init(.failed)
            return
        }
        switch refusal {
        case .PinShape: self.init(.pinShape)
        case .NotSatochip: self.init(.notSatochip)
        case .TooOld: self.init(.tooOld)
        case .NotSetUp: self.init(.notSetUp)
        case .NoSeed: self.init(.noSeed)
        case .SecondFactor: self.init(.secondFactor)
        case .Blocked: self.init(.blocked)
        case .OneTryLeft: self.init(.oneTryLeft)
        case .WrongPin(let triesLeft): self.init(outcome: .wrongPin, triesLeft: triesLeft)
        case .Moved: self.init(.moved)
        case .Ended: self.init(.ended)
        case .BadAnswer: self.init(.badAnswer)
        case .RandomFailed: self.init(.randomFailed)
        case .Other: self.init(.other)
        }
    }
}
