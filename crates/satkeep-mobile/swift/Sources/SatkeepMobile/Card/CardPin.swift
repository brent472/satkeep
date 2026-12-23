import Foundation

/// A card PIN as it's typed: only ever two numbers, never text. They're the
/// digits as Rust takes them, big-endian and in order, with zeros after the
/// last.
///
/// They're given out once, to the call that sends them, and wiped then. They're
/// also wiped when emptied or let go. What's left is copies in registers and on
/// the stack, which can't be wiped and are short-lived.
final class PinNumbers: CustomReflectable, @unchecked Sendable {
    /// What a card takes.
    static let shortest = 4
    static let longest = 16

    // The owner can leave while the card's queue is about to take them.
    private let lock = NSLock()
    private var first: UInt64 = 0
    private var second: UInt64 = 0
    private var digits = 0

    deinit { wipe() }

    /// Printing it, or looking inside it, shows nothing.
    var customMirror: Mirror {
        Mirror(self, children: [:], ancestorRepresentation: .suppressed)
    }

    var count: Int {
        lock.withLock { digits }
    }

    /// Adds one digit. False, with nothing changed, for anything but an ASCII
    /// digit, or when it's full.
    func append(_ digit: UInt8) -> Bool {
        lock.withLock {
            guard (UInt8(ascii: "0")...UInt8(ascii: "9")).contains(digit), digits < Self.longest else { return false }
            let place = UInt64(digit) << Self.shift(digits)
            if digits < 8 { first |= place } else { second |= place }
            digits += 1
            return true
        }
    }

    func removeLast(_ number: Int) {
        lock.withLock {
            for _ in 0..<max(0, min(number, digits)) {
                digits -= 1
                let kept = ~(UInt64(0xFF) << Self.shift(digits))
                if digits < 8 { first &= kept } else { second &= kept }
            }
        }
    }

    /// The numbers, once. Nil if they were taken or wiped, or none was typed.
    func take() -> (UInt64, UInt64)? {
        lock.withLock {
            guard digits > 0 else { return nil }
            let numbers = (first, second)
            wipeLocked()
            return numbers
        }
    }

    func wipe() {
        lock.withLock { wipeLocked() }
    }

    /// `memset_s`, because the compiler may leave out a plain write that
    /// nothing reads.
    private func wipeLocked() {
        withUnsafeMutableBytes(of: &first) { _ = memset_s($0.baseAddress, $0.count, 0, $0.count) }
        withUnsafeMutableBytes(of: &second) { _ = memset_s($0.baseAddress, $0.count, 0, $0.count) }
        digits = 0
    }

    private static func shift(_ place: Int) -> UInt64 {
        UInt64(56 - 8 * (place % 8))
    }
}
