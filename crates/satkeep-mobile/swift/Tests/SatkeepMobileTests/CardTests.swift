import Foundation
import XCTest

@testable import SatkeepMobile

/// Reading a card, with stand-ins for NFC, the PIN field and leaving Satkeep:
/// the order of the steps, every outcome, and what's never done.
final class CardTests: XCTestCase {
    private let words = CardWords(ready: "ready", reading: "reading", done: "done", failed: "failed")
    /// Made up: Rust checks the real one, and nothing here reads it.
    private let key = CardKey(fingerprint: "00000001", savingsKey: "a public key")
    private let command = Data([0xB0, 0x3C, 0x00, 0x00])

    private let reader = TestReader()
    private let presence = TestPresence()
    private var session: TestSession { reader.session }

    /// Rust's part, made up: sends this many commands, then gives the key.
    private func calls(commands: Int = 1, _ got: @escaping (UInt64, UInt64) -> Void = { _, _ in }) -> CardCalls {
        CardCalls(
            key: { [key, command] link, first, second in
                got(first, second)
                for _ in 0..<commands { _ = try link.send(command: command) }
                return key
            },
            status: { [command] link in
                _ = try link.send(command: command)
                return CardStatus(version: "0.12-0.5", triesLeft: 5)
            }
        )
    }

    private func makeEngine(_ pins: TestPins, _ calls: CardCalls) -> CardEngine {
        CardEngine(reader: reader, pins: pins, presence: presence, calls: calls)
    }

    private func expect<T>(
        _ outcome: CardOutcome, triesLeft: UInt8? = nil, file: StaticString = #filePath, line: UInt = #line,
        _ body: () async throws -> T
    ) async {
        do {
            _ = try await body()
            XCTFail("it worked", file: file, line: line)
        } catch {
            XCTAssertEqual(
                error as? CardFailure, CardFailure(outcome: outcome, triesLeft: triesLeft), file: file, line: line)
        }
    }

    // MARK: It works

    func testAddingACardTakesEachStepInOrder() async throws {
        let pins = TestPins("1234567890")
        var got: [UInt64] = []
        let engine = makeEngine(pins, calls(commands: 2) { got = [$0, $1] })
        let keys = try await engine.addCard(words: words)
        XCTAssertEqual(keys, CardPublicKeys(fingerprint: key.fingerprint, savingsKey: key.savingsKey))
        XCTAssertEqual(
            session.steps,
            [.begin("ready"), .show("reading"), .sent(command), .sent(command), .close(.done("done"))])
        XCTAssertEqual(got, [0x3132_3334_3536_3738, 0x3930_0000_0000_0000])
        // The numbers are gone, and nothing still watches.
        XCTAssertNil(pins.typed?.take())
        XCTAssertEqual(presence.watching, 0)
    }

    func testCheckingACardTakesNoPin() async throws {
        let pins = TestPins("1234")
        let check = try await makeEngine(pins, calls()).checkCard(words: words)
        XCTAssertEqual(check, CardCheck(version: "0.12-0.5", triesLeft: 5))
        XCTAssertEqual(pins.takes, 0)
        XCTAssertEqual(pins.typed?.count, 4)
        XCTAssertEqual(session.closings, [.done("done")])
    }

    func testRustItselfReadsAStatusThroughTheSession() async throws {
        session.reply = {
            $0.first == 0x00
                ? .success(CardAnswer(data: Data(), status: 0x9000))
                : .success(CardAnswer(data: Data([0, 12, 0, 5, 3, 1, 5, 1, 0, 1, 1, 1, 0]), status: 0x9000))
        }
        let check = try await makeEngine(TestPins(nil), .rust).checkCard(words: words)
        XCTAssertEqual(check, CardCheck(version: "0.12-0.5", triesLeft: 3))
    }

    /// How the sheet looks when a card says no, with no wrong PIN: the same
    /// close as a real refusal, and nothing else is different from a check.
    func testShowingTheRefusedSheetTakesNoPin() async throws {
        let pins = TestPins("1234")
        let check = try await makeEngine(pins, calls()).showRefusedSheet(words: words)
        XCTAssertEqual(check, CardCheck(version: "0.12-0.5", triesLeft: 5))
        XCTAssertEqual(session.steps, [.begin("ready"), .show("reading"), .sent(command), .close(.refused)])
        XCTAssertEqual(pins.takes, 0)
        XCTAssertEqual(pins.typed?.count, 4)
    }

    /// The real library sends the card the same commands for both, and no
    /// more: which applet, then its status.
    func testRustItselfOnlyReadsTheStatusForTheRefusedSheet() async throws {
        var sent: [[Data]] = []
        for shows in [false, true] {
            let reader = TestReader()
            reader.session.reply = {
                $0.first == 0x00
                    ? .success(CardAnswer(data: Data(), status: 0x9000))
                    : .success(CardAnswer(data: Data([0, 12, 0, 5, 3, 1, 5, 1, 0, 1, 1, 1, 0]), status: 0x9000))
            }
            let engine = CardEngine(reader: reader, pins: TestPins(nil), presence: presence, calls: .rust)
            let check = try await shows ? engine.showRefusedSheet(words: words) : engine.checkCard(words: words)
            XCTAssertEqual(check, CardCheck(version: "0.12-0.5", triesLeft: 3))
            XCTAssertEqual(reader.session.closings, [shows ? .refused : .done("done")])
            sent.append(reader.session.sent)
        }
        XCTAssertEqual(sent[0].count, 2)
        XCTAssertEqual(sent[0], sent[1])
    }

    /// Rust takes the PIN's shape, then stops at a card with one try left.
    func testRustItselfTakesThePinAndRefusesTheLastTry() async {
        session.reply = {
            $0.first == 0x00
                ? .success(CardAnswer(data: Data(), status: 0x9000))
                : .success(CardAnswer(data: Data([0, 12, 0, 5, 1, 1, 5, 1, 0, 1, 1, 1, 0]), status: 0x9000))
        }
        await expect(.oneTryLeft) { try await makeEngine(TestPins("1234567890123456"), .rust).addCard(words: words) }
        XCTAssertEqual(session.sent.count, 2)
        XCTAssertEqual(session.closings, [.refused])
    }

    // MARK: Refused before the sheet

    func testMissingWordsAreRefused() async {
        let some = [
            CardWords(ready: "", reading: "b", done: "c", failed: "d"),
            CardWords(ready: "a", reading: "", done: "c", failed: "d"),
            CardWords(ready: "a", reading: "b", done: "", failed: "d"),
            CardWords(ready: "a", reading: "b", done: "c", failed: ""),
        ]
        for words in some {
            let pins = TestPins("1234")
            await expect(.failed) { try await makeEngine(pins, calls()).addCard(words: words) }
            await expect(.failed) { try await makeEngine(pins, calls()).checkCard(words: words) }
            await expect(.failed) { try await makeEngine(pins, calls()).showRefusedSheet(words: words) }
            XCTAssertEqual(pins.takes, 0)
        }
        XCTAssertEqual(reader.sessions, 0)
    }

    func testAShortPinOrNoFieldNeverShowsTheSheet() async {
        let short = TestPins("123")
        await expect(.pinShape) { try await makeEngine(short, calls()).addCard(words: words) }
        XCTAssertNil(short.typed?.take())
        await expect(.pinShape) { try await makeEngine(TestPins(""), calls()).addCard(words: words) }
        await expect(.failed) { try await makeEngine(TestPins(nil), calls()).addCard(words: words) }
        XCTAssertEqual(reader.sessions, 0)
    }

    func testAPhoneThatCantReadCards() async {
        reader.isAvailable = false
        let pins = TestPins("1234")
        await expect(.noNfc) { try await makeEngine(pins, calls()).addCard(words: words) }
        await expect(.noNfc) { try await makeEngine(pins, calls()).checkCard(words: words) }
        XCTAssertNil(pins.typed?.take())
        XCTAssertEqual(reader.sessions, 0)
    }

    /// The real calls, where there's no NFC and no field.
    func testTheRealCallsHereRefuse() async {
        XCTAssertFalse(SatkeepCard.available())
        await expect(.failed) { try await SatkeepCard.addCard(words: words) }
        await expect(.noNfc) { try await SatkeepCard.checkCardForTest(words: words) }
        await expect(.noNfc) { try await SatkeepCard.showRefusedSheetForTest(words: words) }
    }

    // MARK: Every outcome

    /// The card was read and said no: the sheet has no line, and never the
    /// failed one, which would send the owner to try again.
    func testTheCardSayingNoClosesTheSheetWithNoLine() async {
        await expectClosing(
            .refused,
            [
                (.NotSatochip, .notSatochip, nil), (.TooOld, .tooOld, nil), (.NotSetUp, .notSetUp, nil),
                (.NoSeed, .noSeed, nil), (.SecondFactor, .secondFactor, nil), (.Blocked, .blocked, nil),
                (.OneTryLeft, .oneTryLeft, nil), (.WrongPin(triesLeft: 4), .wrongPin, 4),
                (.WrongPin(triesLeft: nil), .wrongPin, nil),
            ])
    }

    func testAReadThatFailedKeepsTheFailedLine() async {
        await expectClosing(
            .failed("failed"),
            [
                (.Moved, .moved, nil), (.Ended, .ended, nil), (.BadAnswer, .badAnswer, nil),
                (.RandomFailed, .randomFailed, nil), (.Other, .other, nil), (.PinShape, .pinShape, nil),
            ])
    }

    /// Each refusal has its own outcome, from every call, and closes the sheet
    /// this way, once.
    private func expectClosing(_ closing: Closing, _ refusals: [(CardRefusal, CardOutcome, UInt8?)]) async {
        for (refusal, outcome, triesLeft) in refusals {
            let reader = TestReader()
            let pins = TestPins("1234")
            let refusing = CardCalls(key: { _, _, _ in throw refusal }, status: { _ in throw refusal })
            let engine = CardEngine(reader: reader, pins: pins, presence: presence, calls: refusing)
            await expect(outcome, triesLeft: triesLeft) { try await engine.addCard(words: words) }
            XCTAssertEqual(reader.session.closings, [closing], "\(outcome)")
            XCTAssertNil(pins.typed?.take())
            await expect(outcome, triesLeft: triesLeft) { try await engine.checkCard(words: words) }
            await expect(outcome, triesLeft: triesLeft) { try await engine.showRefusedSheet(words: words) }
            XCTAssertEqual(reader.session.closings, [closing, closing, closing], "\(outcome)")
        }
    }

    func testAnErrorNobodyExpectedIsFailed() async {
        struct Surprise: Error {}
        let surprising = CardCalls(key: { _, _, _ in throw Surprise() }, status: { _ in throw Surprise() })
        await expect(.failed) { try await makeEngine(TestPins("1234"), surprising).addCard(words: words) }
        XCTAssertEqual(session.closings, [.failed("failed")])
    }

    func testTheSheetEndingBeforeACardSaysWhy() async {
        for outcome in [CardOutcome.cancelled, .timedOut, .busy, .noNfc, .failed] {
            let reader = TestReader()
            reader.session.first = .ended(outcome)
            let pins = TestPins("1234")
            let engine = CardEngine(reader: reader, pins: pins, presence: presence, calls: calls())
            await expect(outcome) { try await engine.addCard(words: words) }
            // iOS closed it: nothing was sent, and nothing more is asked of it.
            XCTAssertEqual(reader.session.steps, [.begin("ready")])
            XCTAssertNil(pins.typed?.take())
        }
    }

    /// A card taken away can't leave the app stuck, and the reason is iOS's.
    func testTheSessionEndingEndsTheWaitForAnAnswer() async {
        session.reply = { _ in nil }
        session.onCommand = { [session] in session.tell(.ended(.timedOut)) }
        await expect(.timedOut) { try await makeEngine(TestPins("1234"), calls()).addCard(words: words) }
        XCTAssertEqual(session.sent.count, 1)
        XCTAssertEqual(session.closings, [])
    }

    func testACardMovedAway() async {
        session.reply = { _ in .failure(.Moved) }
        // Made-up Rust passes the link's own error on, which isn't a refusal.
        let moving = CardCalls(
            key: { [command] link, _, _ in
                do { _ = try link.send(command: command) } catch CardLinkError.Moved { throw CardRefusal.Moved }
                throw CardRefusal.Other
            },
            status: { _ in throw CardRefusal.Other }
        )
        await expect(.moved) { try await makeEngine(TestPins("1234"), moving).addCard(words: words) }
        XCTAssertEqual(session.closings, [.failed("failed")])
    }

    // MARK: Leaving Satkeep

    func testLeavingWhileLookingForACard() async {
        session.first = nil
        let engine = makeEngine(TestPins("1234"), calls())
        let adding = Task { await self.expect(.left) { try await engine.addCard(words: self.words) } }
        await waitUntil { !session.steps.isEmpty }
        presence.leave()
        await adding.value
        XCTAssertEqual(session.steps, [.begin("ready"), .close(.quietly)])
    }

    func testLeavingWhileTheCardIsRead() async {
        session.reply = { _ in nil }
        session.onCommand = { [presence] in presence.leave() }
        // Made-up Rust that carries on after an error, which the real one
        // doesn't.
        let finished = expectation(description: "Rust's call is over")
        let stubborn = CardCalls(
            key: { [key, command] link, _, _ in
                defer { finished.fulfill() }
                for _ in 0..<3 { _ = try? link.send(command: command) }
                return key
            },
            status: { _ in throw CardRefusal.Other }
        )
        await expect(.left) { try await makeEngine(TestPins("1234"), stubborn).addCard(words: words) }
        await fulfillment(of: [finished], timeout: 10)
        // The rest was never sent, even after a late answer.
        session.answerHeld(.success(CardAnswer(data: Data(), status: 0x9000)))
        XCTAssertEqual(session.sent.count, 1)
        XCTAssertEqual(session.closings, [.quietly])
    }

    func testLeavingBeforeTheSheetShows() async {
        presence.answer([true])
        let pins = TestPins("1234")
        await expect(.left) { try await makeEngine(pins, calls()).addCard(words: words) }
        XCTAssertEqual(session.steps, [.close(.quietly)])
        XCTAssertNil(pins.typed?.take())
    }

    func testLeavingAfterTheKeyWasReadStillGivesNothing() async {
        presence.answer([false, true])
        await expect(.left) { try await makeEngine(TestPins("1234"), calls()).addCard(words: words) }
        XCTAssertEqual(session.closings, [.done("done")])
    }

    /// The side button: iOS ends the session while Satkeep is only inactive,
    /// and a moment later it's in the background.
    func testLeavingJustAfterTheResultStillGivesNothing() async {
        presence.whileSettling = { [presence] in presence.leave() }
        await expect(.left) { try await makeEngine(TestPins("1234"), calls()).addCard(words: words) }
        session.first = .ended(.failed)
        await expect(.left) { try await makeEngine(TestPins("1234"), calls()).addCard(words: words) }
        presence.whileSettling = {}
    }

    /// iOS can end the session before Satkeep hears that it was left.
    func testLeavingWinsOverWhyTheSessionEnded() async {
        session.first = .ended(.failed)
        presence.answer([false, true])
        await expect(.left) { try await makeEngine(TestPins("1234"), calls()).addCard(words: words) }
    }

    // MARK: One at a time

    func testASecondCallWhileOneRunsChangesNothing() async throws {
        session.first = nil
        let pins = TestPins("1234")
        let engine = makeEngine(pins, calls())
        let adding = Task { try await engine.addCard(words: self.words) }
        await waitUntil { !session.steps.isEmpty }
        await expect(.failed) { try await engine.addCard(words: words) }
        await expect(.failed) { try await engine.checkCard(words: words) }
        await expect(.failed) { try await engine.showRefusedSheet(words: words) }
        XCTAssertEqual(pins.takes, 1)
        XCTAssertEqual(session.steps, [.begin("ready")])
        // The first goes on, and then there's room for another.
        session.tell(.card)
        let keys = try await adding.value
        XCTAssertEqual(keys.fingerprint, key.fingerprint)
        session.first = .card
        _ = try await engine.checkCard(words: words)
    }

    func testASecondCardIsIgnored() async throws {
        let session = self.session
        var asked = 0
        session.onCommand = { session.tell(.card) }
        _ = try await makeEngine(TestPins("1234"), calls { _, _ in asked += 1 }).addCard(words: words)
        XCTAssertEqual(asked, 1)
        XCTAssertEqual(session.sent.count, 1)
    }

    func testOnlyASatochipAloneIsUsable() {
        XCTAssertTrue(CardChoice.isUsable(found: 1, selected: "5361746F43686970"))
        XCTAssertTrue(CardChoice.isUsable(found: 1, selected: "5361746f43686970"))
        for (found, selected) in [(2, "5361746F43686970"), (0, "5361746F43686970"), (1, "A0000000041010"), (1, ""), (1, nil)] {
            XCTAssertFalse(CardChoice.isUsable(found: found, selected: selected))
        }
        XCTAssertEqual(Data("SatoChip".utf8).map { String(format: "%02X", $0) }.joined(), CardChoice.satochip)
    }

    // MARK: The link

    func testABrokenLinkSendsNothingMore() {
        for why in [CardLinkError.Moved, .Ended] {
            let session = TestSession()
            session.reply = { _ in .failure(why) }
            let link = SessionLink(session)
            for _ in 0..<2 {
                XCTAssertThrowsError(try link.send(command: command)) { XCTAssertEqual($0 as? CardLinkError, why) }
            }
            XCTAssertEqual(session.sent.count, 1)
        }
        let session = TestSession()
        let link = SessionLink(session)
        link.end()
        XCTAssertThrowsError(try link.send(command: command)) { XCTAssertEqual($0 as? CardLinkError, .Ended) }
        XCTAssertEqual(session.sent, [])
    }

    /// Two commands at once can't tell whose answer is whose, so both stop.
    func testTwoCommandsAtOnceBreakTheLink() async {
        let session = TestSession()
        session.reply = { _ in nil }
        let link = SessionLink(session)
        let command = self.command
        let first = expectation(description: "the first stops")
        DispatchQueue.global().async {
            // Not XCTAssertThrowsError: a `try` in here makes Swift take the
            // whole block for one that throws.
            let answer = try? link.send(command: command)
            XCTAssertNil(answer)
            first.fulfill()
        }
        await waitUntil { !session.sent.isEmpty }
        XCTAssertThrowsError(try link.send(command: command))
        await fulfillment(of: [first], timeout: 10)
        XCTAssertEqual(session.sent.count, 1)
    }

    func testAnAnswerToAnEarlierCommandIsntTaken() throws {
        var earlier: ((Result<CardAnswer, CardLinkError>) -> Void)?
        let repeating = RepeatingSession { command, done in
            // The second command first hears the first one's answer again.
            earlier?(.success(CardAnswer(data: Data([1]), status: 0x9000)))
            done(.success(CardAnswer(data: command, status: 0x9000)))
            earlier = done
        }
        let link = SessionLink(repeating)
        XCTAssertEqual(try link.send(command: Data([7])).data, Data([7]))
        XCTAssertEqual(try link.send(command: Data([8])).data, Data([8]))
    }

    // MARK: The PIN's numbers

    func testThePinsNumbers() {
        let pin = PinNumbers()
        XCTAssertNil(pin.take())
        for digit in "12345678901234567".utf8 { _ = pin.append(digit) }
        // The 17th didn't fit.
        XCTAssertEqual(pin.count, 16)
        pin.removeLast(6)
        XCTAssertEqual(pin.count, 10)
        XCTAssertFalse(pin.append(UInt8(ascii: "a")))
        XCTAssertFalse(pin.append(0))
        let taken = pin.take()
        XCTAssertEqual(taken?.0, 0x3132_3334_3536_3738)
        XCTAssertEqual(taken?.1, 0x3930_0000_0000_0000)
        // Once.
        XCTAssertNil(pin.take())
        XCTAssertEqual(pin.count, 0)
    }

    func testDeletingAndWipingLeaveNothingBehind() {
        let pin = numbers("123456789")
        pin.removeLast(100)
        XCTAssertEqual(pin.count, 0)
        _ = pin.append(UInt8(ascii: "7"))
        let taken = pin.take()
        XCTAssertEqual(taken?.0, 0x3700_0000_0000_0000)
        XCTAssertEqual(taken?.1, 0)
        let wiped = numbers("1234")
        wiped.wipe()
        XCTAssertNil(wiped.take())
    }

    func testPrintingTheNumbersShowsNothing() {
        let pin = numbers("1234")
        XCTAssertEqual(Mirror(reflecting: pin).children.count, 0)
        var dumped = ""
        dump(pin, to: &dumped)
        for shown in [dumped, String(describing: pin), String(reflecting: pin)] {
            XCTAssertFalse(shown.contains("1234"))
            // As one number, which is how it's kept.
            XCTAssertFalse(shown.contains(String(UInt64(0x3132_3334_0000_0000))))
        }
    }

    // MARK: Waiting

    private func waitUntil(_ met: () -> Bool, file: StaticString = #filePath, line: UInt = #line) async {
        for _ in 0..<1000 where !met() { try? await Task.sleep(nanoseconds: 10_000_000) }
        XCTAssertTrue(met(), "it never happened", file: file, line: line)
    }
}

/// A session whose answers the test gives by hand.
private final class RepeatingSession: ReadingSession {
    private let answer: (Data, @escaping (Result<CardAnswer, CardLinkError>) -> Void) -> Void

    init(_ answer: @escaping (Data, @escaping (Result<CardAnswer, CardLinkError>) -> Void) -> Void) {
        self.answer = answer
    }

    func begin(message: String, events: @escaping (SessionEvent) -> Void) {}
    func show(_ message: String) {}
    func close(_ closing: Closing) {}
    func transmit(_ command: Data, done: @escaping (Result<CardAnswer, CardLinkError>) -> Void) {
        answer(command, done)
    }
}
