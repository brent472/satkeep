#if os(iOS)
    import CoreNFC
    import UIKit
    import XCTest

    @testable import SatkeepMobile

    /// The PIN field on an iPhone simulator: how digits get in, and that
    /// nothing else does. No keyboard is shown here, so the tests play iOS's
    /// part (`press`). The rules on typing, the menu, dropping and the settings
    /// are also run on an ordinary password field, which breaks them.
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

        /// What iOS does when a key is pressed: asks the delegate, if there is
        /// one, and changes the text itself unless it says no.
        private func press(_ text: String, into field: UITextField, at range: NSRange? = nil) {
            let old = (field.text ?? "") as NSString
            let range = range ?? NSRange(location: old.length, length: 0)
            let may = field.delegate?.textField?(field, shouldChangeCharactersIn: range, replacementString: text) ?? true
            if may { field.text = old.replacingCharacters(in: range, with: text) }
        }

        private func ordinary(with text: String) -> UITextField {
            let field = ordinary()
            press(text, into: field)
            return field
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
            press("9", into: field)
            XCTAssertEqual(field.text, "00000")
            XCTAssertEqual(ordinary(with: "9").text, "9")
        }

        func testSeveralDigitsAtOnceAreRefused() throws {
            for text in ["34", "3456", "123456"] {
                let ways: [(PinTextField) throws -> Void] = [
                    { self.press(text, into: $0) },
                    { $0.insertText(text) },
                    { field in
                        let end = try XCTUnwrap(field.textRange(from: field.endOfDocument, to: field.endOfDocument))
                        field.replace(end, withText: text)
                    },
                ]
                for way in ways {
                    let field = typed("1234")
                    try way(field)
                    XCTAssertFalse(field.isReady)
                    XCTAssertEqual(field.text, "00000")
                    XCTAssertEqual(contents(field), "")
                }
                XCTAssertEqual(ordinary(with: text).text, text)
            }
        }

        /// Text that gets in some other way isn't in the PIN, and is taken out.
        func testTextSetFromOutsideIsntThePin() {
            let field = typed("12")
            field.text = "3456"
            XCTAssertEqual(field.text, "00")
            field.setMarkedText("3456", selectedRange: NSRange(location: 0, length: 0))
            XCTAssertEqual(field.text, "00")
            field.attributedText = NSAttributedString(string: "3456")
            field.pinFieldChanged()
            XCTAssertEqual(field.text, "00")
            XCTAssertEqual(field.actions(forTarget: field, forControlEvent: .editingChanged), ["pinFieldChanged"])
            XCTAssertEqual(contents(field), "12")
        }

        /// A key press left out would make another PIN, and sending it would
        /// use up a try. So the digits are gone, and the field isn't ready.
        func testAKeyPressIsNeverLeftOut() {
            for text in ["a", " ", "\n", "-", ".", "٣", "３", "½", "🙂"] {
                let field = typed("1234")
                press(text, into: field)
                XCTAssertFalse(field.isReady)
                XCTAssertEqual(contents(field), "")
            }
            XCTAssertEqual(ordinary(with: "a").text, "a")
            XCTAssertEqual(contents(typed("1234567890123456")), "1234567890123456")
            XCTAssertEqual(contents(typed("12345678901234567")), "")
        }

        /// An 8-digit PIN with a slip in it, typed to the end without looking:
        /// the last 4 digits aren't taken for a PIN.
        func testTypingOnAfterASlipIsNeverReady() {
            let field = typed("1234")
            press("a", into: field)
            for digit in "56789012345678" {
                press(String(digit), into: field)
                XCTAssertFalse(field.isReady)
            }
            XCTAssertEqual(field.text?.count, 16)
            // Deleting some of it isn't enough.
            for left in stride(from: 15, through: 1, by: -1) {
                press("", into: field, at: NSRange(location: left, length: 1))
                XCTAssertEqual(field.text?.count, left)
                XCTAssertFalse(field.isReady)
            }
            press("9", into: field)
            XCTAssertFalse(field.isReady)
            // Deleting all of it is, and so is typing over all of it.
            press("", into: field, at: NSRange(location: 0, length: 2))
            XCTAssertEqual(field.text, "")
            "4321".forEach { press(String($0), into: field) }
            XCTAssertTrue(field.isReady)
            press("a", into: field)
            press("9", into: field, at: NSRange(location: 0, length: 5))
            XCTAssertEqual(contents(field), "9")
            // And taking a refused PIN gives none, and starts again.
            press("a", into: field)
            XCTAssertEqual(contents(field), "")
            "4321".forEach { press(String($0), into: field) }
            XCTAssertEqual(contents(field), "4321")
        }

        func testAChangeAnywhereButTheEndIsRefused() {
            for range in [(0, 0), (2, 0), (1, 1), (0, 3), (5, 0), (-1, 0), (3, 9), (NSNotFound, 0)] {
                let field = typed("1234")
                // The field's own rule. Not through `press`: some of these
                // ranges aren't in any text.
                field.edit(NSRange(location: range.0, length: range.1), "9")
                XCTAssertFalse(field.isReady)
                XCTAssertEqual(contents(field), "")
            }
            let field = typed("1234")
            field.edit(NSRange(location: 1, length: 1), "")
            XCTAssertEqual(contents(field), "")
        }

        func testTheCursorStaysAtTheEnd() throws {
            let field = typed("1234")
            let start = field.beginningOfDocument
            field.selectedTextRange = try XCTUnwrap(field.textRange(from: start, to: start))
            XCTAssertEqual(field.closestPosition(to: .zero).map { field.offset(from: start, to: $0) }, 4)
            if let selected = field.selectedTextRange {
                XCTAssertEqual(field.offset(from: start, to: selected.start), 4)
                XCTAssertEqual(field.offset(from: start, to: selected.end), 4)
            }
            press("5", into: field)
            XCTAssertEqual(contents(field), "12345")
        }

        /// iOS changes all of a password field when it's opened again.
        func testChangingAllOfIt() {
            let field = typed("1234")
            press("", into: field, at: NSRange(location: 0, length: 4))
            XCTAssertEqual(contents(field), "")
            let other = typed("1234")
            press("9", into: other, at: NSRange(location: 0, length: 4))
            XCTAssertEqual(contents(other), "9")
        }

        /// The app's own native code could look for the field inside the view.
        func testLookingInsideItShowsNothing() {
            final class Listening: NSObject, UITextFieldDelegate {}
            let view = CardPinField()
            "1234".forEach { press(String($0), into: view.field) }
            let listening = Listening()
            view.field.delegate = listening
            XCTAssertFalse(view.field.delegate === listening)
            press("5", into: view.field)
            XCTAssertEqual(Mirror(reflecting: view.field).children.count, 0)
            var dumped = ""
            dump(view, to: &dumped)
            XCTAssertFalse(dumped.contains(String(UInt64(0x3132_3334_3500_0000))))
            XCTAssertEqual(contents(view.field), "12345")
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

        /// True from the slip until every dot is gone, however many digits
        /// there were, and told once each way.
        func testWhetherItNeedsClearingIsTold() {
            for before in ["", "12", "1234", "1234567890123456"] {
                let view = CardPinField()
                before.forEach { press(String($0), into: view.field) }
                XCTAssertFalse(view.needsClearing)
                var told: [Bool] = []
                view.onNeedsClearingChange = { [unowned view] in
                    told.append($0)
                    // Whichever is heard first, both are already right.
                    XCTAssertEqual(view.needsClearing, $0)
                    XCTAssertFalse(view.isReady)
                }
                var ready: [Bool] = []
                view.onReadyChange = { [unowned view] in
                    ready.append($0)
                    XCTAssertTrue(view.needsClearing)
                }
                press("a", into: view.field)
                "56789".forEach { press(String($0), into: view.field) }
                XCTAssertTrue(view.needsClearing)
                while let dots = view.field.text?.count, dots > 1 {
                    press("", into: view.field, at: NSRange(location: dots - 1, length: 1))
                    XCTAssertTrue(view.needsClearing)
                }
                XCTAssertEqual(told, [true])
                press("", into: view.field, at: NSRange(location: 0, length: 1))
                XCTAssertFalse(view.needsClearing)
                XCTAssertEqual(told, [true, false])
                // It was ready only if there were 4 digits before the slip.
                XCTAssertEqual(ready, before.count >= 4 ? [false] : [])
                view.onReadyChange = nil
                "4321".forEach { press(String($0), into: view.field) }
                XCTAssertTrue(view.isReady)
                XCTAssertEqual(told, [true, false])
            }
        }

        /// Ordinary typing and deleting never says so, and neither does a PIN
        /// that's taken.
        func testItNeedsNoClearingWithoutASlip() {
            let view = CardPinField()
            var told: [Bool] = []
            view.onNeedsClearingChange = { told.append($0) }
            "12345".forEach { press(String($0), into: view.field) }
            press("", into: view.field, at: NSRange(location: 4, length: 1))
            press("", into: view.field, at: NSRange(location: 0, length: 4))
            "1234".forEach { press(String($0), into: view.field) }
            XCTAssertEqual(contents(view.field), "1234")
            XCTAssertFalse(view.needsClearing)
            XCTAssertEqual(told, [])
        }

        /// Leaving Satkeep, closing the screen and `addCard` empty it, and then
        /// there's nothing to clear.
        func testEmptyingItIsClearingIt() {
            let ways: [(CardPinField) -> Void] = [
                { _ in NotificationCenter.default.post(name: UIApplication.didEnterBackgroundNotification, object: nil) },
                { $0.removeFromSuperview() },
                { $0.field.takeNumbers().wipe() },
            ]
            for way in ways {
                let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
                let view = CardPinField()
                window.addSubview(view)
                var told: [Bool] = []
                view.onNeedsClearingChange = { told.append($0) }
                press("a", into: view.field)
                XCTAssertTrue(view.needsClearing)
                way(view)
                XCTAssertFalse(view.needsClearing)
                XCTAssertEqual(told, [true, false])
                XCTAssertEqual(view.field.text, "")
                view.removeFromSuperview()
            }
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

        // MARK: Leaving

        func testWaitingForSatkeepToSettle() async {
            let name = Notification.Name("satkeep.test.settled")
            let started = Date()
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                NotificationCenter.default.post(name: name, object: nil)
            }
            await FirstNotification.of([name, Notification.Name("satkeep.test.never")], within: 60)
            XCTAssertLessThan(Date().timeIntervalSince(started), 30)
            // And not for ever.
            await FirstNotification.of([Notification.Name("satkeep.test.never")], within: 0.1)
            // Nor at all, if there's nothing to wait for.
            let again = Date()
            await FirstNotification.of([Notification.Name("satkeep.test.never")], within: 60, unless: { true })
            XCTAssertLessThan(Date().timeIntervalSince(again), 30)
        }

        // MARK: Core NFC

        /// The card's two shortest commands, with no length at the end.
        func testCoreNfcTakesTheCommandsAsTheyAre() {
            let select = Data([0x00, 0xA4, 0x04, 0x00, 0x08] + Array("SatoChip".utf8))
            for command in [select, Data([0xB0, 0x3C, 0x00, 0x00])] {
                XCTAssertNotNil(NFCISO7816APDU(data: command))
            }
        }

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
