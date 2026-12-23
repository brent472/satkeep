import Foundation
import XCTest

@testable import SatkeepMobile

/// The link that Swift makes and Rust calls, across the real boundary: the
/// bytes and the status arrive whole both ways, each way it breaks has its own
/// name, and the link is let go afterwards. No real card, and no NFC. What the
/// card calls do with a working card is tested in Rust, on the simulated card
/// (tests/card.rs).
final class CardLinkTests: XCTestCase {
    private struct Surprise: Error {}

    /// Answers each command in turn from a list, and keeps what it was sent.
    private final class ListedAnswers: CardLink, @unchecked Sendable {
        private let lock = NSLock()
        private var answers: [Result<CardAnswer, Error>]
        private var commands: [Data] = []

        init(_ answers: [Result<CardAnswer, Error>]) {
            self.answers = answers
        }

        var sent: [Data] {
            lock.lock()
            defer { lock.unlock() }
            return commands
        }

        func send(command: Data) throws -> CardAnswer {
            lock.lock()
            defer { lock.unlock() }
            commands.append(command)
            guard !answers.isEmpty else { throw Surprise() }
            return try answers.removeFirst().get()
        }
    }

    private let select = Data([0x00, 0xA4, 0x04, 0x00, 0x08] + Array("SatoChip".utf8))
    private let getStatus = Data([0xB0, 0x3C, 0x00, 0x00])
    /// "1234", as the two numbers.
    private let pin: (UInt64, UInt64) = (0x3132_3334_0000_0000, 0)

    private func answer(_ data: [UInt8] = [], _ status: UInt16 = 0x9000) -> Result<CardAnswer, Error> {
        .success(CardAnswer(data: Data(data), status: status))
    }

    /// A set-up, seeded card's status, with this many tries.
    private func status(tries: UInt8) -> Result<CardAnswer, Error> {
        answer([0, 12, 0, 5, tries, 1, 5, 1, 0, 1, 1, 1, 0])
    }

    private func expect<T>(
        _ expected: CardRefusal, file: StaticString = #filePath, line: UInt = #line, _ body: () throws -> T
    ) {
        XCTAssertThrowsError(try body(), file: file, line: line) {
            XCTAssertEqual($0 as? CardRefusal, expected, file: file, line: line)
        }
    }

    func testCommandsAndAnswersCrossWhole() throws {
        let link = ListedAnswers([answer(), status(tries: 5)])
        XCTAssertEqual(try cardStatus(link: link), CardStatus(version: "0.12-0.5", triesLeft: 5))
        XCTAssertEqual(link.sent, [select, getStatus])
    }

    func testTheStatusBytesCrossWhole() {
        let link = ListedAnswers([answer([], 0x6A82)])
        expect(.NotSatochip) { try cardStatus(link: link) }
        expect(.NotSetUp) { try cardStatus(link: ListedAnswers([answer(), answer([], 0x9C04)])) }
        XCTAssertEqual(link.sent, [select])
    }

    func testEachWayTheLinkBreaksHasItsOwnName() {
        let cases: [(CardLinkError, CardRefusal)] = [(.Moved, .Moved), (.Ended, .Ended)]
        for (why, refusal) in cases {
            let first = ListedAnswers([.failure(why), answer()])
            expect(refusal) { try cardStatus(link: first) }
            XCTAssertEqual(first.sent.count, 1)
            let second = ListedAnswers([answer(), .failure(why), answer()])
            expect(refusal) { try cardKey(link: second, pin0: pin.0, pin1: pin.1) }
            XCTAssertEqual(second.sent.count, 2)
        }
    }

    func testAnErrorNobodyExpectedEndsTheLink() {
        let link = ListedAnswers([.failure(Surprise()), answer()])
        expect(.Ended) { try cardStatus(link: link) }
        XCTAssertEqual(link.sent.count, 1)
    }

    func testAPinOfTheWrongShapeSendsNothing() {
        let link = ListedAnswers([])
        // "123", then "1234" at the wrong end, then nothing.
        let shapes: [(UInt64, UInt64)] = [(0x3132_3300_0000_0000, 0), (0x3132_3334, 0), (0, 0)]
        for (pin0, pin1) in shapes {
            expect(.PinShape) { try cardKey(link: link, pin0: pin0, pin1: pin1) }
        }
        XCTAssertEqual(link.sent, [])
    }

    func testWithOneTryLeftOrNoneThePinIsntSent() {
        let cases: [(UInt8, CardRefusal)] = [(1, .OneTryLeft), (0, .Blocked)]
        for (tries, refusal) in cases {
            let link = ListedAnswers([answer(), status(tries: tries)])
            expect(refusal) { try cardKey(link: link, pin0: pin.0, pin1: pin.1) }
            XCTAssertEqual(link.sent, [select, getStatus])
        }
    }

    func testTheLinkIsLetGoAfterACall() {
        weak var gone: ListedAnswers?
        do {
            let link = ListedAnswers([answer(), status(tries: 5)])
            gone = link
            XCTAssertNoThrow(try cardStatus(link: link))
        }
        XCTAssertNil(gone)
    }
}
