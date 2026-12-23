#if os(iOS)
    import CoreNFC
    import UIKit
    import XCTest

    @testable import SatkeepMobile

    /// The PIN field on an iPhone simulator: how digits get in, and that
    /// nothing else does. Each rule is also run on an ordinary password field,
    /// which must break it, so a check that can't fail isn't counted.
    ///
    /// Whether iOS itself offers AutoFill, a menu, dictation or to save the PIN
    /// can only be seen on a real iPhone (private app repo, docs/app-card.md).
    @MainActor
    final class CardPinFieldTests: XCTestCase {
        private func ordinary() -> UITextField {
            let field = UITextField()
            field.isSecureTextEntry = true
            field.keyboardType = .numberPad
            return field
        }

        /// What iOS does when a key is pressed: asks the delegate. Whether the
        /// field would then put the text in itself.
        @discardableResult
        private func press(_ text: String, into field: UITextField, at range: NSRange? = nil) -> Bool {
            let end = NSRange(location: field.text?.count ?? 0, length: 0)
            return field.delegate?.textField?(field, shouldChangeCharactersIn: range ?? end, replacementString: text)
                ?? true
        }

        private func typed(_ digits: String) -> PinTextField {
            let field = PinTextField()
            digits.forEach { press(String($0), into: field) }
            return field
        }

        /// What's in it, by taking it: the digits as text, for these tests only.
        private func contents(_ field: PinTextField) -> String {
            guard let (first, second) = field.takeNumbers().take() else { return "" }
            let bytes = [first, second].flatMap { (number: UInt64) -> [UInt8] in
                (0..<8).map { UInt8(truncatingIfNeeded: number >> UInt64(56 - 8 * $0)) }
            }
            return String(decoding: bytes.filter { $0 != 0 }, as: UTF8.self)
        }

        // MARK: Typing

        func testDigitsGoInOneAtATimeAndComeOutOfTheEnd() {
            XCTAssertEqual(contents(typed("2580")), "2580")
            let field = typed("25809")
            press("", into: field, at: NSRange(location: 4, length: 1))
            press("1", into: field)
            XCTAssertEqual(contents(field), "25801")
            // Taken once, and then it's empty.
            XCTAssertEqual(contents(field), "")
            XCTAssertEqual(field.text, "")
        }

        func testTheFieldNeverHoldsTheDigits() {
            let field = typed("2580")
            XCTAssertEqual(field.text, "0000")
            XCTAssertFalse(press("9", into: field))
            XCTAssertEqual(field.text, "00000")
            // An ordinary field keeps what's typed.
            XCTAssertTrue(press("9", into: ordinary()))
        }

        func testSeveralDigitsAtOnceAreRefused() {
            let field = typed("12")
            for text in ["34", "3456", "123456"] {
                press(text, into: field)
                field.insertText(text)
                field.replace(field.textRange(from: field.endOfDocument, to: field.endOfDocument)!, withText: text)
                field.setMarkedText(text, selectedRange: NSRange(location: 0, length: 0))
                field.text = text
                field.sendActions(for: .editingChanged)
                XCTAssertEqual(field.text, "00")
            }
            XCTAssertFalse(field.isReady)
            XCTAssertEqual(contents(field), "12")
            XCTAssertTrue(press("3456", into: ordinary()))
        }

        func testAnythingButADigitIsRefused() {
            let field = typed("12")
            for text in ["a", " ", "\n", "-", ".", "٣", "３", "½", "🙂"] {
                XCTAssertFalse(press(text, into: field))
                field.insertText(text)
                XCTAssertTrue(press(text, into: ordinary()))
            }
            XCTAssertEqual(contents(field), "12")
        }

        func testNoMoreThan16Digits() {
            XCTAssertEqual(contents(typed("12345678901234567")), "1234567890123456")
        }

        func testNothingChangesInTheMiddle() {
            let field = typed("1234")
            for range in [(0, 0), (2, 0), (1, 1), (0, 3), (5, 0), (-1, 0), (3, 9), (NSNotFound, 0)] {
                press("9", into: field, at: NSRange(location: range.0, length: range.1))
                press("", into: field, at: NSRange(location: range.0, length: range.1))
            }
            XCTAssertEqual(contents(field), "1234")
        }

        /// iOS deletes all of a password field when it's opened again.
        func testDeletingItAll() {
            let field = typed("1234")
            press("", into: field, at: NSRange(location: 0, length: 4))
            XCTAssertEqual(contents(field), "")
        }

        // MARK: Paste, copy, drag

        func testPasteCopyAndCutDoNothing() {
            let field = typed("12")
            let provider = NSItemProvider(object: "3456" as NSString)
            let actions = [
                #selector(UIResponderStandardEditActions.paste(_:)), #selector(UIResponderStandardEditActions.copy(_:)),
                #selector(UIResponderStandardEditActions.cut(_:)), #selector(UIResponderStandardEditActions.select(_:)),
                #selector(UIResponderStandardEditActions.selectAll(_:)),
            ]
            for action in actions { XCTAssertFalse(field.canPerformAction(action, withSender: nil)) }
            XCTAssertFalse(field.canPaste([provider]))
            field.paste(itemProviders: [provider])
            field.paste(nil)
            field.copy(nil)
            field.cut(nil)
            XCTAssertEqual(contents(field), "12")
        }

        func testNoMenuIsShown() {
            /// Nil from the delegate, or no delegate, is iOS's own menu.
            func menu(_ field: UITextField) -> UIMenu? {
                let paste = UICommand(title: "", action: #selector(UIResponderStandardEditActions.paste(_:)))
                return field.delegate?.textField?(
                    field, editMenuForCharactersIn: NSRange(location: 0, length: 0), suggestedActions: [paste])
            }
            XCTAssertEqual(menu(typed("12"))?.children.count, 0)
            XCTAssertNil(menu(ordinary()))
        }

        private final class Dropping: NSObject, UIDropInteractionDelegate, UIDragInteractionDelegate {
            func dragInteraction(_ interaction: UIDragInteraction, itemsForBeginning session: UIDragSession) -> [UIDragItem] {
                []
            }
        }

        func testNothingIsDroppedOnItOrDraggedOut() {
            func takesDrops(_ field: UITextField) -> Bool {
                let delegate = Dropping()
                field.addInteraction(UIDropInteraction(delegate: delegate))
                field.addInteraction(UIDragInteraction(delegate: delegate))
                return field.interactions.contains { $0 is UIDropInteraction || $0 is UIDragInteraction }
            }
            XCTAssertFalse(takesDrops(PinTextField()))
            XCTAssertTrue(takesDrops(ordinary()))
        }

        // MARK: What iOS is told about it

        func testItsSettings() {
            func isAsChosen(_ field: UITextField) -> Bool {
                field.isSecureTextEntry && field.keyboardType == .asciiCapableNumberPad
                    && field.textContentType == .oneTimeCode && field.passwordRules == nil
                    && field.autocorrectionType == .no && field.spellCheckingType == .no
            }
            XCTAssertTrue(isAsChosen(PinTextField()))
            XCTAssertFalse(isAsChosen(ordinary()))
        }

        // MARK: What the app hears, and when it's emptied

        func testOnlyWhetherItsReadyIsTold() {
            let view = CardPinField()
            var told: [Bool] = []
            view.onReadyChange = { told.append($0) }
            for digit in "12345" { press(String(digit), into: view.field) }
            XCTAssertTrue(view.isReady)
            press("", into: view.field, at: NSRange(location: 4, length: 1))
            press("", into: view.field, at: NSRange(location: 3, length: 1))
            XCTAssertFalse(view.isReady)
            XCTAssertEqual(told, [true, false])
        }

        func testLeavingSatkeepEmptiesIt() {
            let field = typed("1234")
            NotificationCenter.default.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
            XCTAssertFalse(field.isReady)
            XCTAssertEqual(field.text, "")
            XCTAssertEqual(contents(field), "")
        }

        /// `addCard` takes the PIN only from the one field in a window, and
        /// closing the screen empties it.
        func testOnlyTheOneFieldOnScreenIsUsed() async {
            let source = PinFieldOnScreen()
            let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
            let (one, other) = (CardPinField(), CardPinField())
            for view in [one, other] { "1234".forEach { press(String($0), into: view.field) } }
            var taken = await source.take()
            XCTAssertNil(taken)

            window.addSubview(one)
            window.addSubview(other)
            taken = await source.take()
            XCTAssertNil(taken)
            XCTAssertTrue(one.isReady)

            other.removeFromSuperview()
            XCTAssertFalse(other.isReady)
            XCTAssertEqual(contents(other.field), "")
            taken = await source.take()
            XCTAssertEqual(taken?.count, 4)
            XCTAssertFalse(one.isReady)
            one.removeFromSuperview()
            taken = await source.take()
            XCTAssertNil(taken)
        }

        func testVoiceOverReadsTheAppsWords() {
            let view = CardPinField()
            view.accessibilityLabel = "the app's words"
            XCTAssertEqual(view.field.accessibilityLabel, "the app's words")
        }

        // MARK: Core NFC's errors

        private func error(_ code: NFCReaderError.Code) -> Error {
            NSError(domain: NFCErrorDomain, code: code.rawValue)
        }

        func testWhyASessionEnded() {
            let cases: [(NFCReaderError.Code, CardOutcome)] = [
                (.readerSessionInvalidationErrorUserCanceled, .cancelled),
                (.readerSessionInvalidationErrorSessionTimeout, .timedOut),
                (.readerSessionInvalidationErrorSystemIsBusy, .busy),
                (.readerErrorUnsupportedFeature, .noNfc),
                (.readerSessionInvalidationErrorSessionTerminatedUnexpectedly, .failed),
                (.readerErrorSecurityViolation, .failed),
            ]
            for (code, outcome) in cases { XCTAssertEqual(NFCSession.outcome(of: error(code)), outcome) }
            XCTAssertEqual(NFCSession.outcome(of: NSError(domain: "another", code: 200)), .failed)
        }

        func testWhyACommandGotNoAnswer() {
            let cases: [(NFCReaderError.Code, CardLinkError)] = [
                (.readerTransceiveErrorTagConnectionLost, .Moved),
                (.readerTransceiveErrorRetryExceeded, .Moved),
                (.readerTransceiveErrorTagResponseError, .Moved),
                (.readerTransceiveErrorTagNotConnected, .Moved),
                (.readerTransceiveErrorSessionInvalidated, .Ended),
            ]
            for (code, why) in cases { XCTAssertEqual(NFCSession.linkError(of: error(code)), why) }
            XCTAssertEqual(NFCSession.linkError(of: NSError(domain: "another", code: 100)), .Ended)
        }
    }
#endif
