#if os(iOS)
    import UIKit

    /// The field a card's PIN is typed into. It says only whether enough digits
    /// are in it, and whether it has to be cleared first, never which digits or
    /// how many. `SatkeepCard.addCard` takes them from the one field on screen.
    ///
    /// The text and the cursor take the view's `tintColor`. VoiceOver reads the
    /// view's `accessibilityLabel`: the words are the app's.
    public final class CardPinField: UIView {
        let field = PinTextField()

        /// Whether 4 or more digits are in it.
        public var isReady: Bool { field.isReady }

        /// Called with `isReady` each time it changes, on the main thread.
        public var onReadyChange: ((Bool) -> Void)?

        /// Whether a key press was refused, and the whole PIN with it. Then the
        /// owner has to delete every dot and type the PIN again. Never true
        /// together with `isReady`.
        public var needsClearing: Bool { field.needsClearing }

        /// Called with `needsClearing` each time it changes, on the main
        /// thread, after `onReadyChange` if both do. If that call empties the
        /// field, this one hears only the last answer.
        public var onNeedsClearingChange: ((Bool) -> Void)?

        public init() {
            super.init(frame: .zero)
            field.readyChanged = { [weak self] in self?.onReadyChange?($0) }
            field.needsClearingChanged = { [weak self] in self?.onNeedsClearingChange?($0) }
            field.translatesAutoresizingMaskIntoConstraints = false
            addSubview(field)
            NSLayoutConstraint.activate([
                field.leadingAnchor.constraint(equalTo: leadingAnchor),
                field.trailingAnchor.constraint(equalTo: trailingAnchor),
                field.topAnchor.constraint(equalTo: topAnchor),
                field.bottomAnchor.constraint(equalTo: bottomAnchor),
            ])
        }

        @available(*, unavailable)
        public required init?(coder: NSCoder) {
            return nil
        }
    }

    /// iOS's own password field, which never holds the PIN.
    ///
    /// Each digit goes straight into `PinNumbers` and is refused as text. The
    /// field gets a "0" in its place, shown as a dot, only so iOS can draw it.
    /// So there's no text of the PIN to copy, save, drag or leave in memory
    /// beyond the one digit iOS passes in.
    final class PinTextField: UITextField {
        /// The fields in a window now. `addCard` wants exactly one.
        static let onScreen = NSHashTable<PinTextField>.weakObjects()

        private var numbers = PinNumbers()
        private let typing = PinTyping()
        private(set) var isReady = false
        private(set) var needsClearing = false
        /// After a key press the field couldn't take: how many dots it shows,
        /// with no digits behind them. 0 when there's been none.
        private var refused = 0
        private var shown: Int { refused > 0 ? refused : numbers.count }
        var readyChanged: (Bool) -> Void = { _ in }
        var needsClearingChanged: (Bool) -> Void = { _ in }

        init() {
            super.init(frame: .zero)
            // A password field, so iOS uses its own keyboard, keeps other
            // companies' out, and learns nothing. The ASCII pad gives 0 to 9
            // in every language.
            isSecureTextEntry = true
            keyboardType = .asciiCapableNumberPad
            // iOS offers passwords in any password field that doesn't say what
            // it's for. This says it's for something else. Apple promises
            // nothing here, so the iPhone check decides (docs/app-card.md).
            textContentType = .oneTimeCode
            passwordRules = nil
            autocorrectionType = .no
            autocapitalizationType = .none
            spellCheckingType = .no
            smartInsertDeleteType = .no
            smartDashesType = .no
            smartQuotesType = .no
            pasteConfiguration = nil
            inputAssistantItem.leadingBarButtonGroups = []
            inputAssistantItem.trailingBarButtonGroups = []
            font = .preferredFont(forTextStyle: .title2)
            adjustsFontForContentSizeCategory = true
            textColor = tintColor
            delegate = typing
            addTarget(self, action: #selector(pinFieldChanged), for: .editingChanged)
            NotificationCenter.default.addObserver(
                self, selector: #selector(pinFieldLeft), name: UIApplication.didEnterBackgroundNotification, object: nil
            )
        }

        @available(*, unavailable)
        required init?(coder: NSCoder) {
            return nil
        }

        // MARK: Typing

        /// The only way in: one digit at the end, or deleting from the end.
        /// (The range may be all of it, as when iOS opens a password field
        /// again.)
        ///
        /// Anything else is refused, and so is the whole PIN: its digits are
        /// wiped, and the field isn't ready again until every dot is deleted.
        /// If one key press were just left out, or the field just emptied, what
        /// the owner types next would look like the whole PIN, and sending it
        /// would use up one of the card's tries.
        func edit(_ range: NSRange, _ string: String) {
            guard range.length > 0 || !string.isEmpty else { return }
            if !change(range, string) {
                refused = min(max(shown + (string.isEmpty ? 0 : 1), 1), PinNumbers.longest)
                numbers.wipe()
            }
            redraw()
        }

        private func change(_ range: NSRange, _ string: String) -> Bool {
            guard range.location >= 0, range.location <= shown, range.length == shown - range.location else {
                return false
            }
            if refused > 0 {
                refused = range.location
            } else {
                numbers.removeLast(range.length)
            }
            if string.isEmpty { return true }
            if refused > 0 { return false }
            // One digit, so nothing can put a whole PIN in at once.
            let bytes = Array(string.utf8)
            return bytes.count == 1 && numbers.append(bytes[0])
        }

        /// Hands the numbers over, empties the field and puts its keyboard
        /// away.
        func takeNumbers() -> PinNumbers {
            let taken = numbers
            numbers = PinNumbers()
            refused = 0
            redraw()
            resignFirstResponder()
            return taken
        }

        func empty() {
            takeNumbers().wipe()
        }

        /// Makes the text the right number of stand-ins, whatever got into it.
        private func redraw() {
            super.text = String(repeating: "0", count: shown)
            moveCursorToEnd()
            let (wasReady, neededClearing) = (isReady, needsClearing)
            needsClearing = refused > 0
            isReady = !needsClearing && numbers.count >= PinNumbers.shortest
            // Both are set before the app hears of either, so it never sees
            // one new and one old.
            if isReady != wasReady { readyChanged(isReady) }
            if needsClearing != neededClearing { needsClearingChanged(needsClearing) }
        }

        @objc func pinFieldChanged() { redraw() }

        // MARK: When it's emptied

        @objc private func pinFieldLeft() { empty() }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window == nil {
                Self.onScreen.remove(self)
                empty()
            } else {
                Self.onScreen.add(self)
            }
        }

        // MARK: Every other way in or out

        // The delegate is asked about typing. These are the calls that may not
        // ask it.

        override var text: String? {
            get { super.text }
            set {}
        }

        override func insertText(_ text: String) {
            edit(NSRange(location: shown, length: 0), text)
        }

        override func replace(_ range: UITextRange, withText text: String) {
            let start = offset(from: beginningOfDocument, to: range.start)
            edit(NSRange(location: start, length: offset(from: range.start, to: range.end)), text)
        }

        override func setMarkedText(_ markedText: String?, selectedRange: NSRange) {}

        /// No Paste, Copy, Cut, Select or AutoFill, from a menu or a keyboard.
        override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool { false }
        override func paste(_ sender: Any?) {}
        override func copy(_ sender: Any?) {}
        override func cut(_ sender: Any?) {}
        override func canPaste(_ itemProviders: [NSItemProvider]) -> Bool { false }
        override func paste(itemProviders: [NSItemProvider]) {}

        /// Nothing dragged in or out.
        override func addInteraction(_ interaction: UIInteraction) {
            if interaction is UIDropInteraction || interaction is UIDragInteraction { return }
            super.addInteraction(interaction)
        }

        /// The cursor stays at the end, however it's moved.
        override func closestPosition(to point: CGPoint) -> UITextPosition? { endOfDocument }
        override var selectedTextRange: UITextRange? {
            get { super.selectedTextRange }
            set { moveCursorToEnd() }
        }

        private func moveCursorToEnd() {
            super.selectedTextRange = textRange(from: endOfDocument, to: endOfDocument)
        }

        /// Only its own delegate is told what's typed.
        override var delegate: UITextFieldDelegate? {
            get { super.delegate }
            set { super.delegate = typing }
        }

        // MARK: How it looks and sounds

        override func tintColorDidChange() {
            super.tintColorDidChange()
            textColor = tintColor
        }

        override var accessibilityLabel: String? {
            get { superview?.accessibilityLabel }
            set {}
        }
    }

    extension PinTextField: CustomReflectable {
        /// Printing it, or looking inside it, shows no digits.
        nonisolated var customMirror: Mirror {
            Mirror(self, children: [:], ancestorRepresentation: .suppressed)
        }
    }

    /// What iOS asks before it changes the field. A separate object, because a
    /// text field can't safely be its own delegate.
    final class PinTyping: NSObject, UITextFieldDelegate {
        /// Always no: `edit` has already done what's allowed.
        func textField(_ field: UITextField, shouldChangeCharactersIn range: NSRange, replacementString string: String)
            -> Bool
        {
            (field as? PinTextField)?.edit(range, string)
            return false
        }

        /// An empty menu, so iOS shows none. Nil would show iOS's own.
        func textField(
            _ field: UITextField, editMenuForCharactersIn range: NSRange, suggestedActions: [UIMenuElement]
        ) -> UIMenu? {
            UIMenu(children: [])
        }

        func textFieldShouldReturn(_ field: UITextField) -> Bool { false }
    }
#endif
